//! Windows, mouse, menu and the background thread that fetches the schedule.
//!
//! The widget is a child window of the taskbar, so it moves, hides and stays on top
//! together with it. A hidden window owns the timers and the menu and outlives
//! Explorer restarts; the once-a-second tick recreates the widget when needed.

use crate::api;
use crate::canvas::{Bitmap, Painter};
use crate::config::{self, Cache, Config, MIN_MINUTES, Target, Theme};
use crate::model::{Region, Schedule, Status};
use crate::notify::{self, Event};
use crate::settings::{self, Hit};
use crate::time;
use crate::toast;
use crate::update;
use crate::view::{self, View};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCSTR, PCWSTR, w};

const TICK: usize = 1;
const HOVER: usize = 2;
const FADE: usize = 3;
/// Repeats a held − or + in the settings.
const REPEAT: usize = 4;
const MSG_FETCHED: u32 = WM_APP + 1;
const MSG_SETTINGS: u32 = WM_APP + 3;
const MSG_BLOCKED: u32 = WM_APP + 4;
const MSG_PLACES: u32 = WM_APP + 5;
const MSG_UPDATE: u32 = WM_APP + 6;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Nothing makes requests more often than this. Seconds.
const MIN_GAP: i64 = MIN_MINUTES as i64 * 60;
/// After the API said the request limit is used up.
const PAUSE: i64 = 10 * 60;
const FADE_STEPS: u32 = 8;
const SETTINGS_STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0);

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("Svitlo");

