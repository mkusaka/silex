//! Offline inspector. Never dereference URLs or send query text to a service.
use crate::{Action, Row};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use chrono::{DateTime, Datelike, Utc};
use std::net::Ipv4Addr;

fn answer(title: String, subtitle: &str, copy: String) -> Row {
    Row {
        title,
        kind: "convert",
        detail: subtitle.into(),
        key: String::new(),
        action: Action::Copy(copy),
    }
}
fn simple(value: String, subtitle: &str) -> Row {
    answer(value.clone(), subtitle, value)
}
fn pct(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            write!(out, "%{b:02X}").unwrap();
        }
    }
    out
}
mod claims;
pub(crate) fn token_like(q: &str) -> bool {
    let q = q.trim();
    q.starts_with("eyJ") && q.contains('.')
}
mod inspector;
pub use inspector::fields;
mod selection;
fn network(s: &str) -> Option<Row> {
    let (host, n) = s.split_once('/')?;
    let prefix = n.parse::<u32>().ok().filter(|n| *n <= 32)?;
    let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
    let start = u32::from(host.parse::<Ipv4Addr>().ok()?) & mask;
    let end = start | !mask;
    let trim = u32::from(prefix < 31);
    let addr = Ipv4Addr::from;
    let range = format!("{} - {}", addr(start + trim), addr(end - trim));
    let count = u64::from(end - start) + 1 - 2 * u64::from(trim);
    let mut count = count.to_string();
    for i in (1..count.len()).rev().skip(2).step_by(3) {
        count.insert(i, ',');
    }
    Some(answer(
        format!("{range} · {count} hosts"),
        &format!(
            "Mask {} · Net {} · Bcast {}",
            addr(mask),
            addr(start),
            addr(end)
        ),
        range,
    ))
}
fn mask(s: &str, min: u32, max: u32) -> Option<u64> {
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || b"*/,-".contains(&b))
        || (s.contains('*') && s != "*" && !(s.starts_with("*/") && !s.contains(',')))
        || (s.contains('/') && !s.starts_with("*/"))
    {
        return None;
    }
    let mut bits = 0;
    for part in s.split(',') {
        let (base, step) = match part.split_once('/') {
            Some((x, y)) => (
                x,
                y.parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && *n <= max as usize)?,
            ),
            None => (part, 1),
        };
        let (a, b) = if base == "*" {
            (min, max)
        } else if let Some((x, y)) = base.split_once('-') {
            (x.parse().ok()?, y.parse().ok()?)
        } else {
            let n = base.parse().ok()?;
            (n, n)
        };
        if a < min || b > max || b < a {
            return None;
        }
        for i in (a..=b).step_by(step) {
            bits |= 1u64 << i;
        }
    }
    Some(bits)
}
fn cron(s: &str) -> Option<[u64; 5]> {
    if !s.contains('*') {
        return None;
    }
    let mut it = s.split_whitespace();
    let mut result = [0; 5];
    for (i, (a, b)) in [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)]
        .into_iter()
        .enumerate()
    {
        result[i] = mask(it.next()?, a, b)?;
    }
    it.next().is_none().then_some(result)
}
pub fn runs(s: &str, now: DateTime<Utc>) -> Vec<String> {
    let Some([minutes, hours, days, months, week]) = cron(s) else {
        return vec![];
    };
    let mut results = vec![];
    let mut date = now.date_naive();
    let first = now
        .checked_add_signed(chrono::Duration::minutes(1))
        .unwrap_or(now);
    let require_both = s
        .split_whitespace()
        .skip(2)
        .step_by(2)
        .any(|field| field.starts_with('*'));
    while date.year() <= first.year() + 8 {
        let w = date.weekday().num_days_from_sunday();
        let weekday = week & (1 << w) != 0 || w == 0 && week & 128 != 0;
        let day = days & (1 << date.day()) != 0;
        let matches = if require_both {
            weekday && day
        } else {
            weekday || day
        };
        if matches && months & (1 << date.month()) != 0 {
            for h in 0..24 {
                if hours & (1 << h) == 0 {
                    continue;
                }
                for m in 0..60 {
                    if minutes & (1 << m) == 0 {
                        continue;
                    }
                    if let Some(t) = date.and_hms_opt(h, m, 0)
                        && t > now.naive_utc()
                    {
                        results.push(t.format("%Y-%m-%d %H:%M UTC").to_string());
                        if results.len() == 5 {
                            return results;
                        }
                    }
                }
            }
        }
        let Some(next) = date.succ_opt() else {
            break;
        };
        date = next;
    }
    results
}
fn explain(s: &str) -> Option<String> {
    cron(s)?;
    let parts: Vec<_> = s.split_whitespace().collect();
    let [m, h, d, mon, w] = parts[..] else {
        return None;
    };
    let padded = m
        .parse::<u32>()
        .map_or_else(|_| m.to_string(), |n| format!("{n:02}"));
    let clock = match (h.parse::<u32>(), m.parse::<u32>()) {
        (Ok(hr), Ok(_)) => format!(
            "{}:{padded} {}",
            (hr + 11) % 12 + 1,
            if hr < 12 { "AM" } else { "PM" }
        ),
        (Ok(hr), _) => format!("{hr:02}:{padded}"),
        _ => format!("{h}:{padded}"),
    };
    Some(match (m, h, d, mon, w) {
        ("*" | "*/1", "*", "*", "*", "*") => "Every minute".into(),
        (step, "*", "*", "*", "*") if step.starts_with("*/") => {
            format!("Every {} minutes", &step[2..])
        }
        ("0", "*/1", "*", "*", "*") => "Every hour".into(),
        ("0", step, "*", "*", "*") if step.starts_with("*/") => {
            format!("Every {} hours", &step[2..])
        }
        ("0", "*", "*", "*", "*") => "Every hour on the hour".into(),
        (_, "*", "*", "*", "*") => format!("Every hour at :{padded}"),
        (_, _, "*", "*", "*") => format!("Every day at {clock}"),
        (_, _, "*", "*", "1-5") => format!("Every weekday at {clock}"),
        (_, _, "*", "*", "0,6" | "6,0") => format!("Every weekend at {clock}"),
        (_, _, "*", "*", n) if n.parse::<usize>().is_ok() => format!(
            "Every {} at {clock}",
            [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday"
            ][n.parse::<usize>().ok()? % 7]
        ),
        (_, _, "*", "*", days) => format!("At {clock} on days {days}"),
        (_, _, day, "*", "*") => format!("Day {day} of every month at {clock}"),
        _ => format!("At {clock} (dom {d}, mon {mon}, dow {w})"),
    })
}
fn web(q: &str) -> Option<Row> {
    let mut url = url::Url::parse(q).ok()?;
    if !matches!(url.scheme(), "https" | "http")
        || url.query().is_none() && url.fragment().is_none()
        || url.password().is_some()
        || !url.username().is_empty()
    {
        return None;
    }
    let mut removed = false;
    if let Some(query) = url.query() {
        let kept = query
            .split('&')
            .filter(|pair| {
                let k = pair
                    .split('=')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let tracking =
                    k.starts_with("utm_") || matches!(k.as_str(), "fbclid" | "gclid" | "msclkid");
                removed |= tracking;
                !tracking
            })
            .collect::<Vec<_>>()
            .join("&");
        if removed {
            url.set_query((!kept.is_empty()).then_some(&kept));
        }
    }
    Some(simple(
        if removed {
            url.to_string()
        } else {
            q.to_owned()
        },
        if removed {
            "Tracking params stripped · Tab to inspect"
        } else {
            "URL query · Tab to inspect"
        },
    ))
}
/// Used only by the explicit, offline CLI. Never send this result through
/// desktop copy, history, plugins, socket or notification paths.
pub(crate) fn offline_password() -> Result<Row, String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*-_";
    const END: usize = 256 / ALPHABET.len() * ALPHABET.len();
    let mut value = String::with_capacity(20);
    let mut random = [0; 64];
    for _ in 0..16 {
        getrandom::fill(&mut random).map_err(|_| "OS random source unavailable")?;
        for byte in random {
            let n = usize::from(byte);
            if n < END {
                value.push(char::from(ALPHABET[n % ALPHABET.len()]));
                if value.len() == 20 {
                    return Ok(simple(value, "20-char password · press Enter to copy"));
                }
            }
        }
    }
    Err("Insufficient random input".into())
}

