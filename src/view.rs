//! What the taskbar widget and its popup look like.

use crate::api;
use crate::canvas::{Bitmap, Canvas, Color, Font, Painter, Rect, rgb};
use crate::config::Target;
use crate::i18n::Lang;
use crate::model::{Schedule, Status};
use crate::time::{self, DAY};

pub struct View<'a> {
    pub lang: Lang,
    pub target: &'a Target,
    pub schedule: Option<&'a Schedule>,
    pub error: Option<api::Error>,
    pub utc: i64,
}

const YELLOW: Color = rgb(0xF7B500);
const RED: Color = rgb(0xE5352B);
const GREY: Color = rgb(0x8E96A3);
const BAR_ON: Color = rgb(0x7FE07A);
const BAR_OFF: Color = rgb(0x98A2B3);
const PILL_ON: Color = rgb(0x16803A);
const PILL_OFF: Color = rgb(0xC4281F);

/// Room around the popup card for its shadow.
pub const SHADOW: f32 = 14.0;
const CARD_W: f32 = 400.0;
const PAD: f32 = 14.0;

pub struct Palette {
    pub card: Color,
    pub border: Color,
    pub text: Color,
    pub dim: Color,
    pub warn: Color,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            card: rgb(0x2B2D31),
            border: Color(0xFFFFFF, 0.12),
            text: rgb(0xF5F6F7),
            dim: rgb(0xB6BCC6),
            warn: rgb(0xFF9A8F),
        }
    } else {
        Palette {
            card: rgb(0xFBFCFD),
            border: Color(0x000000, 0.12),
            text: rgb(0x14171C),
            dim: rgb(0x59616E),
            warn: rgb(0xB3261E),
        }
    }
}

impl View<'_> {
    pub fn local(&self) -> i64 {
        time::to_local(self.utc)
    }

    pub fn status(&self) -> Status {
        self.schedule.map_or(Status::Unknown, |s| s.status(self.local()))
    }

    /// Real seconds until a Kyiv clock shows `local`, correct across clock changes.
    fn left(&self, local: i64) -> String {
        self.lang.duration(time::to_utc(local) - self.utc)
    }

    pub fn widget_text(&self) -> String {
        match self.status() {
            Status::Unknown => "—".into(),
            Status::Known { until, known, .. } => {
                let more = if known { "" } else { "> " };
                let alert = if self.schedule.is_some_and(|s| s.emergency == Some(true)) { "! " } else { "" };
                format!("{alert}{more}{}", self.left(until))
            }
        }
    }

    /// The second line on a normal taskbar: "до 09:00".
    pub fn widget_note(&self) -> String {
        match self.status() {
            Status::Unknown => self.lang.strings().no_data.into(),
            Status::Known { until, known, .. } => {
                format!("{} {}", self.lang.strings().until, time::hhmm(until, !known))
            }
        }
    }

    fn dot(&self) -> Color {
        match self.status() {
            Status::Unknown => GREY,
            Status::Known { on: true, .. } => YELLOW,
            Status::Known { on: false, .. } => RED,
        }
    }
}

/// Taskbars at least this tall get two lines. In Windows 11 the small one is 32
/// logical pixels and the normal one 48.
const TWO_LINES: f32 = 42.0;