struct App {
    main: HWND,
    widget: HWND,
    taskbar: HWND,
    popup: HWND,
    /// Direct2D and the fonts take megabytes and are needed for a few milliseconds
    /// a minute, so they exist only while something is being drawn or shown.
    painter: RefCell<Option<Rc<Painter>>>,
    config: Config,
    schedule: Option<Schedule>,
    error: Option<api::Error>,
    region: Option<Region>,
    worker: Sender<Wake>,
    /// UTC seconds of the last request to the server.
    requested: i64,
    last_ask: Instant,
    /// What the widget shows now: rectangle, both lines of text, dark theme, hover, dot state.
    drawn: Option<(RECT, String, bool, bool, Status)>,
    hover: bool,
    menu_open: bool,
    popup_open: bool,
    popup_bitmap: Option<(Bitmap, POINT)>,
    /// The moment everything on screen is drawn for, so that the widget and
    /// the popup never show different times.
    now: i64,
    /// The minute and the countdown the popup shows.
    popup_drawn: Option<(i64, String)>,
    fade: u32,
    settings: HWND,
    settings_focus: Option<usize>,
    /// The config has changes that are not in the file yet.
    unsaved: bool,
    held: Option<Hit>,
    /// What the settings window shows besides the config: dark theme, blocked in Windows.
    settings_drawn: (bool, bool),
    autostart: bool,
    /// The change the user was already notified about.
    told: Option<i64>,
    toasts: Sender<toast::Job>,
    /// A new version is in place and waits for a restart.
    new_version: bool,
    updates: Sender<()>,
    update: settings::Update,
    /// Notifications of this program are switched off in Windows.
    blocked: bool,
    /// The server has answered (or failed) since the start.
    /// Until then the schedule is an old copy, not good enough for a notification.
    answered: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Skips the call if the app is already busy: Windows may deliver a message
/// in the middle of another one, and the next tick catches up anyway.
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

struct Fetched {
    requested: i64,
    result: Result<Region, api::Error>,
}

/// `HWND` holds a pointer and is not `Send`; its value is fine to use from any thread.
fn post<T>(main: isize, msg: u32, data: T) {
    let data = Box::into_raw(Box::new(data));
    unsafe {
        if PostMessageW(Some(HWND(main as *mut _)), msg, WPARAM(0), LPARAM(data as isize)).is_err() {
            drop(Box::from_raw(data));
        }
    }
}

enum Wake {
    /// As soon as the limit allows.
    Refresh,
    /// Only a new interval: no extra request.
    Interval(Duration),
}

/// Seconds until the next request may go out.
fn wait_left(now: i64, requested: i64, interval: i64, last: Option<api::Error>, asked: bool) -> i64 {
    let gap = match last {
        Some(api::Error::RateLimit) => PAUSE.max(interval),
        Some(_) => MIN_GAP,
        None if asked => MIN_GAP,
        None => interval.max(MIN_GAP),
    };
    // The clamp also covers a computer clock that was set back.
    (requested + gap - now).clamp(0, gap)
}

/// The only place that asks the server for the schedule.
fn fetch_loop(main: isize, key: String, mut cache: Cache, interval: Duration, wake: Receiver<Wake>) {
    let mut interval = interval.as_secs() as i64;
    let mut last = None;
    let mut asked = true;
    loop {
        loop {
            let left = wait_left(time::utc_now(), cache.requested, interval, last, asked);
            if left == 0 {
                break;
            }
            match wake.recv_timeout(Duration::from_secs(left as u64)) {
                Ok(Wake::Refresh) => asked = true,
                Ok(Wake::Interval(i)) => interval = i.as_secs() as i64,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        asked = false;
        // Written down first: a restart in the middle must not get around the limit.
        cache.requested = time::utc_now();
        cache.save();
        let result = api::region(&key).and_then(|body| {
            let region = Region::parse(&body).map_err(|_| api::Error::Server)?;
            cache.body = body;
            cache.save();
            Ok(region)
        });
        last = result.as_ref().err().copied();
        post(main, MSG_FETCHED, Fetched { requested: cache.requested, result });
    }
}

/// False if another copy is running. After an update the old copy gets time to close.
fn only_copy(after_update: bool) -> bool {
    let started = Instant::now();
    loop {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\SvitloTaskbarWidget"));
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return true; // the handle stays open until the program ends
            }
            if let Ok(m) = mutex {
                let _ = CloseHandle(m);
            }
        }
        if !after_update || started.elapsed() > Duration::from_secs(15) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn run(after_update: bool) {
    unsafe {
        if !only_copy(after_update) {
            // Starting the program again opens the settings of the running copy.
            if let Ok(main) = FindWindowW(w!("SvitloMain"), None) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(main), MSG_SETTINGS, WPARAM(0), LPARAM(0));
            }
            return;
        }
        let config = match Config::load() {
            Ok(c) => c,
            Err(e) => {
                let s = config::Config::default().language.strings();
                let text = format!("{}\n{}\n\n{e}", s.config_broken, config::file().display());
                MessageBoxW(None, &HSTRING::from(text), w!("Svitlo"), MB_ICONERROR);
                return;
            }
        };
        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        for (name, proc) in [
            (w!("SvitloMain"), main_proc as unsafe extern "system" fn(_, _, _, _) -> _),
            (w!("SvitloWidget"), widget_proc),
            (w!("SvitloPopup"), popup_proc),
            (w!("SvitloSettings"), settings_proc),
        ] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            });
        }
        let window = |ex, class: PCWSTR| {
            CreateWindowExW(ex, class, w!("Svitlo"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)
        };
        let floating = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (Ok(main), Ok(popup)) = (
            window(WS_EX_TOOLWINDOW, w!("SvitloMain")),
            window(floating, w!("SvitloPopup")),
        ) else {
            return;
        };

        let (worker, wake) = channel();
        let owner = main.0 as isize;
        let toasts = toast::start(move |blocked| {
            let _ = PostMessageW(Some(HWND(owner as *mut _)), MSG_BLOCKED, WPARAM(blocked as usize), LPARAM(0));
        });
        let updates = update::start(move |outcome| {
            let _ = PostMessageW(Some(HWND(owner as *mut _)), MSG_UPDATE, WPARAM(outcome as usize), LPARAM(0));
        });
        let cache = Cache::load();
        let region = Region::parse(&cache.body).ok();
        let requested = cache.requested;
        let interval = config.interval();
        let (key, handle) = (config.key().to_string(), main.0 as isize);
        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                main,
                widget: HWND::default(),
                taskbar: HWND::default(),
                popup,
                painter: RefCell::new(None),
                schedule: region.as_ref().and_then(|r| r.schedule(&config.target)),
                region,
                config,
                error: None,
                worker,
                requested,
                last_ask: Instant::now(),
                drawn: None,
                hover: false,
                menu_open: false,
                popup_open: false,
                popup_bitmap: None,
                now: time::utc_now(),
                popup_drawn: None,
                fade: 0,
                settings: HWND::default(),
                settings_focus: None,
                unsaved: false,
                held: None,
                settings_drawn: (false, false),
                autostart: false,
                told: None,
                toasts,
                new_version: false,
                updates,
                update: settings::Update::default(),
                blocked: false,
                answered: false,
            })
        });
        std::thread::spawn(move || fetch_loop(handle, key, cache, interval, wake));
        with_app(|a| {
            if after_update && a.config.notifications.enabled {
                a.notify(Event::Updated);
            }
            a.tick();
        });
        next_second(main);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        // Release Direct2D and the rest now: left to the end of the process, this would
        // happen while Windows is already unloading libraries, and crash.
        let app = APP.with(|a| a.borrow_mut().take());
        drop(app);
    }
}

