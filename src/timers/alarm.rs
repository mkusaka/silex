//! Watch running items across panel transitions without creating a profile.
use super::{State, Store};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};

#[derive(Default)]
pub struct Alarm {
    revision: Option<(SystemTime, u64)>,
    pending: HashMap<u32, (i64, i64)>,
    next: Option<i64>,
}
#[derive(Default)]
pub struct Tick {
    pub after: Option<Duration>,
    pub deadline: Option<i64>,
    pub notice: Option<String>,
}
impl Alarm {
    /// Only call from a live window update. No background listener is installed.
    pub fn poll(&mut self, root: &Path) -> Tick {
        let now = crate::now();
        let labels = self.inspect(root, now);
        let notice = match labels.as_slice() {
            [] => None,
            [one] => Some(format!("{one} finished")),
            many => Some(format!("{} timers finished", many.len())),
        };
        if !labels.is_empty() {
            let _ = std::thread::Builder::new()
                .name("timer-notify".into())
                .spawn(move || {
                    for text in labels {
                        if let Some(cmd) = notification(std::env::consts::OS, &text) {
                            let _ = crate::native::execute_bounded::<1024>(cmd, None, false, 4);
                        }
                    }
                });
        }
        Tick {
            deadline: self.next,
            // Recheck metadata for changes made by another frontend, even if idle.
            after: Some(Duration::from_secs(1)),
            notice,
        }
    }

    fn inspect(&mut self, root: &Path, now: i64) -> Vec<String> {
        let path = root.join("timers.tsv");
        let Some(meta) = path
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.len() <= 1 << 20)
        else {
            *self = Self::default();
            return vec![];
        };
        let revision = meta.modified().ok().map(|ts| (ts, meta.len()));
        if revision.is_some() && self.revision == revision && self.next.is_none_or(|end| now < end)
        {
            return vec![];
        }
        let Some(store) = fs::read_to_string(path)
            .ok()
            .and_then(|raw| Store::decode(&raw, now))
        else {
            *self = Self::default();
            return vec![];
        };
        self.revision = revision;
        self.advance(store, now)
    }
    fn advance(&mut self, store: Store, now: i64) -> Vec<String> {
        let mut previous = std::mem::take(&mut self.pending);
        let mut fired = vec![];
        self.next = None;
        for item in store.items {
            let token = (item.started, item.ends);
            if item.state == State::Running && item.ends > now {
                self.pending.insert(item.id, token);
                self.next = Some(self.next.map_or(item.ends, |n| n.min(item.ends)));
            } else if item.state == State::Done
                && item.ends <= now
                && previous.remove(&item.id) == Some(token)
            {
                fired.push(clean_label(&item.label));
            }
        }
        fired
    }
}

// Reserve space for the suffix within the host's 512-byte UTF-8 budget.
fn clean_label(label: &str) -> String {
    let mut clean = String::new();
    for c in label.chars().filter(|c| !c.is_control()) {
        if clean.len() + c.len_utf8() + " finished".len() > 512 {
            break;
        }
        clean.push(c);
    }
    if clean.trim().is_empty() {
        "Timer".into()
    } else {
        clean
    }
}

