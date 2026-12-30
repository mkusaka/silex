//! A single deliberately shared Schedule row. No calendar reads or disk writes.
use super::{People, field, schedule::relative, target};
use chrono::{Local, NaiveDateTime};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(crate) struct Meeting {
    pub title: String,
    pub link: Option<String>,
    pub button: &'static str,
    start: NaiveDateTime,
    end: NaiveDateTime,
    birthday: bool,
    deadline: Instant,
}

impl Meeting {
    fn pick(rows: &[Value], now: NaiveDateTime, instant: Instant) -> Option<Self> {
        let mut fallback = None;
        for row in rows {
            let parse = |field_name| {
                NaiveDateTime::parse_from_str(field(row, field_name), "%Y-%m-%d %H:%M:%S").ok()
            };
            let (Some(start), Some(end)) = (parse("start"), parse("end")) else {
                continue;
            };
            if end <= now || end <= start || start - now > chrono::Duration::minutes(30) {
                continue;
            }
            let birthday = row["all_day"] == true;
            if birthday
                && (start > now || !field(row, "category").eq_ignore_ascii_case("Birthdays"))
            {
                continue;
            }
            let link = target(row, false)
                .filter(|url| !birthday && url.len() <= 4096)
                .map(str::to_owned);
            let button = match field(&row["meeting"], "provider") {
                _ if link.is_none() => "",
                "Google Meet" => "Join Meet",
                "Teams" => "Join Teams",
                "Zoom" => "Join Zoom",
                "FaceTime" => "FaceTime",
                _ => "Join",
            };
            let meeting = Self {
                title: field(row, "title")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(128)
                    .collect(),
                button,
                link,
                start,
                end,
                birthday,
                deadline: instant + Duration::from_secs(1800),
            };
            if !birthday {
                return Some(meeting);
            }
            if fallback.is_none() {
                fallback = Some(meeting);
            }
        }
        fallback
    }

    fn remaining_at(&self, now: NaiveDateTime, instant: Instant) -> Duration {
        let left = (self.end - now).to_std().unwrap_or_default();
        left.min(self.deadline.saturating_duration_since(instant))
    }
    pub fn remaining(&self) -> Duration {
        self.remaining_at(Local::now().naive_local(), Instant::now())
    }
    pub fn badge(&self) -> String {
        if self.birthday {
            return "Today".into();
        }
        relative(self.start, self.end, Local::now().naive_local(), false)
    }
}

impl People {
    pub(super) fn request_meeting(&mut self, demo: bool) {
        if !demo {
            self.meeting_request = Some(!self.meeting_shared);
        }
    }

    pub(crate) fn sync_meeting(&mut self, slot: &mut Option<Meeting>, visible: bool) -> bool {
        let mut changed = false;
        if slot
            .as_ref()
            .is_some_and(|m| !visible || m.remaining().is_zero())
        {
            *slot = None;
            changed = true;
        }
        if let Some(share) = self.meeting_request.take() {
            if !share {
                *slot = None;
                self.notice = "Removed from Root".into();
                changed = true;
            } else if !visible {
                self.notice = "Enable Next Meeting in a visible Root slot first".into();
            } else {
                *slot = Meeting::pick(&self.rows, Local::now().naive_local(), Instant::now());
                changed = slot.is_some();
                self.notice = if changed {
                    "Shared on Root for up to 30 minutes"
                } else {
                    "No current event, event in the next 30 minutes or birthday in this view"
                }
                .into();
            }
        }
        self.meeting_shared = slot.is_some();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ongoing_and_imminent_events_beat_birthdays_and_expire_at_the_earlier_limit() {
        let at = Local::now().naive_local();
        let instant = Instant::now();
        let stamp = |s| {
            (at + chrono::Duration::seconds(s))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        };
        let birthday = json!({"start":stamp(-7200),"end":stamp(7200),"title":"Birthday","all_day":true,"category":"Birthdays"});
        let event = |s, e| json!({"start": stamp(s),"end":stamp(e),"title":"Design review","meeting":{"provider":"Google Meet","url":"https://meet.google.com/example"}});
        let rows = [
            birthday.clone(),
            event(-100, 0),
            event(1801, 2000),
            event(1800, 3600),
        ];
        let m = Meeting::pick(&rows, at, instant).unwrap();
        assert_eq!(m.button, "Join Meet");
        assert_eq!(m.remaining_at(at, instant), Duration::from_secs(1800));
        assert!(
            m.remaining_at(at, instant + Duration::from_secs(1800))
                .is_zero()
        );
        let mut people = People {
            rows: vec![birthday, event(-120, 180)],
            ..Default::default()
        };
        let mut shared = None;
        people.request_meeting(true);
        assert!(!people.sync_meeting(&mut shared, true));
        people.request_meeting(false);
        assert!(!people.sync_meeting(&mut shared, false));
        people.request_meeting(false);
        assert!(people.sync_meeting(&mut shared, true));
        let m = shared.as_ref().unwrap();
        assert_eq!(m.title, "Design review");
        assert!(
            m.remaining_at(at + chrono::Duration::seconds(180), instant)
                .is_zero()
        );
        assert!(people.sync_meeting(&mut shared, false));
        assert!(shared.is_none());
        people.rows.truncate(1);
        people.request_meeting(false);
        assert!(people.sync_meeting(&mut shared, true));
        assert_eq!(shared.as_ref().unwrap().badge(), "Today");
        people.request_meeting(false);
        assert!(people.sync_meeting(&mut shared, true));
        assert!(shared.is_none());
    }
}
