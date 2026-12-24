//! The outage schedule and the question it answers: is there power now, and until when?

use crate::time::{self, DAY};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Interval {
    pub start: String,
    pub end: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRegion {
    updated_at: Option<String>,
    today_date_iso: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOperator {
    updated_at: Option<String>,
    #[serde(default)]
    has_emergency: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawQueue {
    today_intervals: Vec<Interval>,
    tomorrow_intervals: Option<Vec<Interval>>,
}

#[derive(Deserialize)]
struct Raw {
    region: RawRegion,
    operator: RawOperator,
    queue: RawQueue,
}

/// All times are seconds on a Kyiv clock (see `time`).
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub today: i64,
    pub days: i64,
    /// Outages, sorted; one that runs over midnight is a single entry.
    pub off: Vec<(i64, i64)>,
    pub emergency: bool,
    pub updated: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    /// No schedule for this moment.
    Unknown,
    /// `until` is when the state changes, or the end of the published schedule
    /// if `known` is false.
    Known { on: bool, until: i64, known: bool },
}

fn minutes(s: &str) -> Option<i64> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    let t = h * 60 + m;
    ((0..=1440).contains(&t) && (0..60).contains(&m)).then_some(t)
}

fn parse_day(iso: &str) -> Option<i64> {
    let mut p = iso.get(..10)?.split('-').map(|x| x.parse::<i64>().ok());
    Some(time::days_from_civil(p.next()??, p.next()??, p.next()??))
}

impl Schedule {
    pub fn parse(body: &str) -> Result<Self, String> {
        let raw: Raw = serde_json::from_str(body).map_err(|e| e.to_string())?;
        let today = parse_day(&raw.region.today_date_iso).ok_or("bad date")?;
        let mut off = Vec::new();
        let mut add = |day: i64, list: &[Interval]| -> Result<(), String> {
            for i in list {
                let start = minutes(&i.start).ok_or("bad interval")?;
                let mut end = minutes(&i.end).ok_or("bad interval")?;
                if end <= start {
                    end = 1440; // "22:00–00:00"
                }
                off.push((day * DAY + start * 60, day * DAY + end * 60));
            }
            Ok(())
        };
        add(today, &raw.queue.today_intervals)?;
        if let Some(t) = &raw.queue.tomorrow_intervals {
            add(today + 1, t)?;
        }
        off.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (s, e) in off {
            match merged.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        Ok(Self {
            today,
            days: 1 + raw.queue.tomorrow_intervals.is_some() as i64,
            off: merged,
            emergency: raw.operator.has_emergency,
            updated: raw.operator.updated_at.or(raw.region.updated_at).unwrap_or_default(),
        })
    }

    pub fn end(&self) -> i64 {
        (self.today + self.days) * DAY
    }

    pub fn covers(&self, day: i64) -> bool {
        (self.today..self.today + self.days).contains(&day)
    }

    pub fn status(&self, now: i64) -> Status {
        if !self.covers(now.div_euclid(DAY)) {
            return Status::Unknown;
        }
        let end = self.end();
        if let Some(&(_, e)) = self.off.iter().find(|&&(s, e)| s <= now && now < e) {
            return Status::Known { on: false, until: e, known: e < end };
        }
        match self.off.iter().find(|&&(s, _)| s > now) {
            Some(&(s, _)) => Status::Known { on: true, until: s, known: true },
            None => Status::Known { on: true, until: end, known: false },
        }
    }

    /// Outages of one day, clipped to it, in seconds from its midnight.
    pub fn day_outages(&self, day: i64) -> Vec<(i64, i64)> {
        let base = day * DAY;
        self.off
            .iter()
            .map(|&(s, e)| ((s - base).max(0), (e - base).min(DAY)))
            .filter(|(s, e)| s < e)
            .collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample(today: &str, tomorrow: &str, emergency: bool) -> Schedule {
        Schedule::parse(&format!(
            r#"{{"region":{{"updatedAt":"00:33","todayDateIso":"2026-12-25"}},
               "operator":{{"updatedAt":"00:33","hasEmergency":{emergency}}},
               "queue":{{"id":"3.1","todayIntervals":{today},"tomorrowIntervals":{tomorrow}}}}}"#
        ))
        .unwrap()
    }

    pub const REAL: &str = r#"[{"start":"09:00","end":"11:00","durationMinutes":120},
        {"start":"15:00","end":"17:30","durationMinutes":150},
        {"start":"21:00","end":"22:30","durationMinutes":90}]"#;

    pub fn at(day: i64, h: i64, m: i64) -> i64 {
        (time::days_from_civil(2026, 12, 25) + day) * DAY + h * 3600 + m * 60
    }

    #[test]
    fn follows_the_day() {
        let s = sample(REAL, "null", false);
        let known = |on, until| Status::Known { on, until, known: true };
        assert_eq!(s.status(at(0, 0, 26)), known(true, at(0, 9, 0)));
        assert_eq!(s.status(at(0, 9, 0)), known(false, at(0, 11, 0)));
        assert_eq!(s.status(at(0, 10, 59)), known(false, at(0, 11, 0)));
        assert_eq!(s.status(at(0, 11, 0)), known(true, at(0, 15, 0)));
        // Nothing is known past midnight until tomorrow is published.
        assert_eq!(s.status(at(0, 23, 0)), Status::Known { on: true, until: at(1, 0, 0), known: false });
        assert_eq!(s.status(at(1, 0, 0)), Status::Unknown);
        assert_eq!(s.status(at(-1, 23, 59)), Status::Unknown);
    }

    #[test]
    fn outage_over_midnight_is_one_outage() {
        let s = sample(
            r#"[{"start":"22:00","end":"24:00"}]"#,
            r#"[{"start":"00:00","end":"02:30"}]"#,
            false,
        );
        assert_eq!(s.status(at(0, 23, 0)), Status::Known { on: false, until: at(1, 2, 30), known: true });
        assert_eq!(s.day_outages(s.today), [(22 * 3600, DAY)]);
        assert_eq!(s.day_outages(s.today + 1), [(0, 9000)]);
    }

    #[test]
    fn unknown_end_of_outage() {
        let s = sample(r#"[{"start":"22:00","end":"00:00"}]"#, "null", false);
        assert_eq!(s.status(at(0, 23, 0)), Status::Known { on: false, until: at(1, 0, 0), known: false });
    }

    #[test]
    fn rejects_garbage() {
        assert!(Schedule::parse("{}").is_err());
        assert!(Schedule::parse("<html>").is_err());
    }
}