/// Ticks right after the clock's second changes. A plain one-second timer drifts
/// and skips a second now and then.
fn next_second(main: HWND) {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_millis());
    unsafe {
        SetTimer(Some(main), TICK, 1010 - ms, None);
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER => {
                with_app(|a| match wp.0 {
                    TICK => {
                        a.tick();
                        next_second(hwnd);
                    }
                    HOVER => {
                        let _ = KillTimer(Some(hwnd), HOVER);
                        a.show_popup();
                    }
                    FADE => a.fade_step(),
                    _ => {}
                });
            }
            MSG_FETCHED => {
                let f = *Box::from_raw(lp.0 as *mut Fetched);
                with_app(|a| a.fetched(f));
            }
            MSG_BLOCKED => {
                with_app(|a| a.blocked = wp.0 != 0);
            }
            MSG_UPDATE => {
                with_app(|a| a.update_checked(wp.0));
            }
            MSG_PLACES => show_places(),
            MSG_SETTINGS => {
                with_app(App::open_settings);
            }
            WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
                with_app(App::refresh);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    LRESULT(0)
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            with_app(App::mouse_enter);
        }
        WM_MOUSELEAVE => {
            with_app(App::mouse_leave);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => show_menu(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                with_app(|a| a.paint_settings(dc));
                let _ = EndPaint(hwnd, &ps);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_LBUTTONDOWN => {
                let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
                with_app(|a| a.settings_click(x, y));
            }
            WM_LBUTTONUP => {
                with_app(App::settings_release);
            }
            WM_TIMER if wp.0 == REPEAT => {
                with_app(App::settings_repeat);
            }
            WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => {
                let _ = DestroyWindow(hwnd);
            }
            WM_KEYDOWN => {
                let back = GetKeyState(VK_SHIFT.0 as i32) < 0;
                with_app(|a| a.settings_key(VIRTUAL_KEY(wp.0 as u16), back));
            }
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    LRESULT(0)
}

/// Dark or light classic menus. Windows has no documented call for this, only these
/// unnamed uxtheme functions (135 SetPreferredAppMode, 136 FlushMenuThemes);
/// where they are missing the menu simply stays light.
fn set_menu_theme(dark: bool) {
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let (Some(set), Some(flush)) = (GetProcAddress(lib, PCSTR(135 as _)), GetProcAddress(lib, PCSTR(136 as _))) {
            let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            set(if dark { FORCE_DARK } else { FORCE_LIGHT });
            flush();
        }
    }
}

fn rect_of(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    r
}

fn light_theme(value: PCWSTR) -> bool {
    let (mut data, mut len) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut _ as *mut _),
            Some(&mut len),
        );
    }
    data != 0
}

/// Windows of other programs that sit on the taskbar, like battery widgets.
fn neighbours(taskbar: HWND) -> Vec<RECT> {
    struct Search {
        bar: RECT,
        explorer: u32,
        found: Vec<RECT>,
    }
    unsafe extern "system" fn check(hwnd: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let s = &mut *(lp.0 as *mut Search);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == s.explorer || pid == GetCurrentProcessId() || !IsWindowVisible(hwnd).as_bool() {
                return true.into();
            }
            let r = rect_of(hwnd);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let inside = r.top >= s.bar.top && r.bottom <= s.bar.bottom && r.left >= s.bar.left && r.right <= s.bar.right;
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if inside && w > 4 && h > 4 && w < (s.bar.right - s.bar.left) / 3 && cloaked == 0 {
                s.found.push(r);
            }
        }
        true.into()
    }
    let mut s = Search { bar: rect_of(taskbar), explorer: 0, found: Vec::new() };
    unsafe {
        GetWindowThreadProcessId(taskbar, Some(&mut s.explorer));
        let lp = LPARAM(&mut s as *mut _ as isize);
        let _ = EnumChildWindows(Some(taskbar), Some(check), lp);
        let _ = EnumWindows(Some(check), lp);
    }
    s.found
}

/// Right edge for the widget: next to the tray, then left of anything already there.
fn free_right_edge(tray_left: i32, width: i32, mut taken: Vec<RECT>) -> i32 {
    taken.sort_by_key(|r| -r.right);
    let mut right = tray_left;
    for r in taken {
        if r.left < right && r.right > right - width {
            right = r.left;
        }
    }
    right
}

