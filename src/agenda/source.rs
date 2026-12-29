//! A single explicit read. Only the open desktop view owns the returned data.
use super::{Card, Local, Value, cards, render_cards};
use std::{fs::File, io::Read, path::Path, process::Command};

const BYTES: u64 = 8 * 1024 * 1024;
const ROWS: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Contacts,
    Schedule,
}

impl Kind {
    pub fn label(self) -> Option<&'static str> {
        self.provider(std::env::consts::OS).map(|p| p.0)
    }
    fn provider(self, os: &str) -> Option<(&'static str, &'static str)> {
        match (os, self) {
            ("macos", Self::Contacts) => Some(("Read Contacts app", include_str!("contacts.js"))),
            ("macos", Self::Schedule) => Some(("Read Calendar app", include_str!("calendar.js"))),
            ("windows", Self::Contacts) => {
                Some(("Read Windows Contacts", include_str!("contacts.ps1")))
            }
            ("windows", Self::Schedule) => Some(("Read open Outlook", include_str!("outlook.ps1"))),
            _ => None,
        }
    }

    fn command(self, os: &str) -> Result<Command, String> {
        let (_, script) = self
            .provider(os)
            .ok_or("No native provider on this desktop")?;
        let mut tool;
        if os == "macos" {
            tool = Command::new("/usr/bin/osascript");
            tool.args(["-l", "JavaScript", "-e", script]);
        } else {
            tool = Command::new("powershell.exe");
            tool.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script]);
        }
        Ok(tool)
    }

    fn read_file(self, path: &Path) -> Result<Snapshot, String> {
        let (extension, record) = if self == Self::Contacts {
            ("vcf", "VCARD")
        } else {
            ("ics", "VEVENT")
        };
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
            || !path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= BYTES)
        {
            return Err(format!(
                "Choose an absolute .{extension} file path up to 8 MiB."
            ));
        }
        let mut raw = String::new();
        File::open(path)
            .and_then(|f| f.take(BYTES + 1).read_to_string(&mut raw))
            .map_err(|_| "Cannot read the UTF-8 export.")?;
        if raw.len() as u64 > BYTES {
            return Err("Export exceeds 8 MiB".into());
        }
        self.snapshot(cards(&raw, record)?)
    }

    fn snapshot(self, rows: Vec<Card>) -> Result<Snapshot, String> {
        if rows.len() > ROWS {
            return Err("More than 4,096 records. Choose a smaller export.".into());
        }
        Ok(Snapshot { kind: self, rows })
    }

    fn decode(self, text: &str) -> Result<Snapshot, String> {
        let raw: Vec<Value> = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| "Invalid native response")?;
        let mut rows = Vec::new();
        for item in raw {
            if !item.is_object() {
                return Err("Unexpected provider record".into());
            }
            if self == Self::Contacts
                && let Some(raw) = item["vcard"].as_str()
            {
                rows.extend(cards(raw, "VCARD")?);
                continue;
            }
            let mut row = Card::default();
            let fields: &[&str] = match self {
                Self::Contacts => &[
                    "FN", "N", "NICKNAME", "ORG", "TITLE", "TEL", "EMAIL", "ADR", "BDAY",
                ],
                Self::Schedule => &[
                    "SUMMARY",
                    "DTSTART",
                    "DTEND",
                    "CATEGORIES",
                    "LOCATION",
                    "URL",
                    "DESCRIPTION",
                ],
            };
            for &name in fields {
                let value = &item[name];
                let all = value
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_else(|| std::slice::from_ref(value));
                for s in all
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    // Preserve individual values. A name containing a newline
                    // must never be interpreted as more vCard or iCal data.
                    let s = if name == "DESCRIPTION" {
                        let Some((_, url)) = super::meeting(s) else {
                            continue;
                        };
                        url
                    } else {
                        s.to_owned()
                    };
                    row.0.push((name.to_owned(), String::new(), s));
                }
            }
            rows.push(row);
        }
        self.snapshot(rows)
    }

    /// The caller must be handling an explicit user action in the current view.
    pub fn read(self, demo: bool, export: Option<&Path>) -> Result<Snapshot, String> {
        if demo {
            return Err("Personal sources are disabled in demo mode.".into());
        }
        if let Some(file) = export {
            return self.read_file(file);
        }
        let cmd = self.command(std::env::consts::OS)?;
        let raw = crate::native::execute_bounded::<BYTES>(cmd, None, true, 60).map_err(|_| {
            if cfg!(windows) && self == Self::Schedule {
                "Open classic Outlook and try again, or choose an export."
            } else {
                "Read failed. Check permissions or choose a smaller export."
            }
        })?;
        self.decode(&raw)
    }
}

