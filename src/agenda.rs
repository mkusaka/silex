//! Read-only, explicit local iCalendar and vCard sources.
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
    if name.is_empty() && emails.is_empty() && phones.is_empty() {
        return None;
    }
    let title = c.get("TITLE");
    let nick = c.get("NICKNAME");
    let fields = [
        &name,
        &organization,
        title,
        nick,
        &emails.join(" "),
        &phones.join(" "),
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
    Some(
        json!({"name":name,"organization":organization,"title":title,"nickname":nick,"phones":phones,"emails":emails}),
    )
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
            "{}\n{}\n{}",
            self.title,
            self.location,
            self.call.as_ref().map_or("", |v| v.0)
        )
        .to_lowercase();
        query.iter().all(|q| fields.contains(q))
    }
    fn value(&self, now: NaiveDateTime) -> Value {
        json!({"title":self.title,"location":self.location,"all_day":self.all_day,
            "start":self.start.to_string(),"end":self.end.to_string(),
            "ongoing":self.start<=now&&now<self.end,
            "meeting":self.call.as_ref().map(|(provider,url)|json!({"provider":provider,"url":url}))})
    }
}

fn render(raw: &str, verb: &str, args: &[&str], now: NaiveDateTime) -> Result<Value, String> {
    if verb == "contacts" {
        let query = terms(&args.join(" "));
        let mut result = cards(raw, "VCARD")?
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
    let cards = cards(raw, "VEVENT")?;
    let mut events = Vec::new();
    let mut skipped = 0;
    for card in &cards {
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
    let mut file = config.join(if verb == "contacts" {
        "contacts.vcf"
    } else {
        "calendar.ics"
    });
    let mut words = Vec::new();
    let mut it = rest.iter();
    while let Some(word) = it.next() {
        if word == "--file" {
            file = it.next().ok_or("expected export path")?.into();
        } else {
            words.push(word.as_str());
        }
    }
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("provide a local export with --file PATH".into());
    }
    let mut text = String::new();
    File::open(file)
        .and_then(|f| f.take(8 * 1024 * 1024 + 1).read_to_string(&mut text))
        .map_err(|_| "cannot read UTF-8 export")?;
    if text.len() > 8 * 1024 * 1024 {
        return Err("export exceeds 8 MiB".into());
    }
    Ok(render(&text, verb, &words, Local::now().naive_local())?.to_string())
}

/// A synthetic dataset that never touches the file system, even with --file in args.
pub fn demo(args: &[String]) -> Result<String, String> {
    let (verb, rest) = args.split_first().ok_or("missing command")?;
    let now = Local::now().naive_local();
    let text=match verb.as_str(){
        "contacts"=>"BEGIN:VCARD\nFN:Alex Example\nORG:Example Studio\nEMAIL:alex@example.org\nTEL:+1-202-555-0100\nEND:VCARD\nBEGIN:VCARD\nFN:Jo Sample\nTITLE:Designer\nEMAIL:jo@example.org\nEND:VCARD".to_owned(),
        "schedule"=>{
            let today=now.date().format("%Y%m%d");
            let tomorrow=now.date().succ_opt().ok_or("date out of range")?.format("%Y%m%d");
            format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Project day\nDTSTART;VALUE=DATE:{today}\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Design review\nLOCATION:Studio\nURL:https://meet.google.com/example\nDTSTART:{tomorrow}T100000\nDTEND:{tomorrow}T103000\nEND:VEVENT\nEND:VCALENDAR")
        },
        _=>return Err("expected schedule or contacts".into())
    };
    let terms = rest.iter().map(String::as_str).collect::<Vec<_>>();
    Ok(render(&text, verb, &terms, now)?.to_string())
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
