//! Only a reviewed, single-use desktop appointment may be committed.
use super::{Draft, Local, TimeZone, ical, json};
use std::process::Command;

pub fn destination() -> Option<&'static str> {
    match std::env::consts::OS {
        "macos" => Some("Calendar"),
        "windows" => Some("Default calendar in open classic Outlook"),
        _ => None,
    }
}

pub struct Review {
    data: Vec<u8>,
}

impl Review {
    pub fn prepare(
        app: &crate::Launcher,
        event: &Draft,
        location: &str,
        calendar: &str,
    ) -> Result<Self, String> {
        if app.demo || app.mode != "create-event" {
            return Err("Calendar changes unavailable in this view".into());
        }
        Self::for_os(std::env::consts::OS, event, location, calendar)
    }

    fn for_os(os: &str, event: &Draft, location: &str, calendar: &str) -> Result<Self, String> {
        let calendar = match os {
            "macos"
                if !calendar.trim().is_empty()
                    && !calendar.contains(char::is_control)
                    && calendar.len() <= 256 =>
            {
                calendar.trim()
            }
            "macos" => return Err("Enter one writable Calendar name".into()),
            "windows" => "",
            _ => return Err("Use an iCalendar file on this platform".into()),
        };
        // Share title, location, duration and date checks with local .ics files.
        ical(event, location, "review")?;
        let instant = |dt: &chrono::NaiveDateTime| {
            Local
                .from_local_datetime(dt)
                .single()
                .map(|time| time.timestamp_millis())
                .ok_or("The local clock time is ambiguous or does not exist")
        };
        let data = json!({
            "calendar": calendar,
            "title": event.title,
            "location": location.trim(),
            "all_day": event.all_day,
            "start_ms": instant(&event.start)?,
            "end_ms": instant(&event.end)?,
        });
        Ok(Self {
            data: data.to_string().into_bytes(),
        })
    }

    /// Refuse a stale review, including a changed resolution of a relative time.
    pub fn matches(&self, candidate: &Self) -> bool {
        self.data == candidate.data
    }

    fn command(os: &str) -> Result<Command, String> {
        match os {
            "macos" => {
                let mut cmd = Command::new("/usr/bin/osascript");
                cmd.args(["-l", "JavaScript", "-e", include_str!("create.js")]);
                Ok(cmd)
            }
            "windows" => {
                let mut cmd = Command::new("powershell.exe");
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-Command",
                    include_str!("create.ps1"),
                ]);
                Ok(cmd)
            }
            _ => Err("Calendar destination unavailable".into()),
        }
    }

    /// Consume the review on the worker. Never retry after an uncertain write.
    pub fn confirm(self) -> Result<(), String> {
        let cmd = Self::command(std::env::consts::OS)?;
        let reply = crate::native::execute_bounded::<64>(cmd, Some(&self.data), true, 30);
        if reply.is_ok_and(|s| s.trim() == "saved") {
            Ok(())
        } else {
            Err("Could not verify the save. Check your calendar before trying again.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::{demo_time, draft_at};

    #[test]
    fn native_writes_use_data_only_and_no_invitation_fields() {
        let mut event = draft_at("Lunch tomorrow 1pm", demo_time()).unwrap();
        event.title = "Synthetic Japanese 日本語 $() ' \"".into();
        for os in ["macos", "windows"] {
            let plan = Review::for_os(os, &event, "Room 3", "Synthetic calendar").unwrap();
            let body: serde_json::Value = serde_json::from_slice(&plan.data).unwrap();
            assert_eq!(body["title"], event.title);
            assert_eq!(body.as_object().unwrap().len(), 6);
            assert_eq!(body["location"], "Room 3");
            assert!(body["end_ms"].as_i64().unwrap() > body["start_ms"].as_i64().unwrap());
            assert_eq!(
                body["calendar"],
                if os == "macos" {
                    "Synthetic calendar"
                } else {
                    ""
                }
            );
            let cmd = Review::command(os).unwrap();
            let script = cmd
                .get_args()
                .filter_map(|s| s.to_str())
                .find(|s| s.contains("saved"))
                .unwrap();
            assert!(!script.contains(".Send("));
            assert!(!script.contains("Room 3"));
            assert!(!script.contains(&event.title));
            assert!(
                plan.matches(&Review::for_os(os, &event, "Room 3", "Synthetic calendar").unwrap())
            );
            assert!(
                !plan.matches(&Review::for_os(os, &event, "Room 4", "Synthetic calendar").unwrap())
            );
        }
        assert!(Review::for_os("macos", &event, "", "").is_err());
        assert!(Review::for_os("linux", &event, "", "Test").is_err());
        assert!(Review::for_os("windows", &event, "\n", "").is_err());
        let mut app = crate::Launcher::new(Default::default(), true);
        app.mode = "create-event".into();
        assert!(Review::prepare(&app, &event, "", "Test").is_err());
        app.demo = false;
        app.mode = "root".into();
        assert!(Review::prepare(&app, &event, "", "Test").is_err());
    }
}