pub struct Snapshot {
    kind: Kind,
    rows: Vec<Card>,
}
impl Snapshot {
    pub fn search(&self, args: &[String]) -> Result<Value, String> {
        let mode = if self.kind == Kind::Contacts {
            "contacts"
        } else {
            "schedule"
        };
        if args.first().map(String::as_str) != Some(mode) {
            return Err("Different source selected".into());
        }
        let words = args[1..].iter().map(String::as_str).collect::<Vec<_>>();
        render_cards(&self.rows, mode, &words, Local::now().naive_local())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_blocks_all_sources_and_providers_use_fixed_scripts() {
        for kind in [Kind::Contacts, Kind::Schedule] {
            assert!(kind.read(true, None).is_err());
            assert!(kind.read(true, Some(Path::new("demo.vcf"))).is_err());
            assert!(kind.command("linux").is_err());
            for os in ["windows", "macos"] {
                let cmd = kind.command(os).unwrap();
                assert_eq!(
                    cmd.get_args().collect::<Vec<_>>().last().copied().unwrap(),
                    kind.provider(os).unwrap().1
                );
            }
        }
    }

    #[test]
    fn contact_fields_and_vcards_are_isolated_from_markup() {
        let data = r#"[{"FN":"Ada\nTEL:900","TEL":["+1 555-0123"],"EMAIL":["ada@example.test","test@example.test"],"ADR":";;Example St;Example;;;","BDAY":"--02-03"},{"vcard":"BEGIN:VCARD\nNICKNAME:Test\nEND:VCARD"}]"#;
        let snapshot = Kind::Contacts.decode(data).unwrap();
        let result = snapshot
            .search(&["contacts".into(), "5550123".into()])
            .unwrap();
        let contact = &result["contacts"][0];
        assert_eq!(contact["name"], "Ada\nTEL:900");
        assert_eq!(contact["phones"].as_array().unwrap().len(), 1);
        assert_eq!(contact["emails"][1], "test@example.test");
        assert_eq!(contact["addresses"][0], "Example St, Example");
        assert_eq!(contact["birthday"], "--02-03");
        assert_eq!(snapshot.rows.len(), 2);
        assert!(snapshot.search(&["schedule".into()]).is_err());
        assert!(Kind::Contacts.decode("not json").is_err());
        assert!(Kind::Contacts.decode("[false]").is_err());
    }

    #[test]
    fn reported_events_reuse_meeting_filters_without_preserving_notes() {
        let snapshot = Kind::Schedule.decode(r#"[{"SUMMARY":"Review","DTSTART":"20450106T130000","DTEND":"20450106T134500","DESCRIPTION":"private note https://meet.google.com/example"},{"SUMMARY":"Offsite","DTSTART":"20450106","DTEND":"20450107"}]"#).unwrap();
        assert_eq!(
            snapshot.rows[0].get("DESCRIPTION"),
            "https://meet.google.com/example"
        );
        let day = ["schedule".into(), "2045-01-06".into()];
        let events = snapshot.search(&day).unwrap();
        assert_eq!(events["events"][0]["all_day"], true);
        let mut args = day.to_vec();
        args.push("meetings".into());
        let only_calls = snapshot.search(&args).unwrap();
        assert_eq!(only_calls["events"].as_array().unwrap().len(), 1);
        assert_eq!(
            only_calls["events"][0]["meeting"]["provider"],
            "Google Meet"
        );
    }

    #[test]
    fn explicit_export_is_read_once_and_supports_in_memory_filters() {
        let dir = std::env::temp_dir().join(format!("agenda-snapshot-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("test cards.vcf");
        std::fs::write(&file, "BEGIN:VCARD\nFN:Sample\nEND:VCARD").unwrap();
        assert!(Kind::Schedule.read(false, Some(&file)).is_err());
        let snapshot = Kind::Contacts.read(false, Some(&file)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let data = snapshot.search(&["contacts".into(), "sam".into()]).unwrap();
        assert_eq!(data["contacts"][0]["name"], "Sample");
        assert!(
            Kind::Contacts
                .snapshot((0..=ROWS).map(|_| Card::default()).collect())
                .is_err()
        );
    }
}
