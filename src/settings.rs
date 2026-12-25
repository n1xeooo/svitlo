//! The settings window: how it looks and what each click does to the config.

use crate::canvas::{Canvas, Color, Font, Rect, rgb};
use crate::config::{Config, MIN_MINUTES, Rule, Theme};
use crate::i18n::{LANGS, Lang};
use crate::view::palette;

pub const WIDTH: f32 = 380.0;
pub const PAD: f32 = 20.0;
/// Where the queue field is; its list opens right below.
pub const PLACE_Y: f32 = 42.0;
pub const PLACE_H: f32 = 30.0;
const STEPPER: f32 = 116.0;
const ACCENT: Color = rgb(0x2563EB);
const TEXT: Font = Font(13.0, false);

/// Offered by the − and + buttons; any other number can be set in svitlo.json.
const MINUTES: [u32; 14] = [1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 90, 120, 180];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Opens the list of queues.
    Place,
    Language(Lang),
    Refresh(bool),
    Autostart,
    Theme(Theme),
    Enabled,
    Emergency,
    BeforeOff,
    BeforeOn,
    OffMinutes(bool),
    OnMinutes(bool),
    Test,
    WindowsSettings,
    CheckUpdates,
}

/// The result of a check the user asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    NotAsked,
    Checking,
    Latest,
    Failed,
}

fn step(minutes: u32, up: bool) -> u32 {
    if up {
        MINUTES.into_iter().find(|&m| m > minutes).unwrap_or(minutes)
    } else {
        MINUTES.into_iter().rev().find(|&m| m < minutes).unwrap_or(minutes)
    }
}

/// The refresh interval goes one minute at a time, from 3 to 60.
fn step_refresh(minutes: u32, up: bool) -> u32 {
    if up { (minutes + 1).min(60) } else { minutes.min(61).saturating_sub(1).max(MIN_MINUTES) }
}

/// Applies a click to the config. The hits that open or start something change nothing here.
pub fn apply(c: &mut Config, hit: Hit) {
    let n = &mut c.notifications;
    match hit {
        Hit::Language(l) => c.language = l,
        Hit::Refresh(up) => c.refresh_minutes = step_refresh(c.refresh_minutes, up),
        Hit::Theme(t) => c.theme = t,
        Hit::Enabled => n.enabled ^= true,
        Hit::Emergency => n.emergency ^= true,
        Hit::BeforeOff => n.before_off.enabled ^= true,
        Hit::BeforeOn => n.before_on.enabled ^= true,
        Hit::OffMinutes(up) => n.before_off.minutes = step(n.before_off.minutes, up),
        Hit::OnMinutes(up) => n.before_on.minutes = step(n.before_on.minutes, up),
        Hit::Place | Hit::Autostart | Hit::Test | Hit::WindowsSettings | Hit::CheckUpdates => {}
    }
}

pub struct State<'a> {
    pub config: &'a Config,
    pub dark: bool,
    /// Notifications of this program are switched off in Windows.
    pub blocked: bool,
    pub update: Update,
    pub autostart: bool,
    /// Index into the returned areas, when the keyboard is used.
    pub focus: Option<usize>,
}

