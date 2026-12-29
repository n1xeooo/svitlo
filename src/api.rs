//! The schedule, the same as the Ritm portal shows: https://ritm-poltava.pages.dev/#/svitlo
//!
//! The portal has two sources, and its owner chooses which comes first. If it is the
//! portal's own copy, `/api/light` returns it. If it is the grid operator, `/api/light`
//! says `off`, and the page reads the operator's table by itself; the copy is then the
//! reserve. This follows `loadLight` in the portal's js/data.js, so the switch there
//! works here too. No keys: the portal keeps its own.

use crate::http::{self, Offline};
use crate::model::Region;
use crate::{poe, time};
use serde::Deserialize;

const HOST: &str = "ritm-poltava.pages.dev";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Offline,
    /// The chosen queue is not in the answer.
    QueueGone,
    /// There is no schedule for today.
    NotPublished,
    RateLimit,
    Server,
}

impl From<Offline> for Error {
    fn from(_: Offline) -> Self {
        Self::Offline
    }
}

enum Portal {
    Schedule(String),
    Off,
}

fn portal(path: &str, today: i64) -> Result<Portal, Error> {
    #[derive(Deserialize)]
    struct Switch {
        #[serde(default)]
        off: bool,
    }
    let body = match http::get(HOST, path)? {
        (200, body) => String::from_utf8(body).map_err(|_| Error::Server)?,
        (429, _) => return Err(Error::RateLimit),
        _ => return Err(Error::Server),
    };
    if serde_json::from_str::<Switch>(&body).is_ok_and(|s| s.off) {
        return Ok(Portal::Off);
    }
    match Region::parse(&body) {
        Ok(r) if r.is_for(today) => Ok(Portal::Schedule(body)),
        _ => Err(Error::Server),
    }
}

/// Every queue of the region in one answer, as `Region` reads it.
pub fn region() -> Result<String, Error> {
    let now = time::to_local(time::utc_now());
    let today = now.div_euclid(time::DAY);
    let first = portal("/api/light", today);
    if let Ok(Portal::Schedule(body)) = first {
        return Ok(body);
    }
    let table = poe::day(today);
    if !matches!(table, Ok(Some(_)))
        && matches!(first, Ok(Portal::Off))
        && let Ok(Portal::Schedule(body)) = portal("/api/light?backup=1", today)
    {
        return Ok(body);
    }
    let table = table?.ok_or(Error::NotPublished)?;
    let tomorrow = poe::day(today + 1).ok().flatten();
    Ok(poe::to_json(today, &time::hhmm(now, false), &table, tomorrow.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Target;

    /// Asks the real sites: run it after a change on either side.
    #[test]
    #[ignore]
    fn both_sources_are_usable_and_agree() {
        let today = time::to_local(time::utc_now()).div_euclid(time::DAY);
        let shown = Region::parse(&region().unwrap()).unwrap();
        assert!(shown.schedule(&Target::default()).is_some());
        let table = poe::day(today).ok().flatten().expect("operator's table");
        let table = Region::parse(&poe::to_json(today, "", &table, None)).unwrap();
        let Ok(Portal::Schedule(copy)) = portal("/api/light?backup=1", today) else { panic!("no copy") };
        let copy = Region::parse(&copy).unwrap();
        for q in ["1.1", "1.2", "2.1", "2.2", "3.1", "3.2", "4.1", "4.2", "5.1", "5.2", "6.1", "6.2"] {
            let t = Target { queue: q.into(), ..Default::default() };
            let day = |r: &Region| r.schedule(&t).unwrap().day_outages(today);
            assert_eq!(day(&table), day(&copy), "queue {q}");
        }
    }
}
