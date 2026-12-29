//! Automatic updates from GitHub Releases.
//!
//! Every release carries `Svitlo.exe` and `version.json` with its version and SHA-256.
//! A new version is downloaded, checked, started once in test mode and only then put
//! in place of the current file. The old file stays until the new one has started.

use crate::http;
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

/// Compared with the releases: numbers only.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Shown to people, such as "1.2.2a". See `name` in Cargo.toml.
pub const NAME: &str = env!("SVITLO_NAME");
/// Passed to the new version by the old one.
pub const AFTER_UPDATE: &str = "--updated";
/// Start, check that drawing works, exit.
pub const SELF_TEST: &str = "--self-test";

const HOST: &str = "github.com";
const RELEASES: &str = "/n1xeooo/svitlo/releases";
const EVERY: Duration = Duration::from_secs(2 * 60);

#[derive(Deserialize)]
struct Latest {
    version: String,
    sha256: String,
}

fn parse(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|x| x.parse().ok());
    let out = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(out)
}

fn newer(candidate: &str, current: &str) -> bool {
    matches!((parse(candidate), parse(current)), (Some(a), Some(b)) if a > b)
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_ok().then_some(())?;
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

fn beside(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    exe.with_file_name(name)
}

fn passes_self_test(exe: &Path) -> bool {
    let Ok(mut child) = Command::new(exe).arg(SELF_TEST).spawn() else { return false };
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    false
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// This is the newest version.
    Latest,
    /// Could not check, download or start the new version.
    Failed,
    /// The new version is in place; restart to use it.
    Ready,
}

/// `bad` remembers a release that failed, so it is not downloaded again and again.
fn try_update(exe: &Path, bad: &mut String) -> Option<Outcome> {
    let (200, body) = http::get(HOST, &format!("{RELEASES}/latest/download/version.json"), None).ok()? else {
        return None;
    };
    let latest: Latest = serde_json::from_slice(&body).ok()?;
    if !newer(&latest.version, VERSION) {
        return Some(Outcome::Latest);
    }
    if *bad == latest.sha256 {
        return None;
    }
    let (200, file) = http::get(HOST, &format!("{RELEASES}/download/v{}/Svitlo.exe", latest.version), None).ok()? else {
        return None;
    };
    if !sha256(&file)?.eq_ignore_ascii_case(&latest.sha256) {
        return None; // a broken download; next time it may arrive whole
    }
    let fresh = beside(exe, ".new.exe");
    std::fs::write(&fresh, file).ok()?;
    if !passes_self_test(&fresh) {
        *bad = latest.sha256;
        let _ = std::fs::remove_file(&fresh);
        return None;
    }
    // A running program cannot be overwritten, but it can be renamed.
    let old = beside(exe, ".old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).ok()?;
    if std::fs::rename(&fresh, exe).is_err() {
        let _ = std::fs::rename(&old, exe);
        return None;
    }
    Some(Outcome::Ready)
}

/// Checks in the background and whenever the returned sender is used.
/// `report` gets the outcome of every check; after `Ready` there are no more.
pub fn start(report: impl Fn(Outcome) + Send + 'static) -> Sender<()> {
    let (check, asked) = channel();
    std::thread::spawn(move || {
        let Ok(exe) = std::env::current_exe() else { return };
        // The previous version may still be closing.
        for _ in 0..20 {
            match std::fs::remove_file(beside(&exe, ".old")) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(500)),
                _ => break,
            }
        }
        let mut bad = String::new();
        loop {
            // Never replace a development build.
            let outcome = if cfg!(debug_assertions) { None } else { try_update(&exe, &mut bad) };
            let outcome = outcome.unwrap_or(Outcome::Failed);
            // Clicks made while this check was running are answered by it.
            while asked.try_recv().is_ok() {}
            report(outcome);
            if outcome == Outcome::Ready || asked.recv_timeout(EVERY) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    });
    check
}

/// Starts the new version; the caller then exits.
pub fn restart() -> bool {
    const DETACHED_PROCESS: u32 = 8;
    std::env::current_exe()
        .and_then(|exe| Command::new(exe).arg(AFTER_UPDATE).creation_flags(DETACHED_PROCESS).spawn())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("1.1.0", "1.0.9") && newer("1.10.0", "1.9.9") && newer("2.0.0", "1.99.99"));
        assert!(!newer("1.1.0", "1.1.0") && !newer("1.0.9", "1.1.0"));
        assert!(!newer("latest", "1.0.0") && !newer("1.2", "1.0.0") && !newer("9.0.0.1", "1.0.0"));
        assert!(parse(VERSION).is_some());
    }

    #[test]
    fn hash() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").as_deref(), Some(abc));
    }

    /// The published release can be downloaded, and its hash matches.
    #[test]
    #[ignore]
    fn latest_release_is_sound() {
        let (status, body) = http::get(HOST, &format!("{RELEASES}/latest/download/version.json"), None).unwrap();
        println!("version.json: {status}, {} bytes", body.len());
        let latest: Latest = serde_json::from_slice(&body).unwrap();
        let path = format!("{RELEASES}/download/v{}/Svitlo.exe", latest.version);
        let (status, file) = http::get(HOST, &path, None).unwrap();
        println!("Svitlo.exe {}: {status}, {} bytes", latest.version, file.len());
        assert_eq!(sha256(&file).unwrap(), latest.sha256);
        let exe = std::env::temp_dir().join("svitlo-release-check.exe");
        std::fs::write(&exe, file).unwrap();
        let ok = passes_self_test(&exe);
        let _ = std::fs::remove_file(&exe);
        assert!(ok, "self-test failed");
    }
}
