//! Local iCalendar and vCard exports with separately stored Silex appointments.
pub mod appointment;
#[path = "agenda/source.rs"]
pub mod source;
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

#[derive(Default)]
struct Card(Vec<(String, String, String)>);
impl Card {
    fn get(&self, key: &str) -> &str {
        self.0
            .iter()
            .find(|(name, _, _)| name == key)
            .map_or("", |(_, _, s)| s.as_str())
    }
    fn fields(&self, key: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(name, _, _)| name == key)
            .map(|(_, _, v)| v.as_str())
            .collect()
    }
}
fn unescape(s: &str) -> String {
    let mut chars = s.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(v @ ('\\' | ',' | ';')) => out.push(v),
                Some(x) => {
                    out.push('\\');
                    out.push(x);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn cards(raw: &str, record: &str) -> Result<Vec<Card>, String> {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.trim_start_matches('\u{feff}').lines() {
        if let Some(cont) = line.strip_prefix([' ', '\t']) {
            lines
                .last_mut()
                .ok_or("unexpected continuation")?
                .push_str(cont);
        } else {
            lines.push(line.to_owned());
        }
        if lines.len() > 100_000 {
            return Err("too many lines".into());
        }
    }
    let mut current = None;
    let mut nested = Vec::new();
    let mut results = Vec::new();
    for line in lines {
        let Some((left, right)) = line.split_once(':') else {
            continue;
        };
        if left.eq_ignore_ascii_case("BEGIN") {
            if current.is_some() {
                nested.push(right.to_ascii_uppercase());
            } else if right.eq_ignore_ascii_case(record) {
                current = Some(Card::default());
            }
            continue;
        }
        if current.is_none() {
            continue;
        }
        if left.eq_ignore_ascii_case("END") {
            if let Some(open) = nested.pop() {
                if !right.eq_ignore_ascii_case(&open) {
                    return Err("mismatched component".into());
                }
            } else if right.eq_ignore_ascii_case(record) {
                results.push(current.take().ok_or("unexpected component end")?);
            } else {
                return Err("unexpected component end".into());
            }
            continue;
        }
        if !nested.is_empty() {
            continue;
        }
        let (key, params) = left.split_once(';').unwrap_or((left, ""));
        let key = key
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let params = params.to_ascii_uppercase();
        if params.contains("ENCODING=") || matches!(key.as_str(), "PHOTO" | "LOGO" | "ATTACH") {
            continue;
        }
        if let Some(card) = current.as_mut() {
            card.0.push((key, params, unescape(right)));
        }
    }
    if current.is_some() {
        return Err("incomplete component".into());
    }
    Ok(results)
}

fn terms(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}
fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}
fn contact(c: &Card, q: &[String]) -> Option<Value> {
    let mut name = c.get("FN").to_owned();
    if name.is_empty() {
        let parts = c.get("N").split(';').collect::<Vec<_>>();
        name = [3, 1, 2, 0, 4]
            .into_iter()
            .filter_map(|i| parts.get(i).copied())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
    }
    let organization = c.get("ORG").replace(';', " ");
    if name.is_empty() {
        name = organization.clone();
    }
    let emails = c.fields("EMAIL");
    let phones = c
        .fields("TEL")
        .into_iter()
        .map(|v| v.strip_prefix("tel:").unwrap_or(v))
        .collect::<Vec<_>>();
    let addresses = c
        .fields("ADR")
        .into_iter()
        .map(|a| {
            a.split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>();
    let title = c.get("TITLE");
    let nick = c.get("NICKNAME");
    if name.is_empty() {
        name = std::iter::once(nick)
            .chain(emails.iter().copied())
            .chain(phones.iter().copied())
            .find(|v| !v.is_empty())
            .unwrap_or_default()
            .to_owned();
    }
    if name.is_empty() && addresses.is_empty() {
        return None;
    }
    let fields = [
        &name,
        &organization,
        title,
        nick,
        &emails.join(" "),
        &phones.join(" "),
        &addresses.join(" "),
        c.get("N"),
        c.get("GIVEN"),
        c.get("FAMILY"),
    ]
    .join("\n")
    .to_lowercase();
    let normalized = phones.iter().map(|s| digits(s)).collect::<Vec<_>>();
    if !q.iter().all(|t| {
        fields.contains(t)
            || (t.chars().all(|v| v.is_ascii_digit() || "+.()-".contains(v))
                && !digits(t).is_empty()
                && normalized.iter().any(|n| n.contains(&digits(t))))
    }) {
        return None;
    }
    let mut item = json!({"name":name,"organization":organization,"title":title,"nickname":nick,"phones":phones,"emails":emails,"addresses":addresses,"birthday":c.get("BDAY")});
    for (field, key) in [("EMAIL", "emails"), ("TEL", "phones"), ("ADR", "addresses")] {
        let labels: Vec<_> = c
            .0
            .iter()
            .filter(|(name, _, value)| {
                name == field && (field != "ADR" || value.split(';').any(|s| !s.trim().is_empty()))
            })
            .map(|(_, params, _)| {
                params
                    .strip_prefix("label:")
                    .or_else(|| {
                        params
                            .split(';')
                            .find_map(|p| p.strip_prefix("TYPE="))
                            .and_then(|v| {
                                v.split(',').find_map(|t| match t {
                                    "WORK" => Some("work"),
                                    "HOME" => Some("home"),
                                    "CELL" | "MOBILE" => Some("mobile"),
                                    "MAIN" => Some("main"),
                                    "SUPPORT" => Some("support"),
                                    _ => None,
                                })
                            })
                    })
                    .unwrap_or_default()
            })
            .collect();
        if labels.iter().any(|s| !s.is_empty()) {
            item["labels"][key] = json!(labels);
        }
    }
    Some(item)
}

fn meeting(s: &str) -> Option<(&'static str, String)> {
    for raw in s.split_whitespace() {
        let raw = raw.trim_matches(['<', '>', '(', ')', '[', ']', ',', ';', '.']);
        let Ok(u) = url::Url::parse(raw) else {
            continue;
        };
        if u.scheme() != "https"
            || !u.username().is_empty()
            || u.password().is_some()
            || u.path() == "/"
        {
            continue;
        }
        let host = u.host_str().unwrap_or_default();
        let provider = match host {
            "meet.google.com" => "Google Meet",
            "teams.microsoft.com" | "teams.live.com" => "Teams",
            "facetime.apple.com" => "FaceTime",
            h if h == "zoom.us"
                || h.ends_with(".zoom.us")
                || h == "zoom.com"
                || h.ends_with(".zoom.com") =>
            {
                "Zoom"
            }
            _ => continue,
        };
        return Some((provider, u.to_string()));
    }
    None
}

fn stamp(c: &Card, field: &str) -> Option<(NaiveDateTime, bool)> {
    let mut matches = c.0.iter().filter(|(name, _, _)| name == field);
    let (_, params, value) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let tz = params.split(';').find_map(|p| p.strip_prefix("TZID="));
    if value.len() == 8 {
        let day = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        return Some((day.and_hms_opt(0, 0, 0)?, true));
    }
    let dt = NaiveDateTime::parse_from_str(value.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    let dt = match tz {
        Some("UTC" | "ETC/UTC") => dt.and_utc().with_timezone(&Local).naive_local(),
        Some(_) => return None,
        None if value.ends_with('Z') => Utc
            .from_utc_datetime(&dt)
            .with_timezone(&Local)
            .naive_local(),
        None => dt,
    };
    Some((dt, false))
}

struct Event<'a> {
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
    title: &'a str,
    category: &'a str,
    location: &'a str,
    call: Option<(&'static str, String)>,
}
impl<'a> Event<'a> {
    fn parse(c: &'a Card) -> Option<Self> {
        if c.get("STATUS").eq_ignore_ascii_case("CANCELLED")
            || !c.get("RRULE").is_empty()
            || !c.get("DURATION").is_empty()
        {
            return None;
        }
        let (start, all_day) = stamp(c, "DTSTART")?;
        let end = if c.get("DTEND").is_empty() {
            if all_day {
                start.checked_add_days(chrono::Days::new(1))?
            } else {
                start
            }
        } else {
            let (end, date) = stamp(c, "DTEND")?;
            if end <= start || date != all_day {
                return None;
            }
            end
        };
        let call = ["URL", "CONFERENCE", "LOCATION", "DESCRIPTION"]
            .into_iter()
            .find_map(|k| meeting(c.get(k)));
        Some(Self {
            start,
            end,
            all_day,
            title: c.get("SUMMARY"),
            category: c.get("CATEGORIES"),
            location: c.get("LOCATION"),
            call,
        })
    }
    fn matches(
        &self,
        day: Option<NaiveDate>,
        now: NaiveDateTime,
        only_calls: bool,
        query: &[String],
    ) -> bool {
        if only_calls && self.call.is_none() {
            return false;
        }
        if let Some(day) = day {
            if self.start.date() != day
                && !(self.start.date() < day && self.end > day.and_time(chrono::NaiveTime::MIN))
            {
                return false;
            }
        } else if self.end <= now && self.start != now {
            return false;
        }
        let fields = format!(
            "{}\n{}\n{}\n{}",
            self.title,
            self.location,
            self.category,
            self.call.as_ref().map_or("", |v| v.0)
        )
        .to_lowercase();
        query.iter().all(|q| fields.contains(q))
    }
    fn value(&self, now: NaiveDateTime) -> Value {
        json!({"title":self.title,"category":self.category,"location":self.location,"all_day":self.all_day,
            "start":self.start.to_string(),"end":self.end.to_string(),
            "ongoing":self.start<=now&&now<self.end,
            "meeting":self.call.as_ref().map(|(provider,url)|json!({"provider":provider,"url":url}))})
    }
}

fn render(raw: &str, verb: &str, args: &[&str], now: NaiveDateTime) -> Result<Value, String> {
    let record = if verb == "contacts" {
        "VCARD"
    } else {
        "VEVENT"
    };
    render_cards(&cards(raw, record)?, verb, args, now)
}

fn render_cards(
    records: &[Card],
    verb: &str,
    args: &[&str],
    now: NaiveDateTime,
) -> Result<Value, String> {
    if verb == "contacts" {
        let query = terms(&args.join(" "));
        let mut result = records
            .iter()
            .filter_map(|c| contact(c, &query))
            .collect::<Vec<_>>();
        result.sort_by_cached_key(|c| c["name"].as_str().unwrap_or_default().to_lowercase());
        return Ok(json!({"contacts":result}));
    }
    if verb != "schedule" {
        return Err("expected schedule or contacts".into());
    }
    let mut args = args;
    let mut day = None;
    let mut only_calls = false;
    while let Some((&word, tail)) = args.split_first() {
        match word {
            "today" => day = Some(now.date()),
            "tomorrow" => day = Some(now.date().succ_opt().ok_or("invalid date")?),
            "meetings" => only_calls = true,
            "upcoming" => day = None,
            _ if word.len() == 10 && word.as_bytes()[4] == b'-' && word.as_bytes()[7] == b'-' => {
                day = Some(NaiveDate::parse_from_str(word, "%Y-%m-%d").map_err(|_| "invalid day")?)
            }
            _ => break,
        }
        args = tail;
    }
    let query = terms(&args.join(" "));
    let mut events = Vec::new();
    let mut skipped = 0;
    for card in records {
        let Some(event) = Event::parse(card) else {
            skipped += 1;
            continue;
        };
        if event.matches(day, now, only_calls, &query) {
            events.push(event);
        }
    }
    events.sort_by_key(|e| e.start);
    Ok(json!({"events":events.iter().map(|e|e.value(now)).collect::<Vec<_>>(),"skipped":skipped}))
}

pub fn cli(args: &[String], config: &Path) -> Result<String, String> {
    let (verb, rest) = args.split_first().ok_or("missing command")?;
    let mut explicit = false;
    let mut file = config.join(if verb == "contacts" {
        "contacts.vcf"
    } else {
        "calendar.ics"
    });
    let mut words = Vec::new();
    let mut it = rest.iter();
    while let Some(word) = it.next() {
        if word == "--file" {
            explicit = true;
            file = it.next().ok_or("expected export path")?.into();
        } else {
            words.push(word.as_str());
        }
    }
    let mut paths = vec![file.clone()];
    if !explicit && verb == "schedule" {
        let folder = config.join("events");
        if folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            for entry in std::fs::read_dir(folder).map_err(|_| "Unable to list local events")? {
                let path = entry.map_err(|_| "Cannot read local event")?.path();
                if path.extension().is_some_and(|s| s == "ics") {
                    paths.push(path);
                    if paths.len() > 4097 {
                        return Err("Too many local events".into());
                    }
                }
            }
            paths[1..].sort();
            if paths.len() > 1 && !file.exists() {
                paths.remove(0);
            }
        }
    }
    let mut text = String::new();
    for path in paths {
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err("provide a local export with --file PATH".into());
        }
        let limit = 8 * 1024 * 1024 + 1 - text.len() as u64;
        File::open(path)
            .and_then(|f| f.take(limit).read_to_string(&mut text))
            .map_err(|_| "cannot read UTF-8 export")?;
        if text.len() > 8 * 1024 * 1024 {
            return Err("export exceeds 8 MiB".into());
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
    }
    Ok(render(&text, verb, &words, Local::now().naive_local())?.to_string())
}

/// Keep demo events reproducible regardless of when the app opens.
pub fn demo_time() -> NaiveDateTime {
    Local::now()
        .date_naive()
        .and_hms_opt(19, 50, 0)
        .expect("valid demo clock")
}

/// A synthetic dataset that never touches the file system, even with --file in args.
pub fn demo(args: &[String]) -> Result<String, String> {
    demo_records(args, demo_time(), true).map(|data| data.to_string())
}

/// Match the five calendar entries in the desktop fixture. The CLI adds a
/// synthetic contact birthday to exercise all-day events on the first day.
pub fn desktop_demo(args: &[String], now: NaiveDateTime) -> Result<Value, String> {
    demo_records(args, now, false)
}

fn demo_records(args: &[String], now: NaiveDateTime, cli_fixture: bool) -> Result<Value, String> {
    let (verb, rest) = args.split_first().ok_or("missing command")?;
    let text = match verb.as_str() {
        "contacts" if !cli_fixture => {
            let today = now.format("1992-%m-%d");
            let soon = now.checked_add_signed(chrono::Duration::days(3)).ok_or("date out of range")?;
            let soon = soon.format("--%m-%d");
            format!("BEGIN:VCARD
FN:Ada Example
ORG:Analytical Engines
TITLE:Principal Engineer
BDAY:{today}
EMAIL;TYPE=home:ada@example.com
EMAIL;TYPE=work:ada.work@example.org
TEL;TYPE=mobile:+1 (555) 010-0100
TEL;TYPE=work:+1 (555) 010-0101
ADR;TYPE=home:;;100 Difference Way;San Francisco;CA 94107;;
END:VCARD
BEGIN:VCARD
FN:Grace Sample
ORG:Example Labs
TITLE:Compiler Architect
BDAY:{soon}
EMAIL;TYPE=home:grace@example.com
TEL;TYPE=mobile:+1 (555) 010-0112
END:VCARD
BEGIN:VCARD
FN:Alan Placeholder
ORG:Bletchley Institute
TITLE:Research Fellow
BDAY:1988-06-23
EMAIL;TYPE=work:alan@example.org
TEL;TYPE=mobile:+1 (555) 010-0124
ADR;TYPE=work:;;42 Enigma Ave;Cambridge;MA 02139;;
END:VCARD
BEGIN:VCARD
FN:Margaret Mock
ORG:Apollo Systems
TITLE:Director of Flight Software
EMAIL;TYPE=work:margaret@example.com
END:VCARD
BEGIN:VCARD
FN:Claude Synthetic
ORG:Information Theory
TEL;TYPE=mobile:+1 (555) 010-0148
END:VCARD
BEGIN:VCARD
ORG:Example Hardware Co.
EMAIL;TYPE=support:support@example.com
TEL;TYPE=main:+1 (555) 010-0199
END:VCARD")
        }
        "contacts" => "BEGIN:VCARD\nFN:Alex Example\nORG:Example Studio\nEMAIL:alex@example.org\nTEL:+1-202-555-0100\nEND:VCARD\nBEGIN:VCARD\nFN:Jo Sample\nTITLE:Designer\nEMAIL:jo@example.org\nEND:VCARD".to_owned(),
        "schedule" => {
            let today=now.date().format("%Y%m%d");
            let tomorrow=now.date().succ_opt().ok_or("date out of range")?.format("%Y%m%d");
            let birthday= if cli_fixture {
                format!("BEGIN:VEVENT\nSUMMARY:Ada’s Birthday (34)\nCATEGORIES:Birthdays\nDTSTART;VALUE=DATE:{today}\nEND:VEVENT\n")
            } else { String::new() };
            let offset=|mins| (now+chrono::Duration::minutes(mins)).format("%Y%m%dT%H%M%S").to_string();
            let (first,first_end,second,second_end) = (offset(15),offset(45),offset(90),offset(120));
            format!("BEGIN:VCALENDAR
{birthday}BEGIN:VEVENT
SUMMARY:Switchblade Ranking & Motion Review
CATEGORIES:Engineering
URL:https://meet.google.com/example
DTSTART:{first}
DTEND:{first_end}
END:VEVENT
BEGIN:VEVENT
SUMMARY:Liquid Glass Preset Critique
CATEGORIES:Design
URL:https://zoom.us/j/123456789
DTSTART:{second}
DTEND:{second_end}
END:VEVENT
BEGIN:VEVENT
SUMMARY:Ship Beta Release Cut
CATEGORIES:Milestones
DTSTART;VALUE=DATE:{tomorrow}
END:VEVENT
BEGIN:VEVENT
SUMMARY:Blood Compiler Sync
CATEGORIES:Engineering
LOCATION:Studio Conference
DTSTART:{tomorrow}T100000
DTEND:{tomorrow}T110000
END:VEVENT
BEGIN:VEVENT
SUMMARY:Dinner at Home
CATEGORIES:Family
DTSTART:{tomorrow}T183000
DTEND:{tomorrow}T200000
END:VEVENT
END:VCALENDAR")
        },
        _=>return Err("expected schedule or contacts".into())
    };
    let args_ref = rest.iter().map(String::as_str).collect::<Vec<_>>();
    // The native demo keeps the source order. Real snapshots and the CLI
    // retain the alphabetic ordering used by render_cards.
    if verb == "contacts" && !cli_fixture {
        let query = terms(&rest.join(" "));
        let rows = cards(&text, "VCARD")?
            .iter()
            .filter_map(|card| contact(card, &query))
            .collect::<Vec<_>>();
        return Ok(json!({"contacts":rows}));
    }
    render(&text, verb, &args_ref, now)
}

/// Select the most recent ongoing meeting, or the first upcoming time slot.
/// Conflicting rooms stay visible. Duplicate invitations share a single choice.
pub fn join_choices(mut events: Vec<Value>) -> Vec<Value> {
    events.retain(|e| {
        e["all_day"] == false
            && e["meeting"]["url"].as_str().is_some_and(|s| !s.is_empty())
            && e["start"] != e["end"]
    });
    events.sort_by(|a, b| {
        let running = a["ongoing"] == true;
        let other = b["ongoing"] == true;
        other.cmp(&running).then_with(|| {
            let order = a["start"].as_str().cmp(&b["start"].as_str());
            if running {
                order
                    .reverse()
                    .then_with(|| a["end"].as_str().cmp(&b["end"].as_str()))
            } else {
                order
            }
        })
    });
    let Some(first) = events.first() else {
        return events;
    };
    let now = first["ongoing"] == true;
    let start = first["start"].clone();
    let mut rooms = std::collections::HashSet::new();
    events.retain(|e| {
        ((now && e["ongoing"] == true) || e["start"] == start)
            && rooms.insert(e["meeting"]["url"].as_str().unwrap_or("").to_owned())
    });
    events
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
}

fn clock(token: &str, bare: bool) -> Option<u32> {
    match token {
        "noon" => return Some(720),
        "midnight" => return Some(0),
        _ => {}
    }
    let am = token.ends_with("am");
    let pm = token.ends_with("pm");
    let s = if am || pm {
        &token[..token.len() - 2]
    } else {
        token
    };
    let (h, m) = if let Some((h, m)) = s.split_once(':') {
        if m.len() != 2 {
            return None;
        }
        (h, m.parse::<u32>().ok()?)
    } else if bare || am || pm {
        (s, 0)
    } else {
        return None;
    };
    if h.is_empty() || h.len() > 2 || !h.bytes().all(|c| c.is_ascii_digit()) || m > 59 {
        return None;
    }
    let mut hour = h.parse::<u32>().ok()?;
    if am || pm {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if pm { 12 } else { 0 };
    }
    (hour < 24).then_some(hour * 60 + m)
}

fn period(parts: &[String]) -> Option<(u32, usize)> {
    let mut minutes = 0u32;
    let mut used = 0;
    for _ in 0..2 {
        let mut cursor = used;
        if cursor > 0 && parts.get(cursor).is_some_and(|s| s == "and") {
            cursor += 1;
        }
        let Some(piece) = parts.get(cursor) else {
            break;
        };
        let split = piece.bytes().take_while(|b| b.is_ascii_digit()).count();
        let (n, unit) = if matches!(piece.as_str(), "a" | "an") {
            (1, "")
        } else if split > 0 {
            (piece[..split].parse::<u32>().ok()?, &piece[split..])
        } else {
            break;
        };
        cursor += 1;
        let unit = if unit.is_empty() {
            let Some(word) = parts.get(cursor) else { break };
            cursor += 1;
            word.as_str()
        } else {
            unit
        };
        let factor = match unit {
            "hours" | "hour" | "hr" | "hrs" | "h" => 60,
            "minutes" | "minute" | "min" | "mins" | "m" => 1,
            _ => break,
        };
        minutes = minutes.checked_add(n.checked_mul(factor)?)?;
        used = cursor;
    }
    (1..=1440).contains(&minutes).then_some((minutes, used))
}

fn date_word(words: &[String], today: NaiveDate) -> Result<Option<(NaiveDate, usize)>, String> {
    use chrono::Datelike;
    let Some(first) = words.first() else {
        return Ok(None);
    };
    let invalid = "Invalid event date";
    if first == "today" {
        return Ok(Some((today, 1)));
    }
    if first == "tomorrow" {
        return Ok(Some((today.succ_opt().ok_or(invalid)?, 1)));
    }
    if first.len() == 10 && first.as_bytes()[4] == b'-' && first.as_bytes()[7] == b'-' {
        let date = NaiveDate::parse_from_str(first, "%Y-%m-%d").map_err(|_| invalid)?;
        if !(1..=9999).contains(&date.year()) {
            return Err(invalid.into());
        }
        return Ok(Some((date, 1)));
    }
    let prefix = usize::from(matches!(first.as_str(), "this" | "next"));
    if let Some(word) = words.get(prefix)
        && let Ok(day) = word.parse::<chrono::Weekday>()
    {
        let mut delta =
            (day.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7;
        if delta == 0 && first == "next" {
            delta = 7;
        }
        return Ok(Some((
            today
                .checked_add_days(chrono::Days::new(delta.into()))
                .ok_or(invalid)?,
            1 + prefix,
        )));
    }
    if let Ok(month) = first.parse::<chrono::Month>()
        && let Some(day) = words.get(1)
    {
        let digits = day.trim_end_matches(',').trim_end_matches(
            ["st", "nd", "rd", "th"]
                .iter()
                .find(|s| day.trim_end_matches(',').ends_with(**s))
                .copied()
                .unwrap_or(""),
        );
        if let Ok(d) = digits.parse::<u32>() {
            let year = words
                .get(2)
                .filter(|s| s.len() == 4)
                .and_then(|s| s.parse::<i32>().ok());
            let start = year.unwrap_or(today.year());
            let date = (start..=start.saturating_add(8))
                .filter_map(|y| NaiveDate::from_ymd_opt(y, month.number_from_month(), d))
                .find(|d| year.map_or(*d >= today, |y| d.year() == y))
                .ok_or(invalid)?;
            return Ok(Some((date, 2 + usize::from(year.is_some()))));
        }
    }
    Ok(None)
}

/// Build a reviewed local wall-clock appointment. No file or host is accessed.
pub fn draft_at(text: &str, now: NaiveDateTime) -> Result<Draft, String> {
    if text.len() > 2048 || text.contains(char::is_control) {
        return Err("Use one line of up to 2048 bytes".into());
    }
    let mut raw: Vec<String> = Vec::new();
    for token in text.split_whitespace() {
        if matches!(token.to_ascii_lowercase().as_str(), "am" | "pm")
            && let Some(prev) = raw.last_mut()
            && prev.ends_with(|c: char| c.is_ascii_digit())
        {
            prev.push_str(token);
        } else {
            raw.push(token.to_owned());
        }
    }
    let words = raw
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut title: Vec<&str> = Vec::new();
    let mut start = None;
    let mut date = None;
    let mut duration = None;
    let mut all_day = false;
    let mut i = match words.as_slice() {
        [cmd, event, ..]
            if matches!(cmd.as_str(), "create" | "add" | "new") && event == "event" =>
        {
            2
        }
        [cmd, ..] if cmd == "cal" => 1,
        _ => 0,
    };
    while i < words.len() {
        let part = &words[i];
        let next = words.get(i + 1).map_or("", String::as_str);
        if matches!(
            part.as_str(),
            "every" | "weekdays" | "daily" | "weekly" | "monthly" | "yearly"
        ) {
            return Err("Recurring events require the system calendar".into());
        }
        if part == "for"
            && let Some((length, n)) = period(&words[i + 1..])
        {
            if duration.replace(length).is_some() {
                return Err("Choose either a time range or a duration".into());
            }
            i += 1 + n;
            continue;
        }
        if (part == "all" && next == "day") || part == "all-day" {
            all_day = true;
            i += if part == "all" { 2 } else { 1 };
            continue;
        }
        if let Some((d, n)) = date_word(&words[i..], now.date())? {
            if date.replace(d).is_some() {
                return Err("Use one event date".into());
            }
            if title.last().is_some_and(|s| s.eq_ignore_ascii_case("on")) {
                title.pop();
            }
            i += n;
            continue;
        }
        let range = part
            .split_once(['-', '–'])
            .map(|(a, b)| (a, b, 1))
            .or_else(|| {
                if matches!(next, "to" | "until" | "-" | "–") {
                    Some((part.as_str(), words.get(i + 2)?.as_str(), 3))
                } else {
                    None
                }
            });
        let mut length = 1;
        let mut time = clock(part, false);
        if let Some((a, b, n)) = range
            && let Some(end) = clock(b, false)
            && let Some(mut begin) = clock(a, true)
        {
            if !a.ends_with("am")
                && !a.ends_with("pm")
                && b.ends_with("pm")
                && begin < 720
                && begin + 720 < end
            {
                begin += 720;
            }
            if end <= begin || duration.replace(end - begin).is_some() {
                return Err("Use a later end time and no extra duration".into());
            }
            time = Some(begin);
            length = n;
        }
        if let Some(time) = time {
            if start.replace(time).is_some() {
                return Err("Use one start time".into());
            }
            if title
                .last()
                .is_some_and(|s| s.eq_ignore_ascii_case("at") || s.eq_ignore_ascii_case("from"))
            {
                title.pop();
            }
            i += length;
            continue;
        }
        title.push(&raw[i]);
        i += 1;
    }
    let title = title.join(" ");
    if title.is_empty() {
        return Err("Give the event a title".into());
    }
    if all_day && (start.is_some() || duration.is_some()) {
        return Err("Remove the time from an all-day event".into());
    }
    let start = if all_day {
        0
    } else {
        start.ok_or("Include a time such as 10am, or all day")?
    };
    let mut start = date
        .unwrap_or(now.date())
        .and_hms_opt(start / 60, start % 60, 0)
        .ok_or("Invalid time")?;
    if !all_day && date.is_none() && start <= now {
        start = start
            .checked_add_days(chrono::Days::new(1))
            .ok_or("Date out of range")?;
    }
    let end = start
        .checked_add_signed(chrono::Duration::minutes(if all_day {
            1440
        } else {
            duration.unwrap_or(60).into()
        }))
        .ok_or("Date out of range")?;
    Ok(Draft {
        title,
        start,
        end,
        all_day,
    })
}

pub fn draft(text: &str) -> Result<Draft, String> {
    draft_at(text, Local::now().naive_local())
}

fn folded(field: &str) -> String {
    let mut remaining = field;
    let mut result = String::new();
    while remaining.len() > 75 {
        let n = remaining.floor_char_boundary(if result.is_empty() { 75 } else { 74 });
        result.push_str(&remaining[..n]);
        result.push_str("\r\n ");
        remaining = &remaining[n..];
    }
    if !result.is_empty() && remaining.len() == 75 {
        let n = remaining.floor_char_boundary(74);
        result.push_str(&remaining[..n]);
        result.push_str("\r\n ");
        remaining = &remaining[n..];
    }
    result.push_str(remaining);
    result.push_str("\r\n");
    result
}

fn ical(event: &Draft, location: &str, id: &str) -> Result<String, String> {
    use chrono::Datelike;
    if location.len() > 2048
        || location.contains(char::is_control)
        || event.title.contains(char::is_control)
        || event.title.trim().is_empty()
        || event.title.len() > 2048
        || event.end <= event.start
        || !(1..=9999).contains(&event.start.year())
        || event.end.year() > 9999
    {
        return Err("Check title, location and time".into());
    }
    let escape = |s: &str| {
        s.replace('\\', "\\\\")
            .replace(',', "\\,")
            .replace(';', "\\;")
    };
    let stamp = |label: &str, dt: NaiveDateTime| -> Result<String, String> {
        if event.all_day {
            return Ok(format!("{label};VALUE=DATE:{}\r\n", dt.format("%Y%m%d")));
        }
        let instant = Local
            .from_local_datetime(&dt)
            .single()
            .ok_or("The local clock time is ambiguous or does not exist")?;
        Ok(format!(
            "{label}:{}\r\n",
            instant.to_utc().format("%Y%m%dT%H%M%SZ")
        ))
    };
    let mut out = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Silex//Calendar//EN\r\nBEGIN:VEVENT\r\nUID:{id}@silex.invalid\r\nDTSTAMP:{}\r\n",
        Utc::now().format("%Y%m%dT%H%M%SZ")
    );
    out += &stamp("DTSTART", event.start)?;
    out += &stamp("DTEND", event.end)?;
    out += &folded(&format!("SUMMARY:{}", escape(&event.title)));
    if !location.trim().is_empty() {
        out += &folded(&format!("LOCATION:{}", escape(location.trim())));
    }
    out += "END:VEVENT\r\nEND:VCALENDAR\r\n";
    Ok(out)
}

/// Publish one new event atomically. Never change a calendar export or replace another event.
pub fn create(config: &Path, event: &Draft, location: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "Unable to allocate event ID")?;
    let id = format!("{:032x}", u128::from_le_bytes(nonce));
    let rendered = ical(event, location, &id)?;
    let folder = config.join("events");
    crate::private_dir(config)
        .and_then(|_| crate::private_dir(&folder))
        .map_err(|_| "Cannot create local calendar folder")?;
    let folder = folder
        .canonicalize()
        .map_err(|_| "Cannot find calendar folder")?;
    let file = folder.join(format!("{id}.ics"));
    let temp = folder.join(format!("{id}.tmp"));
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|_| "Cannot create local event")?;
    let result = f.write_all(rendered.as_bytes()).and_then(|_| f.sync_all());
    drop(f);
    let result = result.and_then(|_| std::fs::hard_link(&temp, &file));
    let _ = std::fs::remove_file(temp);
    result.map_err(|_| "Local event was not saved")?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }
    const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Folded mee\r\n ting\r\nDTSTART:20260102T094500\r\nDTEND:20260102T103000\r\nDESCRIPTION:Call https://meet.google.com/example\\nOther notes\r\nBEGIN:VALARM\r\nDESCRIPTION:Reminder\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:All day\r\nDTSTART;VALUE=DATE:20260103\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Yesterday\r\nDTSTART:20260101T230000\r\nDTEND:20260102T000000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSTATUS:CANCELLED\r\nDTSTART:20260102T120000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    #[test]
    fn desktop_contact_examples_have_labels_and_relative_birthdays() {
        let clock = NaiveDate::from_ymd_opt(2026, 12, 30)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let data = desktop_demo(&["contacts".into()], clock).unwrap();
        let rows = data["contacts"].as_array().unwrap();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0]["birthday"], "1992-12-30");
        assert_eq!(rows[1]["birthday"], "--01-02");
        assert_eq!(rows[0]["labels"]["phones"], json!(["mobile", "work"]));
        assert_eq!(rows[5]["name"], "Example Hardware Co.");
        let hits = desktop_demo(&["contacts".into(), "0100124".into()], clock).unwrap();
        assert_eq!(hits["contacts"][0]["name"], "Alan Placeholder");
    }

    #[test]
    fn desktop_schedule_rolls_across_midnight_without_changing_cli_fixture() {
        let at = now().date().and_hms_opt(23, 30, 0).unwrap();
        let args = ["schedule".to_owned()];
        let data = desktop_demo(&args, at).unwrap();
        let rows = data["events"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        assert!(rows[0]["start"].as_str().unwrap().ends_with("23:45:00"));
        assert_eq!(rows[1]["all_day"], true);
        assert!(rows[2]["start"].as_str().unwrap().ends_with("01:00:00"));
        let cli: Value = serde_json::from_str(&demo(&args).unwrap()).unwrap();
        assert_eq!(cli["events"].as_array().unwrap().len(), 6);
        assert!(
            cli["events"][1]["start"]
                .as_str()
                .unwrap()
                .ends_with("20:05:00")
        );
    }

    #[test]
    fn meeting_priority_and_same_room() {
        let rows = vec![
            json!({"start":"12:00","end":"13:00","meeting":{"url":"A"},"ongoing":false,"all_day":false}),
            json!({"start":"09:30","end":"11:00","meeting":{"url":"B"},"ongoing":true,"all_day":false}),
            json!({"start":"09:45","end":"11:00","meeting":{"url":"C"},"ongoing":true,"all_day":false}),
            json!({"start":"09:45","end":"10:30","meeting":{"url":"C"},"ongoing":true,"all_day":false}),
        ];
        let chosen = join_choices(rows);
        assert_eq!(chosen.len(), 2);
        assert_eq!(chosen[0]["end"], "10:30");
        assert_eq!(chosen[1]["meeting"]["url"], "B");
    }
    #[test]
    fn appointment_input_and_ranges() {
        let anchor = NaiveDate::from_ymd_opt(2027, 3, 15)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        for (input, title, stamp, length) in [
            (
                "cal lunch with Ana tomorrow 1pm for 1h",
                "lunch with Ana",
                "2027-03-16 13:00:00",
                60,
            ),
            (
                "1:1 with Bob next friday at 3:30pm for 45m",
                "1:1 with Bob",
                "2027-03-19 15:30:00",
                45,
            ),
            (
                "design review tomorrow 14:00-15:30",
                "design review",
                "2027-03-16 14:00:00",
                90,
            ),
            ("pairing 1-2pm", "pairing", "2027-03-15 13:00:00", 60),
            (
                "review 2pm for 1 hour and 30 minutes",
                "review",
                "2027-03-15 14:00:00",
                90,
            ),
            (
                "dentist Dec 18th, 9:30am",
                "dentist",
                "2027-12-18 09:30:00",
                60,
            ),
            (
                "offsite 2027-01-15 all day",
                "offsite",
                "2027-01-15 00:00:00",
                1440,
            ),
            ("trip feb 29 9am", "trip", "2028-02-29 09:00:00", 60),
        ] {
            let event = draft_at(input, anchor).unwrap();
            assert_eq!(event.title, title);
            assert_eq!(event.start.to_string(), stamp);
            assert_eq!((event.end - event.start).num_minutes(), length);
        }
        for text in [
            "",
            "at 3pm",
            "tomorrow 1pm",
            "sync 3pm to 2pm",
            "party feb 30 9am",
            "bad\n9am",
            "meeting 25:00",
        ] {
            assert!(draft_at(text, anchor).is_err(), "{text}");
        }
    }
    #[test]
    fn local_event_roundtrip_preserves_exports() {
        let folder = std::env::temp_dir().join(format!("silex-agenda-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("calendar.ics");
        let orig = "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n";
        std::fs::write(&file, orig).unwrap();
        let title = "打ち合わせ, a; b ".repeat(9);
        let event = draft_at(&format!("{title}2028-02-29 10:30"), now()).unwrap();
        let path = create(&folder, &event, "https://meet.google.com/example").unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .lines()
                .all(|s| s.len() <= 75)
        );
        let data: Value =
            serde_json::from_str(&cli(&["schedule".into(), "2028-02-29".into()], &folder).unwrap())
                .unwrap();
        assert_eq!(data["events"][0]["title"], title.trim());
        assert_eq!(data["events"][0]["meeting"]["provider"], "Google Meet");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), orig);
        assert!(create(&folder, &event, "foo\nEND:VEVENT").is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn day_boundaries_and_status() {
        let result = render(ICS, "schedule", &[], now()).unwrap();
        assert_eq!(result["events"].as_array().unwrap().len(), 2);
        let meeting = &result["events"][0];
        assert_eq!(meeting["title"], "Folded meeting");
        assert_eq!(meeting["ongoing"], true);
        assert_eq!(meeting["meeting"]["provider"], "Google Meet");
        assert_eq!(result["skipped"], 1);
        for (query, n) in [
            ("today", 1),
            ("tomorrow", 1),
            ("2026-01-01", 1),
            ("2026-01-04", 0),
            ("meetings", 1),
            ("absent", 0),
        ] {
            assert_eq!(
                render(ICS, "schedule", &[query], now()).unwrap()["events"]
                    .as_array()
                    .unwrap()
                    .len(),
                n
            );
        }
        assert!(render(ICS, "schedule", &["2026-02-30"], now()).is_err());
    }
    #[test]
    fn meeting_hosts_and_nested_records() {
        assert!(meeting("https://zoom.us.example.org/my/demo").is_none());
        assert!(meeting("http://zoom.us/j/demo").is_none());
        assert_eq!(
            meeting("Join <https://region.zoom.us/j/demo>").unwrap().0,
            "Zoom"
        );
        assert!(cards("BEGIN:VCARD\nFN:Example", "VCARD").is_err());
        let records = cards(
            "BEGIN:VEVENT\nDTSTART:20260101T000000Z\nEND:VEVENT",
            "VEVENT",
        )
        .unwrap();
        assert_eq!(
            stamp(&records[0], "DTSTART").unwrap().0,
            now()
                .date()
                .pred_opt()
                .unwrap()
                .and_time(chrono::NaiveTime::MIN)
                .and_utc()
                .with_timezone(&Local)
                .naive_local()
        );
    }
    #[test]
    fn contacts_groups_and_phone_digits() {
        let v = "BEGIN:VCARD\nVERSION:4.0\nN:Example;Sam;;;\nORG:Example\\, Inc.\nitem1.EMAIL;type=work:sam@example.org\nTEL;VALUE=uri:tel:+1-555-0100\nEND:VCARD\nBEGIN:VCARD\nFN:Test Person\nEND:VCARD";
        let result = render(v, "contacts", &["sAM", "5550100"], now()).unwrap();
        assert_eq!(result["contacts"].as_array().unwrap().len(), 1);
        assert_eq!(result["contacts"][0]["name"], "Sam Example");
        assert_eq!(result["contacts"][0]["organization"], "Example, Inc.");
        assert_eq!(result["contacts"][0]["emails"][0], "sam@example.org");
    }
}