/// `height` is the taskbar height in physical pixels; the width follows the text.
/// A small taskbar gets one line, a normal one two, like the system clock.
pub fn widget(p: &Painter, v: &View, height: i32, scale: f32, dark: bool, hover: bool) -> windows::core::Result<Bitmap> {
    let h = height as f32 / scale;
    let tall = h >= TWO_LINES;
    let (font, note_font) = (Font(if tall { 13.0 } else { 12.0 }, tall), Font(12.0, false));
    let (pad, dot, gap) = if tall { (10.0, 16.0, 9.0) } else { (8.0, 12.0, 6.0) };
    let (text, note) = (v.widget_text(), v.widget_note());
    let text_w = p.measure(|c| {
        let w = c.text_width(&text, font);
        if tall { w.max(c.text_width(&note, note_font)) } else { w }
    });
    let w = pad + dot + gap + text_w + pad;
    p.paint((w * scale).ceil() as i32, height, scale, |c| {
        // Fully transparent pixels do not receive the mouse, so keep a trace of alpha.
        c.round_rect(Rect::new(-9.0, -9.0, w + 18.0, h + 18.0), 0.0, Color(0x808080, 0.006));
        if hover {
            let fill = if dark { Color(0xFFFFFF, 0.10) } else { Color(0xFFFFFF, 0.70) };
            let inset = if tall { 4.0 } else { 2.0 };
            c.round_rect(Rect::new(0.0, inset, w, h - 2.0 * inset), 4.0, fill);
        }
        let (x, y) = (pad + dot / 2.0, h / 2.0);
        // A darker rim keeps the yellow visible on a light taskbar.
        c.circle(x, y, dot / 2.0, if dark { v.dot() } else { Color(0x000000, 0.35) });
        c.circle(x, y, dot / 2.0 - if dark { 0.0 } else { 0.75 }, v.dot());
        let ink = if dark { rgb(0xFFFFFF) } else { rgb(0x1B1B1B) };
        let left = pad + dot + gap;
        if tall {
            c.text(&text, left, y - 8.5, font, ink);
            c.text(&note, left, y + 7.5, note_font, Color(ink.0, 0.75));
        } else {
            c.text(&text, left, y - 0.5, font, ink);
        }
    })
}

pub fn popup(p: &Painter, v: &View, scale: f32, dark: bool) -> windows::core::Result<Bitmap> {
    let height = p.measure(|c| card(c, v, dark, 0.0));
    let px = |x: f32| ((x + 2.0 * SHADOW) * scale).ceil() as i32;
    p.paint(px(CARD_W), px(height), scale, |c| card(c, v, dark, height))
}

/// Draws the popup and returns the height it needs.
fn card(c: &Canvas, v: &View, dark: bool, height: f32) -> f32 {
    let pal = palette(dark);
    let s = v.lang.strings();
    let (left, right) = (SHADOW + PAD, SHADOW + CARD_W - PAD);
    let small = Font(11.0, false);

    for i in 0..SHADOW as i32 {
        let g = i as f32;
        let r = Rect::new(SHADOW - g, SHADOW - g + 2.0, CARD_W + 2.0 * g, height + 2.0 * g - 2.0);
        c.round_rect(r, 10.0 + g, Color(0x000000, 0.012));
    }
    let frame = Rect::new(SHADOW, SHADOW, CARD_W, height);
    c.round_rect(frame, 10.0, pal.card);
    c.round_border(frame, 10.0, pal.border);

    let status = v.status();
    let mut y = SHADOW + 20.0;
    let title = match status {
        Status::Unknown => s.no_data,
        Status::Known { on: true, .. } => s.power_on,
        Status::Known { on: false, .. } => s.power_off,
    };
    c.circle(left + 6.0, y + 1.0, 6.0, v.dot());
    c.text(title, left + 19.0, y, Font(15.0, true), pal.text);
    let place = format!("{} · {} {}", s.region, s.queue, v.target.queue);
    c.text_right(&place, right, y, small, pal.dim);

    y += 21.0;
    let detail = match status {
        Status::Known { on, until, known: true } => {
            v.lang.next_change(on, &time::hhmm(until, false), &v.left(until))
        }
        Status::Known { on, until, known: false } => {
            let lead = if on { s.no_outages_until } else { s.off_until_at_least };
            format!("{lead} {}", time::hhmm(until, true))
        }
        Status::Unknown if v.error.is_none() => s.loading.into(),
        Status::Unknown => String::new(),
    };
    if !detail.is_empty() {
        c.text(&detail, left, y, Font(12.0, false), pal.text);
        y += 15.0;
    }

    if let Some(sch) = v.schedule.filter(|_| status != Status::Unknown) {
        let now = v.local();
        let day = now.div_euclid(DAY);
        let on = matches!(status, Status::Known { on: true, .. });
        y = marker_and_bar(c, &pal, v.lang, sch, day, now, on, (left, right), y);
        if sch.covers(day + 1) {
            let head = format!("{}, {}", s.tomorrow, time::ddmm(day + 1));
            c.text(&head, left, y + 5.0, Font(11.0, true), pal.text);
            y = bar(c, &pal, sch, day + 1, (left, right), y + 15.0);
        }
        if sch.emergency == Some(true) {
            c.text(s.emergency, left, y + 5.0, Font(11.0, true), pal.warn);
            y += 17.0;
        }
        let off: i64 = sch.day_outages(day).iter().map(|(a, b)| b - a).sum();
        let total = if off == 0 {
            s.no_outages_today.to_string()
        } else {
            format!("{} {}", s.today_total, v.lang.duration(off))
        };
        c.text(&total, left, y + 5.0, Font(11.0, true), pal.text);
        let source = format!("{} {}", s.updated, sch.updated);
        c.text_right(&source, right, y + 5.0, small, pal.dim);
        y += 17.0;
    }

    if let Some(e) = v.error {
        let msg = match e {
            api::Error::Offline => s.offline,
            api::Error::QueueGone => s.queue_gone,
            api::Error::NotPublished => s.not_published,
            api::Error::RateLimit => s.rate_limit,
            api::Error::Server => s.server,
        };
        c.text(msg, left, y + 5.0, small, pal.warn);
        y += 17.0;
    }
    y + 5.0 - SHADOW
}

