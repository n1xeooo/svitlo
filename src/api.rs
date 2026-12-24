//! Client for the schedule API.

use crate::config::Target;
use crate::http;
use serde::Deserialize;

const HOST: &str = "api.lapka.help";
const REGION: &str = "poltava";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Offline,
    BadKey,
    QueueGone,
    RateLimit,
    Server,
}

fn get(path: &str, key: &str) -> Result<String, Error> {
    // Also keeps line breaks from a mangled config out of the request headers.
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::BadKey);
    }
    match http::get(HOST, path, Some(key)) {
        Ok((200, body)) => String::from_utf8(body).map_err(|_| Error::Server),
        Ok((401 | 403, _)) => Err(Error::BadKey),
        Ok((404, _)) => Err(Error::QueueGone),
        Ok((429, _)) => Err(Error::RateLimit),
        Ok(_) => Err(Error::Server),
        Err(http::Offline) => Err(Error::Offline),
    }
}

/// Ids come from the config file, so only plain ones may go into the URL.
fn plain(s: &str) -> bool {
    !s.is_empty() && s != ".." && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub fn queue(t: &Target, key: &str) -> Result<String, Error> {
    if !(plain(&t.operator) && plain(&t.queue)) {
        return Err(Error::QueueGone);
    }
    get(&format!("/v1/regions/{REGION}/queues/{}?operator={}", t.queue, t.operator), key)
}

#[derive(Clone, Deserialize)]
pub struct Operator {
    pub key: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub queues: Vec<Queue>,
}

#[derive(Clone, Deserialize)]
pub struct Queue {
    pub id: String,
}

/// Every operator and queue of the region, for the list in the settings.
pub fn catalog(key: &str) -> Result<Vec<Operator>, Error> {
    #[derive(Deserialize)]
    struct Region {
        operators: Vec<Operator>,
    }
    let body = get(&format!("/v1/regions/{REGION}"), key)?;
    serde_json::from_str::<Region>(&body).map(|r| r.operators).map_err(|_| Error::Server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_never_reaches_the_network() {
        assert_eq!(get("/", ""), Err(Error::BadKey));
        assert_eq!(get("/", "a\r\nX: y"), Err(Error::BadKey));
        let t = Target { queue: "../x".into(), ..Default::default() };
        assert_eq!(queue(&t, "k"), Err(Error::QueueGone));
    }
}
