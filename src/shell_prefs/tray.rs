//! Commands carry no executable text or meeting targets. Only the current
//! icon owns the receiver. Queued events cannot outlive a replacement icon.
use chrono::NaiveDateTime;
use serde_json::Value;
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Settings,
    #[cfg(any(target_os = "macos", test))]
    Join,
    Hide,
    Quit,
}

#[cfg(any(windows, test))]
pub(super) fn parse(command: &str) -> Option<Action> {
    match command {
        "show" => Some(Action::Open),
        "settings" => Some(Action::Settings),
        "hide" => Some(Action::Hide),
        "quit" => Some(Action::Quit),
        _ => None,
    }
}

/// A busy helper must not block a repaint or suppress a pending retry.
#[cfg(any(windows, test))]
pub(super) fn update(
    tx: &mpsc::SyncSender<String>,
    last: &mut String,
    deadline: Option<i64>,
    meeting: &str,
) {
    let mut next = format!("{}\t", deadline.unwrap_or_default().max(0));
    next.extend(meeting.chars().filter(|c| !c.is_control()));
    next.push('\n');
    if *last != next && tx.try_send(next.clone()).is_ok() {
        *last = next;
    }
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn mac_choices(meeting: &str) -> Vec<(String, Action)> {
    let mut choices = vec![];
    if !meeting.is_empty() {
        choices.push((meeting.into(), Action::Join));
    }
    choices.extend([
        ("Open Silex".into(), Action::Open),
        ("Settings".into(), Action::Settings),
        ("Hide Menu Bar Icon".into(), Action::Hide),
        ("Quit Silex".into(), Action::Quit),
    ]);
    choices
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn selection(choices: &[(String, Action)], index: isize) -> Option<Action> {
    // The first cell is an inert title, including on cancellation.
    let selected = usize::try_from(index).ok()?.checked_sub(1)?;
    choices.get(selected).map(|item| item.1)
}

fn line(data: &Value) -> Option<String> {
    let rows = data["events"].as_array()?;
    let selected = silex::agenda::join_choices(rows.clone());
    let next = selected.first()?;
    let start = NaiveDateTime::parse_from_str(next["start"].as_str()?, "%Y-%m-%d %H:%M:%S").ok()?;
    let mut title = next["title"]
        .as_str()?
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .collect::<String>();
    if title.trim().is_empty() {
        title = "Meeting".into();
    }
    if title.len() > 44 {
        title.truncate(title.floor_char_boundary(44));
        title.push('…');
    }
    Some(format!("{title} · {}", start.format("%-I:%M %p")))
}

#[derive(Default)]
pub(super) struct Meetings {
    read: Option<mpsc::Receiver<String>>,
    at: Option<Instant>,
    pub(super) title: String,
}
impl Meetings {
    pub(super) fn poll(&mut self, home: &Path, enabled: bool) -> &str {
        if !enabled {
            *self = Self::default();
            return "";
        }
        if let Some(rx) = &self.read {
            match rx.try_recv() {
                Ok(t) => {
                    self.title = t;
                    self.read = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.title.clear();
                    self.read = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.read.is_none()
            && self
                .at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
        {
            self.at = Some(Instant::now());
            let config = home.join("config");
            let (tx, rx) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .name("silex-tray-calendar".into())
                .spawn(move || {
                    let title =
                        silex::agenda::cli(&["schedule".into(), "meetings".into()], &config)
                            .ok()
                            .and_then(|raw| serde_json::from_str(&raw).ok())
                            .as_ref()
                            .and_then(line)
                            .unwrap_or_default();
                    let _ = tx.send(title);
                })
                .is_ok()
            {
                self.read = Some(rx);
            } else {
                self.title.clear();
            }
        }
        &self.title
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn status_pipe_retries_backpressure_and_disposes_on_eof() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut last = String::new();
        update(&tx, &mut last, Some(120), "Demo\nquit\t");
        update(&tx, &mut last, None, "");
        assert_eq!(rx.try_recv().unwrap(), "120\tDemoquit\n");
        update(&tx, &mut last, None, "");
        assert_eq!(rx.try_recv().unwrap(), "0\t\n");
        update(&tx, &mut last, None, "");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        drop(tx);
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        let script = include_str!("tray.ps1");
        for command in ["show", "settings", "hide", "quit"] {
            assert!(script.contains(&format!("Send-SilexTrayCommand '{command}'")));
        }
        assert!(script.contains("$icon.Dispose()") && script.contains("$menu.Dispose()"));
    }

    #[test]
    fn fixed_actions_and_menu_cancellation() {
        for name in ["quit\n", "show settings", "hide ", "ready", "open", ""] {
            assert_eq!(parse(name), None);
        }
        for (name, action) in [
            ("show", Action::Open),
            ("settings", Action::Settings),
            ("quit", Action::Quit),
            ("hide", Action::Hide),
        ] {
            assert_eq!(parse(name), Some(action));
        }
        let ordinary = mac_choices("");
        assert_eq!(selection(&ordinary, 1), Some(Action::Open));
        let meeting = mac_choices("Review · 2:00 PM");
        assert_eq!(selection(&meeting, 1), Some(Action::Join));
        assert_eq!(selection(&meeting, 4), Some(Action::Hide));
        for i in [-1, 0, 6] {
            assert_eq!(selection(&meeting, i), None);
        }
    }
    #[test]
    fn only_linked_titles_reach_status_and_revocation_drops_pending_result() {
        let mut data = json!({"events":[{"title":"Meeting","all_day":false,"start":"2032-06-01 13:00:00","end":"2032-06-01 14:00:00"}]});
        assert_eq!(line(&data), None);
        data["events"][0]["meeting"] = json!({"url":"https://example.invalid/private"});
        data["events"][0]["title"] = format!("\t\r\n{}", "🍏".repeat(15)).into();
        assert_eq!(line(&data), Some(format!("{}… · 1:00 PM", "🍏".repeat(11))));
        let (tx, rx) = mpsc::sync_channel(1);
        let mut state = Meetings {
            read: Some(rx),
            at: Some(Instant::now()),
            title: "Title".into(),
        };
        let unused = Path::new("");
        assert_eq!(state.poll(unused, true), "Title");
        assert_eq!(state.poll(unused, false), "");
        assert!(tx.send("Old".into()).is_err());
        assert!(state.read.is_none());
    }
}