#[allow(clippy::too_many_arguments)]
fn marker_and_bar(
    c: &Canvas,
    pal: &Palette,
    lang: Lang,
    sch: &Schedule,
    day: i64,
    now: i64,
    on: bool,
    (left, right): (f32, f32),
    y: f32,
) -> f32 {
    let color = if on { PILL_ON } else { PILL_OFF };
    let x = left + (right - left) * now.rem_euclid(DAY) as f32 / DAY as f32;
    let label = format!("{} {}", lang.strings().now, time::hhmm(now, false));
    let font = Font(11.0, true);
    let w = c.text_width(&label, font) + 12.0;
    let px = (x - w / 2.0).clamp(left, right - w);
    c.round_rect(Rect::new(px, y, w, 18.0), 5.0, color);
    c.text(&label, px + 6.0, y + 8.5, font, rgb(0xFFFFFF));
    let end = bar(c, pal, sch, day, (left, right), y + 24.0);
    // Drawn last, over the bar.
    let x = x.clamp(left + 5.0, right - 5.0);
    c.line(x, y + 17.0, x, y + 32.0, 2.0, color);
    c.circle(x, y + 32.0, 5.0, rgb(0xFFFFFF));
    c.circle(x, y + 32.0, 3.5, color);
    end
}

/// One day as a strip with the times of every change under it.
fn bar(c: &Canvas, pal: &Palette, sch: &Schedule, day: i64, (left, right): (f32, f32), y: f32) -> f32 {
    const H: f32 = 16.0;
    let strip = Rect::new(left, y, right - left, H);
    let x = |secs: i64| left + (right - left) * secs as f32 / DAY as f32;
    let outages = sch.day_outages(day);
    c.round_rect(strip, H / 2.0, BAR_ON);
    let mut marks = vec![0, DAY];
    for &(a, b) in &outages {
        c.bar_slice(strip, x(a), x(b), BAR_OFF);
        marks.extend([a, b]);
    }

    // The ends of the day come first; the rest take the first row with room.
    let mut placed: Vec<(f32, f32, usize)> = Vec::new();
    for (i, &m) in marks.iter().enumerate() {
        if marks[..i].contains(&m) {
            continue;
        }
        let label = time::hhmm(m, m == DAY);
        let font = Font(10.0, false);
        let w = c.text_width(&label, font);
        let at = (x(m) - w / 2.0).clamp(left, right - w);
        let free = |row: usize| placed.iter().all(|&(a, b, r)| r != row || at + w + 4.0 < a || at > b + 4.0);
        let Some(row) = (0..3).find(|&r| free(r)) else { continue };
        placed.push((at, at + w, row));
        let ly = y + H + 11.0 + row as f32 * 11.0;
        c.line(x(m).clamp(left + 0.5, right - 0.5), y + H + 1.0, x(m).clamp(left + 0.5, right - 0.5), ly - 6.0, 1.0, pal.border);
        c.text(&label, at, ly, font, pal.dim);
    }
    let rows = placed.iter().map(|p| p.2).max().unwrap_or(0);
    y + H + 21.0 + rows as f32 * 11.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{REAL, at, sample};

    fn view<'a>(lang: Lang, target: &'a Target, s: Option<&'a Schedule>, local: i64) -> View<'a> {
        View { lang, target, schedule: s, error: None, utc: time::to_utc(local) }
    }

    #[test]
    fn widget_texts() {
        let t = Target::default();
        let s = sample(REAL, "null", false);
        assert_eq!(view(Lang::Uk, &t, Some(&s), at(0, 0, 36)).widget_text(), "8 год 24 хв");
        assert_eq!(view(Lang::En, &t, Some(&s), at(0, 10, 30)).widget_text(), "30m");
        assert_eq!(view(Lang::Ru, &t, Some(&s), at(0, 23, 0)).widget_text(), "> 1 ч");
        assert_eq!(view(Lang::Uk, &t, None, at(0, 0, 0)).widget_text(), "—");
        let e = sample("[]", "[]", true);
        assert_eq!(view(Lang::Uk, &t, Some(&e), at(0, 12, 0)).widget_text(), "! > 36 год");
    }

    #[test]
    fn widget_notes() {
        let t = Target::default();
        let s = sample(REAL, "null", false);
        assert_eq!(view(Lang::Uk, &t, Some(&s), at(0, 0, 36)).widget_note(), "до 09:00");
        assert_eq!(view(Lang::En, &t, Some(&s), at(0, 23, 0)).widget_note(), "until 24:00");
        assert_eq!(view(Lang::Ru, &t, None, at(0, 0, 0)).widget_note(), "Нет данных");
    }

    #[test]
    fn widget_fits_the_taskbar() {
        let (p, t) = (Painter::new().unwrap(), Target::default());
        let s = sample(REAL, "null", false);
        let v = view(Lang::Uk, &t, Some(&s), at(0, 0, 36));
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for logical in [32.0, 48.0] {
                let h = (logical * scale) as i32;
                let b = widget(&p, &v, h, scale, false, false).unwrap();
                assert_eq!(b.height, h);
                assert!((b.width as f32 / scale) < 130.0, "{} at {scale}", b.width);
            }
        }
    }

    /// Writes pictures of every state to %SVITLO_PREVIEW% for a look by eye.
    #[test]
    #[ignore]
    fn previews() {
        let dir = std::path::PathBuf::from(std::env::var("SVITLO_PREVIEW").unwrap());
        let p = Painter::new().unwrap();
        let t = Target::default();
        let real = sample(REAL, "null", false);
        let dense = sample(
            r#"[{"start":"00:00","end":"01:30"},{"start":"02:00","end":"03:00"},{"start":"03:30","end":"04:30"},{"start":"22:00","end":"24:00"}]"#,
            r#"[{"start":"00:00","end":"02:30"},{"start":"09:00","end":"12:30"}]"#,
            true,
        );
        let mut offline = view(Lang::Ru, &t, Some(&real), at(0, 23, 30));
        offline.error = Some(api::Error::Offline);
        let mut bad = view(Lang::Uk, &t, None, at(0, 1, 0));
        bad.error = Some(api::Error::Server);
        let cases = [
            ("uk-on", view(Lang::Uk, &t, Some(&real), at(0, 0, 36)), false, 1.0),
            ("uk-on-dark", view(Lang::Uk, &t, Some(&real), at(0, 12, 10)), true, 1.0),
            ("ru-off", view(Lang::Ru, &t, Some(&real), at(0, 16, 5)), false, 1.0),
            ("en-dense", view(Lang::En, &t, Some(&dense), at(0, 23, 50)), true, 1.5),
            ("ru-offline", offline, false, 1.0),
            ("uk-nodata", bad, false, 1.0),
        ];
        for (name, v, dark, scale) in cases {
            let back = if dark { 0x1C1C1C } else { 0xE4EAF3 };
            save(&popup(&p, &v, scale, dark).unwrap(), &dir.join(format!("{name}.bmp")), back);
            let h = (32.0 * scale) as i32;
            save(&widget(&p, &v, h, scale, dark, false).unwrap(), &dir.join(format!("{name}-bar.bmp")), back);
            save(&widget(&p, &v, h, scale, dark, true).unwrap(), &dir.join(format!("{name}-hover.bmp")), back);
            let h = (48.0 * scale) as i32;
            save(&widget(&p, &v, h, scale, dark, false).unwrap(), &dir.join(format!("{name}-tall.bmp")), back);
            save(&widget(&p, &v, h, scale, dark, true).unwrap(), &dir.join(format!("{name}-tallhover.bmp")), back);
        }
    }

    /// Raw premultiplied BGRA pictures of the popup for docs/brand/make.py.
    #[test]
    #[ignore]
    fn brand_shots() {
        let Ok(dir) = std::env::var("SVITLO_BRAND") else { return };
        let (p, t) = (Painter::new().unwrap(), Target::default());
        let real = sample(REAL, "null", false);
        for (name, lang) in [("uk", Lang::Uk), ("ru", Lang::Ru), ("en", Lang::En)] {
            let b = popup(&p, &view(lang, &t, Some(&real), at(0, 12, 20)), 2.0, false).unwrap();
            let bytes: Vec<u8> = b.pixels().iter().flat_map(|p| p.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}-{}x{}.bgra", b.width, b.height), bytes).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn settings_previews() {
        use crate::config::{Config, Theme};
        use crate::settings::{State, Update, WIDTH, draw};
        let dir = std::path::PathBuf::from(std::env::var("SVITLO_PREVIEW").unwrap());
        let p = Painter::new().unwrap();
        for (name, lang, theme, enabled, blocked, focus) in [
            ("set-uk", Lang::Uk, Theme::Light, true, false, None),
            ("set-ru", Lang::Ru, Theme::Dark, true, true, Some(4)),
            ("set-en", Lang::En, Theme::Auto, false, false, None),
        ] {
            let mut c = Config { language: lang, theme, ..Default::default() };
            c.notifications.enabled = enabled;
            c.notifications.before_on.enabled = false;
            c.notifications.before_off.minutes = 90;
            let s = State { config: &c, dark: theme == Theme::Dark, blocked, update: if blocked { Update::Latest } else { Update::Checking }, autostart: !blocked, focus };
            let h = p.measure(|cv| draw(cv, &s)).1;
            save(&p.paint(WIDTH as i32, h as i32, 1.0, |cv| draw(cv, &s)).unwrap(), &dir.join(format!("{name}.bmp")), 0);
        }
    }

    fn save(b: &Bitmap, path: &std::path::Path, back: u32) {
        let mut out = b"BM".to_vec();
        let size = 54 + b.pixels().len() as u32 * 4;
        for v in [size, 0, 54, 40, b.width as u32, (-b.height) as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        for &p in b.pixels() {
            let a = p >> 24;
            let mix = |s: u32| ((p >> s & 255) + (back >> s & 255) * (255 - a) / 255).min(255) << s;
            out.extend((0xFF000000 | mix(0) | mix(8) | mix(16)).to_le_bytes());
        }
        std::fs::write(path, out).unwrap();
    }
}