pub fn row(q: &str) -> Option<Row> {
    let q = q.trim();
    if q.is_empty() || q.len() > 4096 {
        return None;
    }
    if let Some(row) = claims::preview(q) {
        return Some(row);
    }
    if ["uuid", "uuid4", "guid", "uuid v4"]
        .iter()
        .any(|alias| q.eq_ignore_ascii_case(alias))
    {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        bytes[6] = (bytes[6] & 15) | 64;
        bytes[8] = (bytes[8] & 63) | 128;
        let h = format!("{:032x}", u128::from_be_bytes(bytes));
        return Some(simple(
            format!(
                "{}-{}-{}-{}-{}",
                &h[..8],
                &h[8..12],
                &h[12..16],
                &h[16..20],
                &h[20..]
            ),
            "UUID v4 · press Enter to copy",
        ));
    }
    if q.starts_with(['{', '[']) {
        let json: serde_json::Value = serde_json::from_str(q).ok()?;
        let mut title = String::new();
        let (mut quoted, mut escaped, mut space) = (false, false, false);
        for c in q.chars() {
            if !quoted && c.is_whitespace() {
                space = true;
                continue;
            }
            if space {
                title.push(' ');
                space = false;
            }
            if c == '"' && !escaped {
                quoted = !quoted;
            }
            escaped = c == '\\' && !escaped;
            title.push(c);
        }
        return Some(answer(
            title,
            &format!("{} B · Tab to inspect", q.len()),
            serde_json::to_string_pretty(&json).ok()?,
        ));
    }
    if let Some(row) = selection::transform(q) {
        return Some(row);
    }
    if let Some(text) = q.strip_prefix("b64 ") {
        return Some(simple(STANDARD.encode(text), "Base64 encoded"));
    }
    if let Some(text) = q.strip_prefix("unb64 ") {
        return Some(simple(
            String::from_utf8(
                STANDARD
                    .decode(text)
                    .or_else(|_| STANDARD_NO_PAD.decode(text))
                    .ok()?,
            )
            .ok()?,
            "Base64 decoded",
        ));
    }
    if let Some(text) = q.strip_prefix("url ") {
        return Some(simple(pct(text), "URL percent-encoded"));
    }
    if q.starts_with("http") {
        return web(q);
    }
    network(q).or_else(|| explain(q).map(|s| simple(s, "")))
}
#[test]
fn leap_day_and_weekend() {
    let now = DateTime::parse_from_rfc3339("2025-02-28T00:00:00Z")
        .unwrap()
        .to_utc();
    assert_eq!(runs("0 0 29 2 *", now)[0], "2028-02-29 00:00 UTC");
    assert_eq!(runs("0 9 * * 1-5", now)[1], "2025-03-03 09:00 UTC");
    for invalid in ["* * 0 * *", "*/0 * * * *", "60 0 * * *", "* * * * 8"] {
        assert!(row(invalid).is_none());
    }
}
#[test]
fn offline_transforms() {
    assert_eq!(row("url decode %E6%97%A5").unwrap().title, "日");
    assert_eq!(row("b64 日本").unwrap().title, "5pel5pys");
    assert_eq!(
        row("192.0.2.1/24").unwrap().title,
        "192.0.2.1 - 192.0.2.254 · 254 hosts"
    );
    assert_eq!(
        row("https://example.org/?gclid=t&q=42").unwrap().title,
        "https://example.org/?q=42"
    );
    assert_ne!(row("uuid").unwrap().title, row("uuid").unwrap().title);
}

#[test]
fn cron_uses_syntax_for_day_intersection_and_bounds_sparse_runs() {
    let now = "2025-02-28T00:00:00Z".parse().unwrap();
    assert_eq!(runs("0 0 29 2 *", now).len(), 2);
    assert_eq!(runs("0 9 */2 * 1", now)[0], "2025-03-03 09:00 UTC");
    assert_eq!(runs("0 9 1-31 * 1", now)[0], "2025-02-28 09:00 UTC");
    assert_eq!(explain("0 */4 * * *").unwrap(), "Every 4 hours");
    assert_eq!(explain("15 9 * * 6,0").unwrap(), "Every weekend at 9:15 AM");
    assert_eq!(explain("0,30 9 * * 1,3").unwrap(), "At 09:0,30 on days 1,3");
    for q in ["0 1 2 3 4", "*/60 * * * *", "0 1-5/2 * * *", "0 0 *,2 * *"] {
        assert!(explain(q).is_none());
    }
}
