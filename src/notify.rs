//! Decides when to notify. Sending is in `toast`.

use crate::config::Notifications;
use crate::model::{Schedule, Status};
use crate::time;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The power changes at `at` (Kyiv clock), `left` seconds from now.
    Change { turns_on: bool, at: i64, left: i64 },
    EmergencyStarted,
    EmergencyEnded,
    Updated,
    Test,
}

/// `told` is the change already announced; every change is announced once,
/// and again only if the operator moves it.
pub fn upcoming(n: &Notifications, s: &Schedule, utc: i64, told: &mut Option<i64>) -> Option<Event> {
    let Status::Known { on, until, known: true } = s.status(time::to_local(utc)) else { return None };
    let rule = if on { &n.before_off } else { &n.before_on };
    let left = time::to_utc(until) - utc;
    if !n.enabled || !rule.enabled || left <= 0 || left > rule.minutes as i64 * 60 || *told == Some(until) {
        return None;
    }
    *told = Some(until);
    Some(Event::Change { turns_on: !on, at: until, left })
}

/// `before` is the previous schedule of the same queue, if there was one.
pub fn emergency(n: &Notifications, before: Option<&Schedule>, after: &Schedule) -> Option<Event> {
    if !n.enabled || !n.emergency {
        return None;
    }
    match (before.and_then(|s| s.emergency), after.emergency) {
        (Some(false) | None, Some(true)) => Some(Event::EmergencyStarted),
        (Some(true), Some(false)) => Some(Event::EmergencyEnded),
        _ => None, // no change, or the source does not tell
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{REAL, at, sample};

    fn rules() -> Notifications {
        let mut n = Notifications::default();
        n.before_off.minutes = 15;
        n.before_on.minutes = 30;
        n
    }

    #[test]
    fn each_change_is_announced_once() {
        let (n, s, mut told) = (rules(), sample(REAL, "null", false), None);
        let mut go = |h, m| upcoming(&n, &s, time::to_utc(at(0, h, m)), &mut told);
        assert_eq!(go(8, 44), None);
        assert_eq!(go(8, 45), Some(Event::Change { turns_on: false, at: at(0, 9, 0), left: 900 }));
        assert_eq!(go(8, 50), None);
        assert_eq!(go(10, 29), None);
        assert_eq!(go(10, 30), Some(Event::Change { turns_on: true, at: at(0, 11, 0), left: 1800 }));
        // The computer slept through the moment: tell what is still ahead.
        assert_eq!(go(14, 57), Some(Event::Change { turns_on: false, at: at(0, 15, 0), left: 180 }));
        // Midnight is only the end of the published schedule, not a change.
        assert_eq!(go(23, 55), None);
    }

    #[test]
    fn a_moved_change_is_announced_again() {
        let (n, mut told) = (rules(), None);
        let now = time::to_utc(at(0, 8, 50));
        assert!(upcoming(&n, &sample(REAL, "null", false), now, &mut told).is_some());
        let moved = sample(r#"[{"start":"09:03","end":"11:00"}]"#, "null", false);
        assert!(upcoming(&n, &moved, now, &mut told).is_some());
    }

    #[test]
    fn switches_are_respected() {
        let s = sample(REAL, "null", false);
        let e = sample(REAL, "null", true);
        let off_soon = time::to_utc(at(0, 8, 50));
        let on_soon = time::to_utc(at(0, 10, 50));

        let mut n = rules();
        n.enabled = false;
        assert_eq!(upcoming(&n, &s, off_soon, &mut None), None);
        assert_eq!(emergency(&n, Some(&s), &e), None);

        let mut n = rules();
        n.before_off.enabled = false;
        n.emergency = false;
        assert_eq!(upcoming(&n, &s, off_soon, &mut None), None);
        assert!(upcoming(&n, &s, on_soon, &mut None).is_some());
        assert_eq!(emergency(&n, Some(&s), &e), None);
    }

    #[test]
    fn emergency_start_and_end() {
        let (n, calm, bad) = (rules(), sample("[]", "null", false), sample("[]", "null", true));
        assert_eq!(emergency(&n, None, &calm), None);
        assert_eq!(emergency(&n, None, &bad), Some(Event::EmergencyStarted));
        assert_eq!(emergency(&n, Some(&calm), &bad), Some(Event::EmergencyStarted));
        assert_eq!(emergency(&n, Some(&bad), &bad), None);
        assert_eq!(emergency(&n, Some(&bad), &calm), Some(Event::EmergencyEnded));
        // A source that says nothing about emergencies does not end one.
        let silent = Schedule { emergency: None, ..calm.clone() };
        assert_eq!(emergency(&n, Some(&bad), &silent), None);
        assert_eq!(emergency(&n, Some(&calm), &silent), None);
    }
}
