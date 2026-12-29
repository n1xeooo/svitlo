//! HTTPS requests over WinHTTP, with the system's TLS and proxy settings.

use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

/// No answer: no network, or the connection broke.
#[derive(Debug)]
pub struct Offline;

impl From<windows::core::Error> for Offline {
    fn from(_: windows::core::Error) -> Self {
        Self
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Self, Offline> {
        if h.is_null() { Err(Offline) } else { Ok(Self(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// The status code and the body.
type Answer = Result<(u32, Vec<u8>), Offline>;

pub fn get(host: &str, path: &str) -> Answer {
    request(host, path, None)
}

/// Sends an already encoded form.
pub fn post(host: &str, path: &str, form: &str) -> Answer {
    request(host, path, Some(form))
}

fn request(host: &str, path: &str, form: Option<&str>) -> Answer {
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Svitlo"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 20_000)?;
        let unpack = (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_ne_bytes();
        let _ = WinHttpSetOption(Some(session.0), WINHTTP_OPTION_DECOMPRESSION, Some(&unpack));
        let conn = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            if form.is_some() { w!("POST") } else { w!("GET") },
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let kind = if form.is_some() { "\r\nContent-Type: application/x-www-form-urlencoded" } else { "" };
        let headers: Vec<u16> = format!("Accept: */*{kind}").encode_utf16().collect();
        let form = form.unwrap_or("");
        let (data, len) = ((!form.is_empty()).then_some(form.as_ptr().cast()), form.len() as u32);
        WinHttpSendRequest(req.0, Some(&headers), data, len, len, 0)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())?;

        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut _ as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )?;

        let mut body = Vec::new();
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            let mut n = 0u32;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)?;
            if n == 0 {
                return Ok((status, body));
            }
            body.extend_from_slice(&buf[..n as usize]);
            if body.len() > 32 << 20 {
                return Err(Offline);
            }
        }
    }
}