/// Draws the window; returns the clickable areas in tab order and the height.
pub fn draw(c: &Canvas, s: &State) -> (Vec<(Rect, Hit)>, f32) {
    let pal = palette(s.dark);
    let t = s.config.language.strings();
    let n = &s.config.notifications;
    let field = if s.dark { rgb(0x3A3D43) } else { rgb(0xE9ECF1) };
    let (left, right) = (PAD, WIDTH - PAD);
    let mut hits = Vec::new();

    c.round_rect(Rect::new(-20.0, -20.0, WIDTH + 40.0, 2000.0), 0.0, pal.card);
    let segments = |title: &str, y: f32, items: [(Hit, &str, bool); 3], hits: &mut Vec<(Rect, Hit)>| {
        c.text(title, left, y, Font(13.0, true), pal.text);
        let y = y + 16.0;
        let w = (right - left) / 3.0;
        c.round_rect(Rect::new(left, y, right - left, 30.0), 6.0, field);
        for (i, (hit, label, on)) in items.into_iter().enumerate() {
            let r = Rect::new(left + w * i as f32, y, w, 30.0);
            if on {
                c.round_rect(r, 6.0, ACCENT);
            }
            let color = if on { rgb(0xFFFFFF) } else { pal.text };
            let font = Font(12.0, on);
            c.text(label, r.x + (w - c.text_width(label, font)) / 2.0, y + 14.5, font, color);
            hits.push((r, hit));
        }
        y + 56.0
    };
    // "− 15 min +", with `x` its left edge.
    let stepper = |x: f32, y: f32, minutes: u32, live: bool, hit: fn(bool) -> Hit, hits: &mut Vec<(Rect, Hit)>| {
        let ink = if live { pal.text } else { Color(pal.text.0, 0.4) };
        c.round_rect(Rect::new(x, y - 13.0, STEPPER, 26.0), 6.0, field);
        let value = s.config.language.duration(minutes as i64 * 60);
        let font = Font(12.0, true);
        c.text(&value, x + (STEPPER - c.text_width(&value, font)) / 2.0, y - 0.5, font, ink);
        for (up, sign, x) in [(false, "−", x), (true, "+", x + STEPPER - 26.0)] {
            let font = Font(15.0, false);
            c.text(sign, x + (26.0 - c.text_width(sign, font)) / 2.0, y - 1.0, font, ink);
            if live {
                hits.push((Rect::new(x, y - 13.0, 26.0, 26.0), hit(up)));
            }
        }
    };

    let languages = LANGS.map(|(l, name)| (Hit::Language(l), name, s.config.language == l));
    c.text(t.place, left, 26.0, Font(13.0, true), pal.text);
    let r = Rect::new(left, PLACE_Y, right - left, PLACE_H);
    c.round_rect(r, 6.0, field);
    let target = &s.config.target;
    let place = format!("{} · {} {}", t.region, t.queue, target.queue);
    let cy = r.y + r.h / 2.0;
    c.text(&place, left + 12.0, cy - 0.5, TEXT, pal.text);
    for side in [-4.0, 4.0] {
        c.line(right - 18.0 + side, cy - 2.0, right - 18.0, cy + 2.0, 1.5, pal.text);
    }
    hits.push((r, Hit::Place));
    let mut y = segments(t.language, PLACE_Y + 56.0, languages, &mut hits);
    let themes = [(Theme::Auto, t.theme_auto), (Theme::Light, t.theme_light), (Theme::Dark, t.theme_dark)]
        .map(|(theme, name)| (Hit::Theme(theme), name, s.config.theme == theme));
    y = segments(t.theme, y, themes, &mut hits) + 4.0;
    let switch = |y: f32, on: bool, active: bool| {
        let r = Rect::new(right - 38.0, y - 10.0, 38.0, 20.0);
        let track = match (on, active) {
            (true, true) => ACCENT,
            (true, false) => Color(ACCENT.0, 0.4),
            _ => Color(0x808894, if active { 0.75 } else { 0.35 }),
        };
        c.round_rect(r, 10.0, track);
        c.circle(if on { r.x + 28.0 } else { r.x + 10.0 }, y, 7.0, rgb(0xFFFFFF));
        // The whole row is clickable, up to the minutes.
        r
    };
    let row = |y: f32| Rect::new(left, y - 15.0, right - left, 30.0);

    c.text(t.refresh_every, left, y, Font(13.0, true), pal.text);
    stepper(right - STEPPER, y, s.config.refresh_minutes, true, Hit::Refresh, &mut hits);
    y += 36.0;
    c.text(t.autostart, left, y, Font(13.0, true), pal.text);
    switch(y, s.autostart, true);
    hits.push((row(y), Hit::Autostart));
    y += 42.0;

    c.text(t.notifications, left, y, Font(13.0, true), pal.text);
    y += 27.0;
    c.text(t.notify_enabled, left, y, TEXT, pal.text);
    switch(y, n.enabled, true);
    hits.push((row(y), Hit::Enabled));
    y += 34.0;

    let ink = if n.enabled { pal.text } else { Color(pal.text.0, 0.4) };
    type Minutes = fn(bool) -> Hit;
    let rules: [(&Rule, &str, Hit, Minutes); 2] = [
        (&n.before_off, t.notify_before_off, Hit::BeforeOff, Hit::OffMinutes),
        (&n.before_on, t.notify_before_on, Hit::BeforeOn, Hit::OnMinutes),
    ];
    for (rule, label, hit, minutes) in rules {
        c.text(label, left, y, TEXT, ink);
        let on = switch(y, rule.enabled, n.enabled);
        let live = n.enabled && rule.enabled;
        let x = right - 38.0 - 12.0 - STEPPER;
        stepper(x, y, rule.minutes, live, minutes, &mut hits);
        if n.enabled {
            hits.push((Rect::new(on.x - 4.0, y - 15.0, on.w + 4.0, 30.0), hit));
            hits.push((Rect::new(left, y - 15.0, x - left, 30.0), hit));
        }
        y += 34.0;
    }

    c.text(t.notify_emergency, left, y, TEXT, ink);
    switch(y, n.emergency, n.enabled);
    if n.enabled {
        hits.push((row(y), Hit::Emergency));
    }
    y += 30.0;

    let button = |y: f32, label: &str| {
        let r = Rect::new(left, y, right - left, 32.0);
        c.round_rect(r, 6.0, field);
        c.text(label, left + (r.w - c.text_width(label, TEXT)) / 2.0, y + 15.5, TEXT, pal.text);
        r
    };
    hits.push((button(y, t.notify_test), Hit::Test));
    y += 32.0;
    if s.blocked {
        c.text(t.notify_blocked, left, y + 18.0, Font(12.0, false), pal.warn);
        hits.push((button(y + 34.0, t.notify_open_windows), Hit::WindowsSettings));
        y += 66.0;
    }

    hits.push((button(y + 8.0, t.update_check), Hit::CheckUpdates));
    y += 58.0;
    let status = match s.update {
        Update::NotAsked => String::new(),
        Update::Checking => format!(" · {}", t.update_checking),
        Update::Latest => format!(" · {}", t.update_latest),
        Update::Failed => format!(" · {}", t.update_failed),
    };
    c.text(&format!("{} {}{status}", t.version, crate::update::VERSION), left, y, Font(12.0, false), pal.dim);
    y -= 6.0;

    if let Some((r, _)) = s.focus.and_then(|i| hits.get(i)) {
        c.round_border(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 7.0, pal.text);
    }
    (hits, y + PAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Painter;

    fn hits(c: &Config) -> Vec<Hit> {
        let p = Painter::new().unwrap();
        let s = State { config: c, dark: false, blocked: false, update: Update::NotAsked, autostart: true, focus: None };
        p.measure(|cv| draw(cv, &s)).0.into_iter().map(|h| h.1).collect()
    }

    #[test]
    fn minutes_step_and_stop_at_the_ends() {
        assert_eq!(step(15, true), 20);
        assert_eq!(step(15, false), 10);
        assert_eq!(step(1, false), 1);
        assert_eq!(step(180, true), 180);
        assert_eq!(step(17, false), 15);
        assert_eq!(step(17, true), 20);
        assert_eq!((step_refresh(3, true), step_refresh(3, false)), (4, 3));
        assert_eq!((step_refresh(5, false), step_refresh(60, true)), (4, 60));
        assert_eq!((step_refresh(500, false), step_refresh(500, true)), (60, 60));
    }

    #[test]
    fn master_switch_disables_the_rest() {
        let mut c = Config::default();
        assert!(hits(&c).contains(&Hit::Emergency) && hits(&c).contains(&Hit::OffMinutes(true)));
        apply(&mut c, Hit::Enabled);
        let left = hits(&c);
        assert!(left.contains(&Hit::Enabled));
        assert!(!left.contains(&Hit::Emergency) && !left.contains(&Hit::BeforeOff) && !left.contains(&Hit::OnMinutes(true)));
        apply(&mut c, Hit::Theme(Theme::Dark));
        assert_eq!(c.theme, Theme::Dark);
    }
}