fn blit(hwnd: HWND, bmp: &Bitmap, at: Option<POINT>, alpha: u8) {
    let size = SIZE { cx: bmp.width, cy: bmp.height };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    let at = at.as_ref().map(|p| p as *const _);
    unsafe {
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            at,
            Some(&size),
            Some(bmp.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }
}

/// The command that starts this very file.
fn run_command() -> Option<String> {
    std::env::current_exe().ok().map(|exe| format!("\"{}\"", exe.display()))
}

/// False also when Windows starts another copy: turning it on switches to this one.
fn autostart() -> bool {
    let mut text = [0u16; 1024];
    let mut len = size_of_val(&text) as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    found.is_ok() && run_command().is_some_and(|c| c.eq_ignore_ascii_case(&String::from_utf16_lossy(&text[..end])))
}

fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        } else if let Some(command) = run_command() {
            let value: Vec<u16> = command.encode_utf16().chain([0]).collect();
            let bytes = (value.len() * 2) as u32;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ.0, Some(value.as_ptr().cast()), bytes);
        }
    }
}

impl App {
    fn view(&self) -> View<'_> {
        View {
            lang: self.config.language,
            target: &self.config.target,
            schedule: self.schedule.as_ref(),
            error: self.error,
            utc: self.now,
        }
    }

    fn painter(&self) -> Option<Rc<Painter>> {
        let mut p = self.painter.borrow_mut();
        if p.is_none() {
            *p = Painter::new().ok().map(Rc::new);
        }
        p.clone()
    }

    /// Lets go of the drawing tools and returns the freed memory to Windows.
    fn rest(&self) {
        if self.popup_open || self.settings_open() || self.painter.borrow_mut().take().is_none() {
            return;
        }
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags.
        let info = [1u32, 0];
        unsafe {
            let _ = HeapSetInformation(
                None,
                HeapOptimizeResources,
                Some(&info as *const _ as *const _),
                size_of_val(&info),
            );
        }
    }

    fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.taskbar) }.max(96) as f32 / 96.0
    }

    fn refresh(&mut self) {
        self.last_ask = Instant::now();
        let _ = self.worker.send(Wake::Refresh);
    }

    /// Whether the limit allows a request right now.
    fn may_refresh(&self) -> bool {
        wait_left(time::utc_now(), self.requested, 0, self.error, true) == 0
    }

    fn fetched(&mut self, f: Fetched) {
        self.requested = f.requested;
        self.answered = true;
        self.error = f.result.as_ref().err().copied();
        if let Ok(region) = f.result {
            match region.schedule(&self.config.target) {
                Some(s) => {
                    let event = notify::emergency(&self.config.notifications, self.schedule.as_ref(), &s);
                    self.schedule = Some(s);
                    if let Some(e) = event {
                        self.notify(e);
                    }
                }
                None => {
                    self.schedule = None;
                    self.error = Some(api::Error::QueueGone);
                }
            }
            self.region = Some(region);
        }
        self.popup_drawn = None;
        self.tick();
    }

    /// What the popup has to be redrawn for: the marker moves every minute, the
    /// countdown changes with the widget, in the last minute every second.
    fn popup_state(&self) -> Option<(i64, String)> {
        Some((self.now.div_euclid(60), self.view().widget_text()))
    }

    fn tick(&mut self) {
        self.now = time::utc_now();
        if self.schedule.is_some() && self.view().status() == Status::Unknown && self.last_ask.elapsed().as_secs() as i64 > MIN_GAP {
            self.refresh(); // a new day began
        }
        if let Some(s) = self.schedule.as_ref().filter(|_| self.answered)
            && let Some(e) = notify::upcoming(&self.config.notifications, s, self.now, &mut self.told)
        {
            self.notify(e);
        }
        if !self.settings_open() {
            self.held = None; // closed while the button was held
        }
        if self.held.is_none() {
            self.save_changes();
        }
        if self.settings_open() {
            let _ = self.toasts.send(toast::Job::Check);
            if self.settings_drawn != (self.dark(), self.blocked) {
                self.sync_settings();
            }
        }
        // Not while the user is in the middle of something here, unless they asked for it.
        let asked = self.update == settings::Update::Checking;
        let busy = self.menu_open || self.popup_open || (self.settings_open() && !asked);
        if self.new_version && !busy && update::restart() {
            self.save_changes();
            unsafe {
                let _ = DestroyWindow(self.widget);
                PostQuitMessage(0);
            }
            return;
        }
        self.place_widget();
        if self.popup_open && self.popup_drawn != self.popup_state() {
            self.draw_popup();
        }
        self.rest();
    }

    fn dark(&self) -> bool {
        match self.config.theme {
            Theme::Auto => !light_theme(w!("AppsUseLightTheme")),
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    fn notify(&self, e: Event) {
        let lang = self.config.language;
        let s = lang.strings();
        let (tag, title, body) = match e {
            Event::Change { turns_on, at, left } => {
                let left = lang.duration(((left + 30) / 60).max(1) * 60);
                ("change", lang.soon(turns_on, &left), lang.scheduled_at(&time::hhmm(at, false)))
            }
            Event::EmergencyStarted => ("emergency", s.emergency_started.into(), s.emergency_started_body.into()),
            Event::EmergencyEnded => ("emergency", s.emergency_ended.into(), s.emergency_ended_body.into()),
            Event::Updated => ("update", s.updated_title.into(), format!("{} {}", s.version, update::VERSION)),
            Event::Test => ("test", s.test_title.into(), s.test_body.into()),
        };
        let _ = self.toasts.send(toast::Job::Show { tag, title, body });
    }

    fn settings_open(&self) -> bool {
        unsafe { IsWindow(Some(self.settings)).as_bool() }
    }

    fn settings_state(&self) -> settings::State<'_> {
        let (dark, blocked) = self.settings_drawn;
        settings::State { config: &self.config, dark, blocked, update: self.update, autostart: self.autostart, focus: self.settings_focus }
    }

    fn settings_hits(&self) -> (Vec<(crate::canvas::Rect, Hit)>, f32) {
        self.painter().map(|p| p.measure(|c| settings::draw(c, &self.settings_state()))).unwrap_or_default()
    }

    fn open_settings(&mut self) {
        unsafe {
            if !self.settings_open() {
                self.settings_focus = None;
                self.update = settings::Update::NotAsked;
                self.settings = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("SvitloSettings"),
                    None,
                    SETTINGS_STYLE,
                    0,
                    0,
                    100,
                    100,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap_or_default();
                if self.settings.is_invalid() {
                    return;
                }
                self.sync_settings();
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.taskbar, MONITOR_DEFAULTTOPRIMARY), &mut info);
                let (work, r) = (info.rcWork, rect_of(self.settings));
                let x = (work.left + work.right - (r.right - r.left)) / 2;
                let y = (work.top + work.bottom - (r.bottom - r.top)) / 2;
                let _ = SetWindowPos(self.settings, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            let _ = ShowWindow(self.settings, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.settings);
        }
    }

    /// Brings the title, size, title bar colour and contents up to date.
    fn sync_settings(&mut self) {
        if !self.settings_open() {
            return;
        }
        self.autostart = autostart();
        self.settings_drawn = (self.dark(), self.blocked);
        let (hits, height) = self.settings_hits();
        self.settings_focus = self.settings_focus.map(|f| f.min(hits.len().saturating_sub(1)));
        unsafe {
            let dpi = GetDpiForWindow(self.settings).max(96);
            let px = |v: f32| (v * dpi as f32 / 96.0).round() as i32;
            let mut r = RECT { left: 0, top: 0, right: px(settings::WIDTH), bottom: px(height) };
            let _ = AdjustWindowRectExForDpi(&mut r, SETTINGS_STYLE, false, WINDOW_EX_STYLE(0), dpi);
            let _ = SetWindowTextW(self.settings, &HSTRING::from(self.config.language.strings().settings));
            let dark = BOOL::from(self.settings_drawn.0);
            let _ = DwmSetWindowAttribute(self.settings, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.settings, None, 0, 0, r.right - r.left, r.bottom - r.top, flags);
            let _ = InvalidateRect(Some(self.settings), None, false);
        }
    }

    fn paint_settings(&self, dc: HDC) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.settings, &mut r);
            let scale = GetDpiForWindow(self.settings).max(96) as f32 / 96.0;
            let Some(painter) = self.painter() else { return };
            let drawn = painter.paint(r.right, r.bottom, scale, |c| {
                settings::draw(c, &self.settings_state());
            });
            if let Ok(b) = drawn {
                let _ = BitBlt(dc, 0, 0, b.width, b.height, Some(b.dc), 0, 0, SRCCOPY);
            }
        }
    }

    fn settings_click(&mut self, x: f32, y: f32) {
        let scale = unsafe { GetDpiForWindow(self.settings) }.max(96) as f32 / 96.0;
        let (x, y) = (x / scale, y / scale);
        self.settings_focus = None;
        let hit = self.settings_hits().0.into_iter().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h);
        let hit = hit.map(|h| h.1);
        self.settings_apply(hit);
        self.held = hit.filter(|h| matches!(h, Hit::Refresh(_) | Hit::OffMinutes(_) | Hit::OnMinutes(_)));
        if self.held.is_some() {
            unsafe {
                SetTimer(Some(self.settings), REPEAT, 400, None);
            }
        }
    }

    fn settings_repeat(&mut self) {
        // The button may have been released outside the window. No SetCapture for this: the
        // widget is a child of the taskbar, so capture would be shared with Explorer.
        if unsafe { GetAsyncKeyState(GetSystemMetrics(SM_SWAPBUTTON).signum() + 1) } >= 0 {
            return self.settings_release();
        }
        self.settings_apply(self.held);
        let pace = if matches!(self.held, Some(Hit::Refresh(_))) { 70 } else { 200 };
        unsafe {
            SetTimer(Some(self.settings), REPEAT, pace, None);
        }
    }

    fn settings_release(&mut self) {
        self.held = None;
        unsafe {
            let _ = KillTimer(Some(self.settings), REPEAT);
        }
        self.save_changes();
    }

    /// Called when a click ends, so holding a button does not write the file each time.
    fn save_changes(&mut self) {
        if std::mem::take(&mut self.unsaved) {
            self.config.save();
            let _ = self.worker.send(Wake::Interval(self.config.interval()));
        }
    }

    fn settings_key(&mut self, key: VIRTUAL_KEY, back: bool) {
        let hits = self.settings_hits().0;
        if hits.is_empty() {
            return;
        }
        match key {
            VK_TAB => {
                self.settings_focus = Some(match (self.settings_focus, back) {
                    (None, false) => 0,
                    (None, true) => hits.len() - 1,
                    (Some(f), false) => (f + 1) % hits.len(),
                    (Some(f), true) => (f + hits.len() - 1) % hits.len(),
                });
                self.settings_apply(None);
            }
            VK_SPACE | VK_RETURN => {
                let hit = self.settings_focus.and_then(|f| hits.get(f)).map(|h| h.1);
                self.settings_apply(hit);
                self.save_changes();
            }
            _ => {}
        }
    }

    fn settings_apply(&mut self, hit: Option<Hit>) {
        match hit {
            // Not from here: a menu runs its own message loop, and the app is busy now.
            Some(Hit::Place) => unsafe {
                let _ = PostMessageW(Some(self.main), MSG_PLACES, WPARAM(0), LPARAM(0));
            },
            Some(Hit::Autostart) => set_autostart(!self.autostart),
            Some(Hit::CheckUpdates) => {
                // If a new version is already in place, the next tick restarts into it.
                self.update = settings::Update::Checking;
                let _ = self.updates.send(());
            }
            Some(Hit::Test) => self.notify(Event::Test),
            Some(Hit::WindowsSettings) => unsafe {
                ShellExecuteW(None, w!("open"), w!("ms-settings:notifications"), None, None, SW_SHOWNORMAL);
            },
            Some(h) => {
                settings::apply(&mut self.config, h);
                self.unsaved = true;
            }
            None => {}
        }
        self.sync_settings();
        self.place_widget(); // its text depends on the language
    }

    fn update_checked(&mut self, outcome: usize) {
        let asked = self.update == settings::Update::Checking;
        if outcome == update::Outcome::Ready as usize {
            self.new_version = true;
            self.tick();
        } else if asked {
            let latest = outcome == update::Outcome::Latest as usize;
            self.update = if latest { settings::Update::Latest } else { settings::Update::Failed };
            self.sync_settings();
        }
    }

    fn place_widget(&mut self) {
        unsafe {
            let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) else { return };
            if taskbar != self.taskbar || !IsWindow(Some(self.widget)).as_bool() {
                if IsWindow(Some(self.widget)).as_bool() {
                    let _ = DestroyWindow(self.widget);
                }
                self.taskbar = taskbar;
                self.drawn = None;
                self.widget = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE,
                    w!("SvitloWidget"),
                    w!("Svitlo"),
                    WS_CHILD | WS_CLIPSIBLINGS,
                    0,
                    0,
                    1,
                    1,
                    Some(taskbar),
                    None,
                    None,
                    None,
                )
                .unwrap_or_default();
                if self.widget.is_invalid() {
                    return;
                }
            }
            let bar = rect_of(taskbar);
            let height = bar.bottom - bar.top;
            let tray_left = FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None)
                .map_or(bar.right - 200, |t| rect_of(t).left);
            let dark = !light_theme(w!("SystemUsesLightTheme"));
            let view = self.view();
            let (text, status) = (view.widget_text() + "\n" + &view.widget_note(), view.status());

            let same_look = self
                .drawn
                .as_ref()
                .is_some_and(|d| d.1 == text && d.2 == dark && d.3 == self.hover && d.4 == status && d.0.bottom - d.0.top == height);
            let bitmap = if same_look {
                None
            } else {
                self.painter().and_then(|p| view::widget(&p, &self.view(), height, self.scale(), dark, self.hover).ok())
            };
            let Some(width) = bitmap.as_ref().map(|b| b.width).or(self.drawn.as_ref().map(|d| d.0.right - d.0.left)) else {
                return;
            };
            let right = free_right_edge(tray_left, width, neighbours(taskbar));
            let rect = RECT { left: right - width, top: bar.top, right, bottom: bar.bottom };
            if self.drawn.as_ref().is_none_or(|d| d.0 != rect) {
                let _ = SetWindowPos(
                    self.widget,
                    Some(HWND_TOP),
                    rect.left - bar.left,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if let Some(b) = bitmap {
                blit(self.widget, &b, None, 255);
            }
            self.drawn = Some((rect, text, dark, self.hover, status));
        }
    }

    fn mouse_enter(&mut self) {
        if self.hover || self.menu_open {
            return;
        }
        self.hover = true;
        unsafe {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.widget,
                dwHoverTime: 0,
            });
            SetTimer(Some(self.main), HOVER, 120, None);
        }
        self.place_widget();
    }

    fn mouse_leave(&mut self) {
        self.hover = false;
        self.hide_popup();
        self.place_widget();
    }

    fn show_popup(&mut self) {
        if !self.hover || self.menu_open {
            return;
        }
        let mut animate = BOOL(1);
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut animate as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        self.now = time::utc_now();
        self.place_widget();
        self.popup_open = true;
        self.fade = if animate.as_bool() { 1 } else { FADE_STEPS };
        self.draw_popup();
        unsafe {
            let _ = SetWindowPos(self.popup, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if self.fade < FADE_STEPS {
                SetTimer(Some(self.main), FADE, 15, None);
            }
        }
    }

    fn hide_popup(&mut self) {
        self.popup_open = false;
        self.popup_bitmap = None;
        unsafe {
            let _ = KillTimer(Some(self.main), HOVER);
            let _ = KillTimer(Some(self.main), FADE);
            let _ = ShowWindow(self.popup, SW_HIDE);
        }
    }

    fn draw_popup(&mut self) {
        let scale = self.scale();
        let dark = self.dark();
        let Some(b) = self.painter().and_then(|p| view::popup(&p, &self.view(), scale, dark).ok()) else { return };
        let (bar, widget) = (rect_of(self.taskbar), rect_of(self.widget));
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let screen = unsafe {
            let _ = GetMonitorInfoW(MonitorFromWindow(self.taskbar, MONITOR_DEFAULTTOPRIMARY), &mut info);
            info.rcMonitor
        };
        // The bitmap includes the shadow, so the card itself ends 8 px from the edges.
        let gap = ((8.0 - view::SHADOW) * scale) as i32;
        let x = (widget.left + widget.right - b.width) / 2;
        let x = x.min(screen.right - gap - b.width).max(screen.left + gap);
        let above = bar.top > screen.top;
        let y = if above { bar.top - gap - b.height } else { bar.bottom + gap };
        self.popup_drawn = self.popup_state();
        self.popup_bitmap = Some((b, POINT { x, y }));
        self.show_frame();
    }

    fn show_frame(&self) {
        if let Some((b, at)) = &self.popup_bitmap {
            let t = 1.0 - self.fade as f32 / FADE_STEPS as f32;
            let slide = (t * t * 10.0 * self.scale()) as i32;
            blit(self.popup, b, Some(POINT { x: at.x, y: at.y + slide }), (255.0 * (1.0 - t * t)) as u8);
        }
    }

    fn fade_step(&mut self) {
        self.fade = (self.fade + 1).min(FADE_STEPS);
        self.show_frame();
        if self.fade == FADE_STEPS {
            unsafe {
                let _ = KillTimer(Some(self.main), FADE);
            }
        }
    }

    fn choose(&mut self, target: Target) {
        // No request: the last answer has every queue.
        self.schedule = self.region.as_ref().and_then(|r| r.schedule(&target));
        if self.error == Some(api::Error::QueueGone) {
            self.error = None;
        }
        self.told = None;
        self.config.target = target;
        self.config.save();
        self.tick();
    }
}

