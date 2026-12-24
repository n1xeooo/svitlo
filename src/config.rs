//! `svitlo.json` next to the program: API key, chosen queue, language.

use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub operator: String,
    pub queue: String,
}

/// Colours of the popup, the menu and the settings. The widget itself always follows
/// the taskbar, or it would be unreadable on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub enabled: bool,
    pub minutes: u32,
}

impl Default for Rule {
    fn default() -> Self {
        Self { enabled: true, minutes: 15 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub enabled: bool,
    pub before_off: Rule,
    pub before_on: Rule,
    pub emergency: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Self { enabled: true, before_off: Rule::default(), before_on: Rule::default(), emergency: true }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Only for using a key other than the built-in one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    pub language: Lang,
    pub theme: Theme,
    /// How often the schedule is checked, in minutes.
    pub refresh_minutes: u32,
    pub notifications: Notifications,
    #[serde(flatten)]
    pub target: Target,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            operator: "poltavska_oblast_oblenergo".into(),
            queue: "3.1".into(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            language: Lang::Uk,
            theme: Theme::Auto,
            refresh_minutes: 3,
            notifications: Notifications::default(),
            target: Target::default(),
        }
    }
}

/// The last good answer, so that a restart without internet still shows the schedule.
#[derive(Serialize, Deserialize)]
struct Cache {
    target: Target,
    body: String,
}

fn path(name: &str) -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(name)
}

pub fn file() -> PathBuf {
    path("svitlo.json")
}

impl Config {
    /// A missing file gives defaults; a damaged one is an error, never overwritten silently.
    pub fn load() -> Result<Self, String> {
        match std::fs::read_to_string(file()) {
            Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}'))
                .map(|mut c: Self| {
                    // Earlier versions offered other regions.
                    if !c.target.operator.starts_with("poltavska_oblast_") {
                        c.target = Target::default();
                    }
                    c
                })
                .map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let c = Self::default();
                c.save();
                Ok(c)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Release builds carry the shared key; it comes from the build environment, not the source.
    pub fn key(&self) -> &str {
        match self.api_key.trim() {
            "" => option_env!("SVITLO_API_KEY").unwrap_or("").trim(),
            own => own,
        }
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.refresh_minutes.clamp(1, 1440) as u64 * 60)
    }

    pub fn save(&self) {
        write("svitlo.json", &serde_json::to_string_pretty(self).unwrap_or_default());
    }
}

/// Write-then-rename, so a power cut cannot leave half a file.
fn write(name: &str, text: &str) {
    let tmp = path(&format!("{name}.tmp"));
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path(name));
    }
}

pub fn save_cache(target: &Target, body: &str) {
    let c = Cache { target: target.clone(), body: body.into() };
    write("svitlo-cache.json", &serde_json::to_string(&c).unwrap_or_default());
}

pub fn load_cache(target: &Target) -> Option<String> {
    let c: Cache = serde_json::from_str(&std::fs::read_to_string(path("svitlo-cache.json")).ok()?).ok()?;
    (c.target == *target).then_some(c.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_the_first_version_still_load() {
        let old = r#"{"api_key":"k","language":"ru","region":"lviv","operator":"o","queue":"1.2"}"#;
        let c: Config = serde_json::from_str(old).unwrap();
        assert_eq!((c.api_key.as_str(), c.language, c.target.queue.as_str()), ("k", Lang::Ru, "1.2"));
        assert_eq!((c.theme, c.refresh_minutes, c.notifications.clone()), (Theme::Auto, 3, Notifications::default()));
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!((again.target, again.notifications), (c.target, c.notifications));
    }
}
