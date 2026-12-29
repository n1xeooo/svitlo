//! The schedule, the same as the Ritm portal shows: https://ritm-poltava.pages.dev/#/svitlo
//!
//! The portal has two sources, and its owner chooses which comes first. If it is the
//! portal's own copy, `/api/light` returns it. If it is the grid operator, `/api/light`
//! says `off`, and the page reads the operator's table by itself; the copy is then the
//! reserve. This follows `loadLight` in the portal's js/data.js, so the switch there
//! works here too.
//!
//! Only when the portal does not answer is the original service asked directly.

use crate::http::{self, Offline};
use crate::model::Region;
use crate::{poe, time};
use serde::Deserialize;

const PORTAL: &str = "ritm-poltava.pages.dev";
const SERVICE: &str = "api.lapka.help";
/// Release builds get it from the build environment; it is never in the source.
const KEY: Option<&str> = option_env!("SVITLO_API_KEY");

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

/// Accepts only a whole schedule for today.
fn check(status: u32, body: Vec<u8>, today: i64) -> Result<String, Error> {
    match status {
        200 => {}
        429 => return Err(Error::RateLimit),
        _ => return Err(Error::Server),
    }
    let body = String::from_utf8(body).map_err(|_| Error::Server)?;
    match Region::parse(&body) {
        Ok(r) if r.is_for(today) => Ok(body),
        _ => Err(Error::Server),
    }
}

fn portal(path: &str, today: i64) -> Result<Portal, Error> {
    #[derive(Deserialize)]
    struct Switch {
        #[serde(default)]
        off: bool,
    }
    let (status, body) = http::get(PORTAL, path)?;
    if status == 200 && serde_json::from_slice::<Switch>(&body).is_ok_and(|s| s.off) {
        return Ok(Portal::Off);
    }
    check(status, body, today).map(Portal::Schedule)
}

fn service(today: i64) -> Result<String, Error> {
    let key = KEY.map(str::trim).filter(|k| !k.is_empty()).ok_or(Error::Server)?;
    let (status, body) = http::get_with_key(SERVICE, "/v1/regions/poltava?operator=oblenergo", key)?;
    check(status, body, today)
}

fn table(now: i64) -> Result<String, Error> {
    let today = now.div_euclid(time::DAY);
    let day = poe::day(today)?.ok_or(Error::NotPublished)?;
    let tomorrow = poe::day(today + 1).ok().flatten();
    Ok(poe::to_json(today, &time::hhmm(now, false), &day, tomorrow.as_ref()))
}

/// The order of the sources. Each is asked only when its turn comes.
fn choose(
    portal: impl Fn(&str) -> Result<Portal, Error>,
    service: impl Fn() -> Result<String, Error>,
    table: impl Fn() -> Result<String, Error>,
) -> Result<String, Error> {
    match portal("/api/light") {
        Ok(Portal::Schedule(body)) => Ok(body),
        Ok(Portal::Off) => table().or_else(|e| match portal("/api/light?backup=1") {
            Ok(Portal::Schedule(body)) => Ok(body),
            _ => service().map_err(|_| e),
        }),
        // The portal does not answer.
        Err(_) => service().or_else(|_| table()),
    }
}

/// Every queue of the region in one answer, as `Region` reads it.
pub fn region() -> Result<String, Error> {
    let now = time::to_local(time::utc_now());
    let today = now.div_euclid(time::DAY);
    choose(|path| portal(path, today), || service(today), || table(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Target;
    use std::cell::RefCell;

    /// Runs `choose` with made-up sources; returns the answer and who was asked.
    fn run(light: &str, backup: bool, service: bool, table: bool) -> (Result<String, Error>, String) {
        let asked = RefCell::new(String::new());
        let ask = |name: &str, ok: bool| {
            *asked.borrow_mut() += &format!("{name} ");
            if ok { Ok(name.to_string()) } else { Err(Error::NotPublished) }
        };
        let answer = choose(
            |path| match (path, light) {
                ("/api/light?backup=1", _) => ask("backup", backup).map(Portal::Schedule),
                (_, "on") => ask("portal", true).map(Portal::Schedule),
                (_, "off") => ask("portal", true).map(|_| Portal::Off),
                _ => ask("portal", false).map(Portal::Schedule).map_err(|_| Error::Offline),
            },
            || ask("service", service),
            || ask("table", table),
        );
        (answer, asked.into_inner().trim_end().to_string())
    }

    #[test]
    fn the_portal_comes_first_and_the_service_only_helps_out() {
        let ok = |s: &str| Ok(s.to_string());
        assert_eq!(run("on", true, true, true), (ok("portal"), "portal".into()));
        assert_eq!(run("off", true, true, true), (ok("table"), "portal table".into()));
        assert_eq!(run("off", true, true, false), (ok("backup"), "portal table backup".into()));
        assert_eq!(run("off", false, true, false), (ok("service"), "portal table backup service".into()));
        assert_eq!(run("down", true, true, true), (ok("service"), "portal service".into()));
        assert_eq!(run("down", true, false, true), (ok("table"), "portal service table".into()));
        assert_eq!(run("down", false, false, false).0, Err(Error::NotPublished));
    }

    /// Asks the real sites: run it after a change on either side.
    #[test]
    #[ignore]
    fn both_sources_are_usable_and_agree() {
        let today = time::to_local(time::utc_now()).div_euclid(time::DAY);
        match portal("/api/light", today) {
            Ok(Portal::Schedule(_)) => println!("the portal gives its own copy"),
            Ok(Portal::Off) => println!("the portal sends to the operator's table"),
            Err(e) => panic!("the portal does not answer: {e:?}"),
        }
        let shown = Region::parse(&region().unwrap()).unwrap();
        assert!(shown.schedule(&Target::default()).is_some());
        if KEY.is_some() {
            assert!(service(today).is_ok(), "the service with the built-in key");
        }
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