enum Action {
    Settings,
    Refresh,
    Quit,
}

fn show_menu() {
    let Some((menu, actions, main, bar)) = with_app(|a| {
        a.menu_open = true;
        a.hide_popup();
        set_menu_theme(a.dark());
        let (menu, actions) = build_menu(a);
        (menu, actions, a.main, rect_of(a.taskbar))
    }) else {
        return;
    };
    // The app must not be borrowed here: the menu runs its own message loop.
    let picked = unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(main); // otherwise the menu would not close on a click elsewhere
        // Opens at the edge of the taskbar, so the widget itself stays visible.
        let (y, align) = if bar.top > 0 { (bar.top, TPM_BOTTOMALIGN) } else { (bar.bottom, TPM_TOPALIGN) };
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | align, p.x, y, None, main, None);
        let _ = PostMessageW(Some(main), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        id.0 as usize
    };
    with_app(|a| {
        a.menu_open = false;
        a.hover = false;
        match picked.checked_sub(1).and_then(|i| actions.into_iter().nth(i)) {
            Some(Action::Settings) => a.open_settings(),
            Some(Action::Refresh) => a.refresh(),
            Some(Action::Quit) => unsafe {
                let _ = DestroyWindow(a.widget);
                PostQuitMessage(0);
                return;
            },
            None => {}
        }
        a.place_widget();
    });
}

