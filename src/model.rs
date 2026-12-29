//! The outage schedule and the question it answers: is there power now, and until when?

use crate::config::Target;
use crate::time::{self, DAY};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Interval {
    pub start: String,
    pub end: String,
}

/// The server's answer: the whole region, so that changing the queue needs no request.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    today_date_iso: String,
    #[serde(default)]
    updated_at: Option<String>,
    pub operators: Vec<Operator>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Operator {
    pub key: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    updated_at: Option<String>,
    /// Missing when the source does not tell.
    has_emergency: Option<bool>,
    pub queues: Vec<Queue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub id: String,
    today_intervals: Vec<Interval>,
    tomorrow_intervals: Option<Vec<Interval>>,
}

impl Region {
    /// Fails on an answer that is not a usable schedule, whichever queue is chosen.
    pub fn parse(body: &str) -> Result<Self, String> {
        let region: Self = serde_json::from_str(body).map_err(|e| e.to_string())?;
        for op in &region.operators {
            for q in &op.queues {
                Schedule::new(&region, op, q)?;
            }
        }
        Ok(region)
    }

    pub fn is_for(&self, day: i64) -> bool {
        parse_day(&self.today_date_iso) == Some(day)
    }

    /// `None` if there is no such queue.
    pub fn schedule(&self, t: &Target) -> Option<Schedule> {
        let op = self.operators.iter().find(|o| o.key == t.operator)?;
        let queue = op.queues.iter().find(|q| q.id == t.queue)?;
        Schedule::new(self, op, queue).ok()
    }
}

/// All times are seconds on a Kyiv clock (see `time`).
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub today: i64,
    pub days: i64,
    /// Outages, sorted; one that runs over midnight is a single entry.
    pub off: Vec<(i64, i64)>,
    /// `None` if the source does not tell.
    pub emergency: Option<bool>,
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
    fn new(region: &Region, operator: &Operator, queue: &Queue) -> Result<Self, String> {
        let today = parse_day(&region.today_date_iso).ok_or("bad date")?;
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
        add(today, &queue.today_intervals)?;
        if let Some(t) = &queue.tomorrow_intervals {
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
            days: 1 + queue.tomorrow_intervals.is_some() as i64,
            off: merged,
            emergency: operator.has_emergency,
            updated: operator.updated_at.clone().or_else(|| region.updated_at.clone()).unwrap_or_default(),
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

    pub fn region(today: &str, tomorrow: &str, emergency: bool) -> Region {
        Region::parse(&format!(
            r#"{{"updatedAt":"00:30","todayDateIso":"2026-12-25","operators":[
                {{"key":"poltavska_oblast_oblenergo","name":"","type":"oblenergo","updatedAt":"00:33","hasEmergency":{emergency},
                 "queues":[{{"id":"1.1","todayIntervals":[],"tomorrowIntervals":null}},
                           {{"id":"3.1","todayIntervals":{today},"tomorrowIntervals":{tomorrow}}}]}}]}}"#
        ))
        .unwrap()
    }

    pub fn sample(today: &str, tomorrow: &str, emergency: bool) -> Schedule {
        region(today, tomorrow, emergency).schedule(&Target::default()).unwrap()
    }

    #[test]
    fn any_queue_comes_from_one_answer() {
        let r = region(REAL, "null", false);
        let pick = |queue: &str| r.schedule(&Target { queue: queue.into(), ..Default::default() });
        assert_eq!(pick("3.1").unwrap().off.len(), 3);
        assert!(pick("1.1").unwrap().off.is_empty());
        assert!(pick("9.9").is_none());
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
        assert!(Region::parse("{}").is_err());
        assert!(Region::parse("<html>").is_err());
    }
}
