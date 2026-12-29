//! The outage table on the site of Poltavaoblenergo, the grid operator.
//! Read the same way as the Ritm portal does it (js/data.js there).

use crate::http::{self, Offline};
use crate::time;

const MONTHS: [&str; 12] = [
    "січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада",
    "грудня",
];
const SLOTS: usize = 48;

/// Queue id and its half-hours, `true` where the power is off.
pub type Day = Vec<(String, [bool; SLOTS])>;

/// The first "29 грудня 2026" in the page, as days since 1970.
fn stated_date(page: &str) -> Option<i64> {
    let words: Vec<&str> = page.split(|c: char| c.is_whitespace() || c == '<' || c == '>').filter(|w| !w.is_empty()).collect();
    words.windows(3).find_map(|w| {
        let month = MONTHS.iter().position(|m| *m == w[1])? as i64 + 1;
        let day: i64 = w[0].parse().ok().filter(|d| (1..=31).contains(d))?;
        let year: i64 = w[2].get(..4)?.parse().ok()?;
        Some(time::days_from_civil(year, month, day))
    })
}

/// "3.1: 09:00–09:30 — «Вимкнено», електроенергія відсутня"
fn cell(title: &str) -> Option<(&str, usize, bool)> {
    let (queue, rest) = title.split_once(": ")?;
    let (main, sub) = queue.split_once('.')?;
    let digit = |s: &str| s.len() == 1 && s.as_bytes()[0].is_ascii_digit();
    let (time, state) = rest.split_once(" — ")?;
    let (h, m) = time.split_once('–')?.0.split_once(':')?;
    let minutes = h.parse::<usize>().ok()? * 60 + m.parse::<usize>().ok()?;
    let slot = minutes / 30;
    (digit(main) && digit(sub) && minutes % 30 == 0 && slot < SLOTS).then_some((queue, slot, state.contains("Вимкнено")))
}

/// `None` if there is no schedule for that day, or the page is about another day.
fn parse(page: &str, day: i64) -> Option<Day> {
    if stated_date(page).is_some_and(|d| d != day) {
        return None;
    }
    let mut rows: Vec<(String, [Option<bool>; SLOTS])> = Vec::new();
    for title in page.split("title=\"").skip(1).filter_map(|t| t.split('"').next()) {
        let Some((queue, slot, off)) = cell(title) else { continue };
        let i = rows.iter().position(|r| r.0 == queue).unwrap_or_else(|| {
            rows.push((queue.to_string(), [None; SLOTS]));
            rows.len() - 1
        });
        // The table is on the page twice; the first one counts.
        rows[i].1[slot].get_or_insert(off);
    }
    let whole = |(queue, row): (String, [Option<bool>; SLOTS])| {
        row.iter().all(Option::is_some).then(|| (queue, row.map(|x| x == Some(true))))
    };
    let days: Day = rows.into_iter().filter_map(whole).collect();
    (!days.is_empty()).then_some(days)
}

/// The site answers with an empty page while a day has no schedule.
pub fn day(day: i64) -> Result<Option<Day>, Offline> {
    let (y, m, d) = time::civil_from_days(day);
    let form = format!("seldate=%7B%22date_in%22%3A%22{d:02}-{m:02}-{y}%22%7D");
    match http::post("www.poe.pl.ua", "/customs/newgpv-info.php", &form)? {
        (200, body) => Ok(parse(&String::from_utf8_lossy(&body), day)),
        _ => Err(Offline),
    }
}

fn intervals(slots: &[bool; SLOTS]) -> Vec<serde_json::Value> {
    let hhmm = |slot: usize| format!("{:02}:{:02}", slot / 2, slot % 2 * 30);
    let mut out = Vec::new();
    let mut from = None;
    for slot in 0..=SLOTS {
        let off = slot < SLOTS && slots[slot];
        match (from, off) {
            (None, true) => from = Some(slot),
            (Some(start), false) => {
                out.push(serde_json::json!({ "start": hhmm(start), "end": hhmm(slot) }));
                from = None;
            }
            _ => {}
        }
    }
    out
}

/// The same form as the portal's own answer, see `model::Region`. The table does not
/// tell about emergency outages, so nothing is said about them.
pub fn to_json(day: i64, updated: &str, today: &Day, tomorrow: Option<&Day>) -> String {
    let (y, m, d) = time::civil_from_days(day);
    let queues: Vec<_> = today
        .iter()
        .map(|(id, slots)| {
            let next = tomorrow.and_then(|t| t.iter().find(|q| q.0 == *id)).map(|q| intervals(&q.1));
            serde_json::json!({ "id": id, "todayIntervals": intervals(slots), "tomorrowIntervals": next })
        })
        .collect();
    serde_json::json!({
        "todayDateIso": format!("{y}-{m:02}-{d:02}"),
        "updatedAt": updated,
        "operators": [{
            "key": "poltavska_oblast_oblenergo",
            "name": "АТ «Полтаваобленерго»",
            "type": "oblenergo",
            "queues": queues,
        }],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Target;
    use crate::model::Region;

    fn page(date: &str, off: &[usize]) -> String {
        let cells: String = (0..SLOTS)
            .map(|s| {
                let state = if off.contains(&s) { "«Вимкнено», електроенергія відсутня" } else { "«Увімкнено», електроенергія наявна" };
                let (a, b) = (s * 30, s * 30 + 30);
                format!("<td title=\"3.1: {:02}:{:02}–{:02}:{:02} — {state}\"></td>", a / 60, a % 60, b / 60, b % 60)
            })
            .collect();
        format!("<p>області <b>{date} року</b></p><th title=\"з 00:00 по 01:00\"></th>{cells}")
    }

    #[test]
    fn table_becomes_a_schedule() {
        let today = time::days_from_civil(2026, 12, 29);
        let a = parse(&page("29 грудня 2026", &[18, 19, 20, 46, 47]), today).unwrap();
        let b = parse(&page("30 грудня 2026", &[0, 1]), today + 1).unwrap();
        let region = Region::parse(&to_json(today, "21:20", &a, Some(&b))).unwrap();
        let s = region.schedule(&Target::default()).unwrap();
        let at = |day: i64, half: i64| (today + day) * time::DAY + half * 1800;
        assert_eq!(s.off, [(at(0, 18), at(0, 21)), (at(0, 46), at(1, 2))]);
        assert_eq!((s.days, s.emergency, s.updated.as_str()), (2, None, "21:20"));
    }

    #[test]
    fn other_day_or_broken_table_is_no_schedule() {
        let today = time::days_from_civil(2026, 12, 29);
        assert!(parse("", today).is_none());
        assert!(parse(&page("28 грудня 2026", &[]), today).is_none());
        let cut = page("29 грудня 2026", &[1]).replace("3.1: 12:00", "x");
        assert!(parse(&cut, today).is_none());
    }
}