/// The list of queues, opened from the settings window.
fn show_places() {
    let Some((menu, targets, owner)) = with_app(|a| {
        a.menu_open = true;
        set_menu_theme(a.dark());
        let (menu, targets) = build_places(a);
        (menu, targets, a.settings)
    }) else {
        return;
    };
    let picked = unsafe {
        let scale = GetDpiForWindow(owner).max(96) as f32 / 96.0;
        let px = |v: f32| (v * scale) as i32;
        let mut p = POINT { x: px(settings::PAD), y: px(settings::PLACE_Y + settings::PLACE_H + 2.0) };
        let _ = ClientToScreen(owner, &mut p);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, owner, None);
        let _ = DestroyMenu(menu);
        id.0 as usize
    };
    with_app(|a| {
        a.menu_open = false;
        if let Some(t) = picked.checked_sub(1).and_then(|i| targets.into_iter().nth(i)) {
            a.choose(t);
            a.sync_settings();
        }
    });
}

/// Item ids are positions in the returned list, plus one (zero means "closed").
fn build_places(a: &App) -> (HMENU, Vec<Target>) {
    let s = a.config.language.strings();
    let current = &a.config.target;
    let mut targets = Vec::new();
    let checked = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    unsafe {
        let menu = CreatePopupMenu().unwrap_or_default();
        let operators = a.region.as_ref().map_or(&[][..], |r| &r.operators);
        for op in operators {
            let main_operator = op.kind == "oblenergo";
            let list = if main_operator { menu } else { CreatePopupMenu().unwrap_or_default() };
            for q in &op.queues {
                let target = Target { operator: op.key.clone(), queue: q.id.clone() };
                let flags = checked(target == *current);
                targets.push(target);
                let _ = AppendMenuW(list, flags, targets.len(), &HSTRING::from(&q.id));
            }
            if !main_operator {
                let name = if op.kind == "uz" { s.railway } else { &op.name };
                let flags = MF_POPUP | checked(op.key == current.operator);
                let _ = AppendMenuW(menu, flags, list.0 as usize, &HSTRING::from(name));
            }
        }
        if operators.is_empty() {
            let _ = AppendMenuW(menu, MF_GRAYED, 0, &HSTRING::from(s.places_loading));
        }
        (menu, targets)
    }
}