// Never interpolate user labels into scripts or let them select a command.
fn notification(os: &str, label: &str) -> Option<Command> {
    let message = format!("{label} finished");
    let mut cmd = match os {
        "linux" => Command::new("notify-send"),
        "macos" => Command::new("/usr/bin/osascript"),
        "windows" => Command::new("powershell.exe"),
        _ => return None,
    };
    match os {
        "linux" => {
            let plain = message
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            cmd.args(["-h", "boolean:suppress-sound:true", "--", "Timer", &plain]);
        }
        "macos" => {
            cmd.args([
                "-e",
                "on run argv\n display notification (item 1 of argv) with title \"Timer\"\nend run",
                "--",
                &message,
            ]);
        }
        _ => {
            cmd.env("SILEX_TIMER_NOTICE",message).args(["-NoProfile","-NonInteractive","-Command",r#"
$ErrorActionPreference='Stop'
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType=WindowsRuntime] | Out-Null
$xml=New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml('<toast><visual><binding template="ToastGeneric"><text>Timer</text><text/></binding></visual><audio silent="true"/></toast>')
$xml.GetElementsByTagName('text').Item(1).AppendChild($xml.CreateTextNode($env:SILEX_TIMER_NOTICE)) | Out-Null
$toast=[Windows.UI.Notifications.ToastNotification]::new($xml)
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Silex').Show($toast)
"#]);
        }
    }
    Some(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timers::Timer;
    fn sample(alarms: &mut Alarm, raw: &str, now: i64) -> Vec<String> {
        alarms.advance(Store::decode(raw, now).unwrap(), now)
    }
    #[test]
    fn one_shot_only_for_observed_running_items() {
        let mut alarms = Alarm::default();
        let mut store = Store::default();
        store.items.push(Timer::new(1, 30, "Tea", 10));
        store.items.push(Timer::new(2, 10, "Stale", 10));
        let raw = store.encode();
        assert!(sample(&mut alarms, &raw, 25).is_empty());
        assert_eq!(alarms.next, Some(40));
        assert_eq!(sample(&mut alarms, &raw, 40), ["Tea"]);
        assert!(sample(&mut alarms, &raw, 41).is_empty());
        assert!(alarms.next.is_none());
        store.items[0].apply("reset", 0, 42).unwrap();
        let reset = store.encode();
        assert!(sample(&mut alarms, &reset, 45).is_empty());
        assert_eq!(sample(&mut alarms, &reset, 72), ["Tea"]);
    }
    #[test]
    fn cancellation_and_adjustment_replace_pending_deadlines() {
        let mut alarms = Alarm::default();
        let mut store = Store::default();
        for id in 1..=3 {
            store.items.push(Timer::new(id, 30, "Coffee", 10));
        }
        assert!(sample(&mut alarms, &store.encode(), 12).is_empty());
        store.items[0].apply("pause", 0, 13).unwrap();
        store.items[1].apply("add", 60, 14).unwrap();
        store.items.pop();
        let raw = store.encode();
        assert!(sample(&mut alarms, &raw, 40).is_empty());
        assert_eq!(alarms.next, Some(100));
        assert_eq!(sample(&mut alarms, &raw, 102), ["Coffee"]);
    }
    #[test]
    fn platform_commands_use_literal_notification_text() {
        let marker = "Tea '&<hello>";
        for os in ["linux", "macos", "windows"] {
            let cmd = notification(os, marker).unwrap();
            if os == "windows" {
                assert!(
                    cmd.get_args()
                        .all(|arg| !arg.to_string_lossy().contains(marker))
                );
                assert!(
                    cmd.get_envs()
                        .any(|(_, v)| v.is_some_and(|m| m == "Tea '&<hello> finished"))
                );
            } else {
                let value = cmd.get_args().last().unwrap().to_string_lossy();
                assert_eq!(
                    value,
                    if os == "linux" {
                        "Tea '&amp;&lt;hello&gt; finished"
                    } else {
                        "Tea '&<hello> finished"
                    }
                );
            }
        }
    }
}

#[test]
fn labels_fit_utf8_notification_limits_and_deadlines_reschedule() {
    use crate::timers::Timer;
    assert_eq!(clean_label("\r\t\u{0}"), "Timer");
    let text = clean_label(&"🫖".repeat(200));
    assert!(text.len() + " finished".len() <= 512);
    assert!(text.ends_with("🫖"));
    let mut alarm = Alarm::default();
    let mut store = Store::default();
    for (i, label) in ["Tea", "Coffee", "Biscuits"].iter().enumerate() {
        store.items.push(Timer::new(
            (i + 1) as u32,
            if i == 2 { 60 } else { 30 },
            label,
            0,
        ));
    }
    let sample = |now| Store::decode(&store.encode(), now).unwrap();
    assert!(alarm.advance(sample(0), 0).is_empty());
    assert_eq!(alarm.next, Some(30));
    assert_eq!(alarm.advance(sample(30), 30), ["Tea", "Coffee"]);
    assert_eq!(alarm.next, Some(60));
    assert_eq!(alarm.advance(sample(65), 65), ["Biscuits"]);
    assert_eq!(alarm.next, None);
}
