use super::{DAY, iso, relative};
use chrono::{DateTime, Local, SecondsFormat, Utc};

pub(super) fn parse(q: &str) -> Option<i64> {
    if !q.is_ascii() || !(16..=40).contains(&q.len()) {
        return None;
    }
    iso(&q[..10])?;
    if !matches!(q.as_bytes()[10], b'T' | b't' | b' ') || &q[13..14] != ":" {
        return None;
    }
    let (clock, zone) = q[16..]
        .find(['+', '-', 'Z', 'z'])
        .map_or((q, ""), |i| q.split_at(i + 16));
    let suffix = match zone {
        "" | "Z" | "z" => "Z".to_owned(),
        z if z.starts_with(['+', '-']) => match z.len() {
            3 => format!("{z}:00"),
            5 => format!("{}:{}", &z[..3], &z[3..]),
            6 if &z[3..4] == ":" => z.to_owned(),
            _ => return None,
        },
        _ => return None,
    };
    let time = match clock.len() {
        16 => format!("{clock}:00"),
        19..=29
            if &clock[16..17] == ":"
                && (clock.len() == 19 || clock.len() > 20 && &clock[19..20] == ".") =>
        {
            clock.to_owned()
        }
        _ => return None,
    };
    let dt = DateTime::parse_from_rfc3339(&format!("{time}{suffix}")).ok()?;
    (dt.timestamp_subsec_millis() < 1000).then(|| dt.timestamp_millis())
}
pub(crate) fn fields(q: &str) -> Option<Vec<(String, String)>> {
    let now = Utc::now().timestamp();
    let lower = q.to_ascii_lowercase();
    let dt = if let Some(ms) = parse(q).or_else(|| iso(q).map(|d| d * DAY * 1000)) {
        DateTime::from_timestamp_millis(ms)?
    } else if matches!(lower.as_str(), "epoch" | "unix" | "timestamp") {
        DateTime::from_timestamp_secs(now)?
    } else {
        let (_, _, _, copy) = super::timestamp(&lower, now, 0)?;
        DateTime::parse_from_rfc3339(&copy).ok()?.to_utc()
    };
    let precision = if dt.timestamp_subsec_millis() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Millis
    };
    Some(vec![
        (
            "Local".into(),
            dt.with_timezone(&Local)
                .format("%A, %B %-d, %Y %H:%M:%S %:z")
                .to_string(),
        ),
        ("UTC ISO-8601".into(), dt.to_rfc3339_opts(precision, true)),
        ("Relative".into(), relative(dt.timestamp() - now)),
        ("Epoch Seconds".into(), dt.timestamp().to_string()),
        (
            "Epoch Milliseconds".into(),
            dt.timestamp_millis().to_string(),
        ),
    ])
}
#[test]
fn iso_timestamp_preserves_precision_and_offsets() {
    for q in [
        "1970-01-01T00:00:00.123456789Z",
        "1970-01-01 09:00:00.123+09",
        "1969-12-31t20:30:00.123-0330",
    ] {
        assert_eq!(parse(q), Some(123));
        assert_eq!(fields(q).unwrap()[4].1, "123");
    }
    assert_eq!(fields("1969-12-31T23:59:59.5Z").unwrap()[3].1, "-1");
    for q in [
        "2024-02-30T12:00",
        "2024-01-01T00:00.5Z",
        "2024-01-01T23:59+24",
        "2024-01-01T12:00:59.1234567890Z",
        "2024-01-01T12:00:あ",
    ] {
        assert!(parse(q).is_none());
    }
}
