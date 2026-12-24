//! Windows notifications marked "urgent": they stay longer and, where the user
//! allows it, are shown even in Do Not Disturb mode.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::{HSTRING, PCWSTR, Result, w};

const APP_ID: &str = "Svitlo.Taskbar";
static ICON: &[u8] = include_bytes!("../assets/svitlo.png");

pub enum Job {
    Show { tag: &'static str, title: String, body: String },
    /// Just report whether notifications are blocked.
    Check,
}

/// Calls into Windows notifications can take a while and let other messages in, so
/// they never run on the window thread. After each job `report` gets `true` if
/// this program's notifications are switched off in Windows.
pub fn start(report: impl Fn(bool) + Send + 'static) -> Sender<Job> {
    let (jobs, inbox) = channel();
    std::thread::spawn(move || {
        register();
        for job in inbox {
            if let Job::Show { tag, title, body } = job {
                for pause in [1, 3, 0] {
                    if show(tag, &title, &body).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(pause));
                }
            }
            report(blocked());
        }
    });
    jobs
}

/// Gives the notifications a name and an icon; Windows drops them without this.
fn register() {
    register_as(APP_ID);
}

fn register_as(id: &str) {
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{id}"));
    let set = |name: PCWSTR, value: &str| {
        let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2);
        }
    };
    set(w!("DisplayName"), "Svitlo");
    if let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Svitlo")) {
        let icon = dir.join("icon.png");
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&icon, ICON)).is_ok() {
            set(w!("IconUri"), &icon.display().to_string());
        }
    }
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id));
    }
}

fn notifier(id: &str) -> Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))
}

/// True if the user has switched this program's notifications off in Windows.
fn blocked() -> bool {
    notifier(APP_ID).and_then(|n| n.Setting()).is_ok_and(|s| s != NotificationSetting::Enabled)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn xml(title: &str, body: &str) -> String {
    format!(
        r#"<toast scenario="urgent" duration="long"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><audio src="ms-winsoundevent:Notification.Reminder"/></toast>"#,
        escape(title),
        escape(body)
    )
}

/// `tag` names the kind of notification: a newer one replaces the older.
fn show(tag: &str, title: &str, body: &str) -> Result<()> {
    show_as(APP_ID, tag, title, body)
}

fn show_as(id: &str, tag: &str, title: &str, body: &str) -> Result<()> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml(title, body)))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetPriority(ToastNotificationPriority::High)?;
    notifier(id)?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_accepts_the_xml() {
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(xml("Світло & <вода>", "через 15 хв"))).unwrap();
    }

    /// Must be started from Explorer: inside a packaged app Windows ties
    /// notifications to that app instead. Writes what happened to %SVITLO_PROBE%.
    #[test]
    #[ignore]
    fn first_notification_of_a_new_app() {
        use std::{fmt::Write, thread::sleep, time::Duration};
        let Ok(path) = std::env::var("SVITLO_PROBE") else { return };
        let id = format!("Svitlo.Probe.{}", std::process::id());
        let mut log = String::new();
        register_as(&id);
        for i in 0..4 {
            let setting = notifier(&id).and_then(|n| n.Setting());
            let shown = show_as(&id, &format!("t{i}"), "Svitlo probe", "test");
            sleep(Duration::from_millis(900));
            let count = ToastNotificationManager::History()
                .and_then(|h| h.GetHistoryWithId(&HSTRING::from(&id)))
                .and_then(|h| h.Size());
            writeln!(log, "{i}: setting={setting:?} show={shown:?} in history={count:?}").unwrap();
        }
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(&id)));
        let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{id}"));
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &key);
        }
        std::fs::write(path, log + "done\n").unwrap();
    }
}
