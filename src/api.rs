//! Client for the schedule API.

use crate::http;

const HOST: &str = "api.lapka.help";
const REGION: &str = "poltava";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Offline,
    BadKey,
    /// The chosen queue is not in the answer.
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
        Ok((429, _)) => Err(Error::RateLimit),
        Ok(_) => Err(Error::Server),
        Err(http::Offline) => Err(Error::Offline),
    }
}

/// Every queue of the region in one answer.
pub fn region(key: &str) -> Result<String, Error> {
    get(&format!("/v1/regions/{REGION}"), key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_never_reaches_the_network() {
        assert_eq!(get("/", ""), Err(Error::BadKey));
        assert_eq!(get("/", "a\r\nX: y"), Err(Error::BadKey));
    }
}