fn build_menu(a: &App) -> (HMENU, Vec<Action>) {
    let s = a.config.language.strings();
    let mut actions = Vec::new();
    unsafe {
        let menu = CreatePopupMenu().unwrap_or_default();
        let mut item = |menu, flags, action, text: &str| {
            actions.push(action);
            let _ = AppendMenuW(menu, flags, actions.len(), &HSTRING::from(text));
        };
        item(menu, MF_STRING, Action::Settings, s.menu_settings);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        item(menu, if a.may_refresh() { MF_STRING } else { MF_GRAYED }, Action::Refresh, s.menu_refresh);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        item(menu, MF_STRING, Action::Quit, s.menu_exit);
        (menu, actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_more_often_than_every_three_minutes() {
        let errors = [None, Some(api::Error::Offline), Some(api::Error::Server), Some(api::Error::RateLimit)];
        for last in errors {
            for asked in [false, true] {
                for interval in [0, 60, 180, 600] {
                    assert!(wait_left(1000 + 179, 1000, interval, last, asked) >= 1);
                }
            }
        }
        assert_eq!(wait_left(1180, 1000, 600, None, true), 0);
        assert_eq!(wait_left(1180, 1000, 600, None, false), 420);
        assert_eq!(wait_left(1180, 1000, 180, Some(api::Error::RateLimit), true), 420);
        assert_eq!(wait_left(9000, 0, 180, None, true), 0);
        // The clock was set back: wait, but not forever.
        assert_eq!(wait_left(500, 1000, 180, None, true), 180);
    }

    #[test]
    fn makes_room_for_other_widgets() {
        let r = |left, right| RECT { left, top: 0, right, bottom: 32 };
        assert_eq!(free_right_edge(1700, 90, vec![]), 1700);
        assert_eq!(free_right_edge(1700, 90, vec![r(1650, 1700)]), 1650);
        assert_eq!(free_right_edge(1700, 90, vec![r(1560, 1600), r(1600, 1700)]), 1560);
        // Far enough away: no need to move.
        assert_eq!(free_right_edge(1700, 90, vec![r(1400, 1500)]), 1700);
    }
}
