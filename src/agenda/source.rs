//! A single explicit read. System contacts may be shared with the desktop session in memory.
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
        Ok(Snapshot {
            kind: self,
            rows,
            native: false,
        })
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
                for mut card in cards(raw, "VCARD")? {
                    attach_leaf(&mut card, &item);
                    rows.push(card);
                }
                continue;
            }
            let mut row = Card::default();
            let fields: &[&str] = match self {
                Self::Contacts => &[
                    "FN", "N", "NICKNAME", "ORG", "TITLE", "TEL", "EMAIL", "ADR", "BDAY", "GIVEN",
                    "FAMILY",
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
                for field in all {
                    let labeled = self == Self::Contacts
                        && matches!(name, "TEL" | "EMAIL" | "ADR")
                        && field.is_object();
                    let (value, params) = if labeled {
                        let label = field["label"].as_str().unwrap_or_default().trim();
                        // Raw export parameters are uppercased by cards(). This
                        // internal lowercase tag cannot come from an export.
                        let params = if !label.is_empty()
                            && label.len() <= 128
                            && !label.chars().any(char::is_control)
                        {
                            format!("label:{label}")
                        } else {
                            String::new()
                        };
                        (&field["value"], params)
                    } else {
                        (field, String::new())
                    };
                    let Some(s) = value.as_str().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    if matches!(name, "GIVEN" | "FAMILY")
                        && (s.contains('@') || s.chars().any(char::is_control))
                    {
                        continue;
                    }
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
                    row.0.push((name.to_owned(), params, s));
                }
            }
            if self == Self::Contacts {
                attach_leaf(&mut row, &item);
            }
            rows.push(row);
        }
        let mut snapshot = self.snapshot(rows)?;
        snapshot.native = true;
        Ok(snapshot)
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

// Lowercase field names cannot be supplied by the vCard parser. Never
// include the native filename in rendered, exported or searchable data.
fn attach_leaf(row: &mut Card, item: &Value) {
    let Some(name) = item["leaf"].as_str() else {
        return;
    };
    if !name.is_empty()
        && name.len() <= 1024
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && (ext.eq_ignore_ascii_case("contact") || ext.eq_ignore_ascii_case("vcf"))
        })
    {
        row.0
            .push(("leaf".to_string(), String::new(), name.to_owned()));
    }
}

pub struct Snapshot {
    native: bool,
    kind: Kind,
    rows: Vec<Card>,
}
impl Snapshot {
    /// System snapshots only. Name parts are lookup keys and never become
    /// fields in the contact JSON returned by search or used by Open.
    pub fn native_contact_cards(&self) -> impl Iterator<Item = (Value, &str, &str)> {
        self.rows.iter().filter_map(|card| {
            if !self.native || self.kind != Kind::Contacts {
                return None;
            }
            let mut parts = card.get("N").split(';');
            let family = parts.next().unwrap_or_default();
            let given = parts.next().unwrap_or_default();
            let given = if given.is_empty() {
                card.get("GIVEN")
            } else {
                given
            };
            let family = if family.is_empty() {
                card.get("FAMILY")
            } else {
                family
            };
            Some((super::contact(card, &[])?, given.trim(), family.trim()))
        })
    }

    pub fn can_open_contact(&self) -> bool {
        self.native && self.kind == Kind::Contacts && cfg!(any(target_os = "macos", windows))
    }

