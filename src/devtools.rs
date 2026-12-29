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
fn decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let mut digit = || char::from(bytes.next()?).to_digit(16).map(|d| d as u8);
            digit()? * 16 + digit()?
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}
fn transform(name: &str, text: &str) -> Option<Row> {
    let (key, value) = match name {
        "url encode" => ("url-encode", pct(text)),
        "url decode" => ("url-decode", decode(text)?),
        "uppercase" => ("uppercase", text.to_uppercase()),
        "lowercase" => ("lowercase", text.to_lowercase()),
        "trim" => ("trim", text.trim().into()),
        "reverse" => ("reverse", text.chars().rev().collect()),
        _ => return None,
    };
    let mut row = simple(value, "");
    row.kind = "transform";
    row.key = format!("transform:copy:{key}");
    Some(row)
}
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
    let mut bits = 0;
    for part in s.split(',') {
        let (base, step) = match part.split_once('/') {
            Some((x, y)) => (
                x,
                y.parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && *n <= max as usize + 1)?,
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
    for _ in 0..(366 * 41) {
        let w = date.weekday().num_days_from_sunday();
        let weekday = week & (1 << w) != 0 || w == 0 && week & 128 != 0;
        let day = days & (1 << date.day()) != 0;
        let matches = if days == 0xffff_fffe || week & 127 == 127 {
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
    let clock = match h.parse::<u32>() {
        Ok(hr) => format!(
            "{}:{padded} {}",
            (hr + 11) % 12 + 1,
            if hr < 12 { "AM" } else { "PM" }
        ),
        Err(_) => format!("{h}:{padded}"),
    };
    Some(match (m, h, d, mon, w) {
        ("*" | "*/1", "*", "*", "*", "*") => "Every minute".into(),
        (step, "*", "*", "*", "*") if step.starts_with("*/") => {
            format!("Every {} minutes", &step[2..])
        }
        ("0", "*/1", "*", "*", "*") => "Every hour".into(),
        ("0", "*", "*", "*", "*") => "Every hour on the hour".into(),
        (_, "*", "*", "*", "*") => format!("Every hour at :{padded}"),
        (_, _, "*", "*", "*") => format!("Every day at {clock}"),
        (_, _, "*", "*", "1-5") => format!("Every weekday at {clock}"),
        (_, _, "*", "*", n) if n.len() == 1 => format!(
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
pub fn row(q: &str) -> Option<Row> {
    let q = q.trim();
    if q.is_empty() || q.len() > 4096 {
        return None;
    }
    if q == "uuid" || q == "uuid v4" {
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
    for verb in [
        "url encode",
        "url decode",
        "uppercase",
        "lowercase",
        "reverse",
        "trim",
    ] {
        if let Some(rest) = q.strip_prefix(verb).and_then(|s| s.strip_prefix(' ')) {
            return transform(verb, rest);
        }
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