    fn open_request(&self, selected: &Value, os: &str) -> Option<(Command, Vec<u8>)> {
        if !self.native || self.kind != Kind::Contacts {
            return None;
        }
        let mut matching = self
            .rows
            .iter()
            .filter(|row| super::contact(row, &[]).as_ref() == Some(selected));
        let row = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        match os {
            "macos" => {
                let mut cmd = Command::new("/usr/bin/osascript");
                cmd.args([
                    "-l",
                    "JavaScript",
                    "-e",
                    concat!(
                        include_str!("contacts.js"),
                        "\n",
                        include_str!("open_contact.js")
                    ),
                ]);
                let input = serde_json::json!({"name":selected["name"],"organization":selected["organization"],"title":selected["title"],"emails":selected["emails"],"phones":selected["phones"]});
                Some((cmd, serde_json::to_vec(&input).ok()?))
            }
            "windows" => {
                let name = row.get("leaf");
                if name.is_empty() {
                    return None;
                }
                let mut cmd = Command::new("powershell.exe");
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-Command",
                    include_str!("open_contact.ps1"),
                ]);
                Some((cmd, name.as_bytes().to_vec()))
            }
            _ => None,
        }
    }

    /// Prepare a single explicit action. The worker owns no snapshot handle.
    pub fn open_contact(&self, selected: &Value) -> Option<std::sync::mpsc::Receiver<bool>> {
        let (command, input) = self.open_request(selected, std::env::consts::OS)?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("silex-contact".into())
            .spawn(move || {
                let opened = crate::native::execute_bounded::<128>(command, Some(&input), true, 30)
                    .is_ok_and(|s| s.trim() == "opened");
                let _ = tx.send(opened);
            })
            .ok()?;
        Some(rx)
    }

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
    fn only_unique_native_results_prepare_open_requests() {
        let item = serde_json::json!({"FN":"Example","EMAIL":["name@example.test"],"leaf":"private.contact"});
        let native = Kind::Contacts
            .decode(&serde_json::json!([item]).to_string())
            .unwrap();
        let result = native.search(&["contacts".into()]).unwrap();
        let selected = &result["contacts"][0];
        assert!(!result.to_string().contains("private.contact"));
        let (cmd, bytes) = native.open_request(selected, "windows").unwrap();
        assert_eq!(bytes, b"private.contact");
        assert!(!format!("{cmd:?}").contains("private.contact"));
        let (cmd, bytes) = native.open_request(selected, "macos").unwrap();
        assert!(!format!("{cmd:?}").contains("name@example.test"));
        assert!(
            String::from_utf8(bytes)
                .unwrap()
                .contains("name@example.test")
        );
        let duplicate = Kind::Contacts
            .decode(&serde_json::json!([item, item]).to_string())
            .unwrap();
        assert!(duplicate.open_request(selected, "macos").is_none());
        let file = Kind::Contacts.snapshot(native.rows).unwrap();
        assert!(file.open_request(selected, "windows").is_none());
        for leaf in ["../other.vcf", "x.exe", "other:thing.vcf", "sub\\x.contact"] {
            let mut card = Card::default();
            attach_leaf(&mut card, &serde_json::json!({"leaf":leaf}));
            assert_eq!(card.get("leaf"), "");
        }
    }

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
    fn system_name_components_stay_out_of_card_output_and_export_indexes() {
        let snapshot=Kind::Contacts.decode(r#"[{"FN":"Example","GIVEN":"Synthetic","FAMILY":"Person"},{"vcard":"BEGIN:VCARD\nFN:Example Studio\nN:Family;First;;;\nEND:VCARD\n"},{"FN":"Other","GIVEN":"not@example.test","FAMILY":"bad\nfield"}]"#).unwrap();
        let records = snapshot.native_contact_cards().collect::<Vec<_>>();
        assert_eq!((records[0].1, records[0].2), ("Synthetic", "Person"));
        assert_eq!((records[1].1, records[1].2), ("First", "Family"));
        assert_eq!((records[2].1, records[2].2), ("", ""));
        let data = snapshot
            .search(&["contacts".into(), "Synthetic".into()])
            .unwrap();
        assert_eq!(data["contacts"][0]["name"], "Example");
        assert!(!data.to_string().contains("Synthetic"));
        let export = Kind::Contacts
            .snapshot(super::super::cards("BEGIN:VCARD\nFN:A\nEND:VCARD", "VCARD").unwrap())
            .unwrap();
        assert_eq!(export.native_contact_cards().count(), 0);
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
    fn method_labels_survive_filters_without_becoming_contact_values() {
        let data = r#"[{"FN":"Fixture","EMAIL":[{"value":"first@example.test","label":"Work"},{"value":"second@example.test","label":"Bad\nLabel"}],"TEL":["1234"],"ADR":[{"value":";;;","label":"Skip"},{"value":"St;City","label":"Home"}]}]"#;
        let snapshot = Kind::Contacts.decode(data).unwrap();
        let result = snapshot
            .search(&["contacts".into(), "fixture".into()])
            .unwrap();
        let item = &result["contacts"][0];
        assert_eq!(item["labels"]["emails"], serde_json::json!(["Work", ""]));
        assert_eq!(item["labels"]["addresses"], serde_json::json!(["Home"]));
        assert_eq!(item["addresses"][0], "St, City");
        assert_eq!(item["emails"][0], "first@example.test");
        assert!(item["labels"]["phones"].is_null());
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
