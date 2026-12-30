use super::super::Row;
use super::{civil, date_operand, day, detail, iso_date, length, short, weekday};
const MONTH: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAY: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
fn monday(d: i64) -> i64 {
    d - (weekday(d) + 6) % 7
}
fn week(d: i64) -> (i64, i64) {
    let start = monday(d);
    let year = civil(start + 3).0;
    (year, (start - monday(day(year, 1, 4))) / 7 + 1)
}
fn long(d: i64) -> String {
    format!("{}, {}", short(d), civil(d).0)
}
fn word(n: i64, unit: &str) -> String {
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}
fn business(d: i64) -> bool {
    matches!(weekday(d), 1..=5)
}
pub(super) fn shift(mut d: i64, n: i64) -> i64 {
    let mut left = n.abs();
    if left > 0 && business(d) {
        d += n / 5 * 7;
        left %= 5;
    }
    while left > 0 {
        d += n.signum();
        if business(d) {
            left -= 1;
            if left >= 5 {
                d += n.signum() * (left / 5) * 7;
                left %= 5;
            }
        }
    }
    d
}
pub(super) fn named(q: &str, today: i64) -> Option<i64> {
    let (y, m, _) = civil(today);
    let start = monday(today);
    match q {
        "start of week" => return Some(start),
        "end of week" => return Some(start + 6),
        "start of year" => return Some(day(y, 1, 1)),
        "end of year" => return Some(day(y, 12, 31)),
        "start of month" => return Some(day(y, m, 1)),
        "end of month" => return Some(day(y, m, length(y, m))),
        _ => {}
    }
    if q.len() == 7
        && q.as_bytes()[4] == b'-'
        && q.bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || b.is_ascii_digit())
    {
        let y = q[..4].parse().ok()?;
        let m = q[5..].parse().ok()?;
        return (y > 0 && (1..=12).contains(&m)).then(|| day(y, m, 1));
    }
    if let Some((when, name)) = q.split_once(' ')
        && let Some(index) = WEEKDAY
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name) || s[..3].eq_ignore_ascii_case(name))
    {
        let current = start + (index as i64 + 6) % 7;
        return match when {
            "this" => Some(current),
            "next" => Some(current + if current <= today { 7 } else { 0 }),
            "last" => Some(current - if current >= today { 7 } else { 0 }),
            _ => None,
        };
    }
    let (name, y) = match q.rsplit_once(' ') {
        Some((name, n)) if n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()) => {
            (name, n.parse().ok()?)
        }
        _ => (q, y),
    };
    if !(1..=9999).contains(&y) {
        return None;
    }
    let (month, date) = match name.replace(['’', '\''], "").as_str() {
        "christmas" | "christmas day" | "xmas" => (12, 25),
        "christmas eve" => (12, 24),
        "new year" | "new years" | "new years day" => (1, 1),
        "new years eve" | "nye" => (12, 31),
        "halloween" => (10, 31),
        "valentine" | "valentines" | "valentines day" => (2, 14),
        "thanksgiving" | "thanksgiving day" => {
            let first = day(y, 11, 1);
            return Some(first + (4 - weekday(first)).rem_euclid(7) + 21);
        }
        _ => return None,
    };
    Some(day(y, month, date))
}
fn magnitude(u: &str, a: i64, b: i64) -> Option<String> {
    let lo = a.min(b);
    let hi = a.max(b);
    let n = hi - lo;
    let days = word(n, "day");
    let parts = |p: &[(i64, &str)]| {
        p.iter()
            .filter(|(v, _)| *v != 0)
            .map(|(v, u)| word(*v, u))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(match u {
        "day" | "days" => days,
        "hours" | "hour" => word(n * 24, "hour"),
        "minutes" | "minute" => word(n * 1440, "minute"),
        "business day" | "weekday" | "business days" | "weekdays" => word(
            n / 7 * 5 + (1..=n % 7).filter(|i| business(lo + i)).count() as i64,
            "business day",
        ),
        "weeks" | "week" if n > 0 => parts(&[(n / 7, "week"), (n % 7, "day")]),
        "months" | "month" | "years" | "year" if n > 0 => {
            let (y, m, d) = civil(lo);
            let (yy, mm, dd) = civil(hi);
            let count = (yy - y) * 12 + mm - m - i64::from(dd < d);
            let index = y * 12 + m - 1 + count;
            let (cy, cm) = (index / 12, index % 12 + 1);
            let rest = hi - day(cy, cm, d.min(length(cy, cm)));
            let years = if u.starts_with('y') { count / 12 } else { 0 };
            parts(&[
                (years, "year"),
                (count - years * 12, "month"),
                (rest, "day"),
            ])
        }
        "weeks" | "months" | "years" => word(0, u.trim_end_matches('s')),
        _ => return None,
    })
}
pub(super) fn query(q: &str, today: i64) -> Option<Row> {
    if let Some(year) = q
        .strip_prefix("is ")
        .and_then(|s| {
            s.strip_suffix(" a leap year")
                .or_else(|| s.strip_suffix(" leap year"))
        })
        .or_else(|| q.strip_prefix("leap year "))
    {
        let y = year.parse::<i64>().ok()?;
        if !year.bytes().all(|b| b.is_ascii_digit()) || !(1..=9999).contains(&y) {
            return None;
        }
        let leap = length(y, 2) == 29;
        return Some(detail(
            if leap { "Yes" } else { "No" }.into(),
            if leap {
                format!("{y} is a leap year  ·  366 days (Feb 29)")
            } else {
                format!("{y} is not a leap year  ·  365 days")
            },
        ));
    }
    if matches!(
        q,
        "week number" | "current week" | "iso week" | "what week is it"
    ) {
        let (y, w) = week(today);
        let d = monday(today);
        return Some(detail(
            format!("Week {w}"),
            format!(
                "ISO week {w} of {y}  ·  {} → {}",
                iso_date(d),
                iso_date(d + 6)
            ),
        ));
    }
    if let Some(text) = ["week number ", "week of ", "iso week "]
        .into_iter()
        .find_map(|p| q.strip_prefix(p))
    {
        let d = date_operand(text, today)?;
        let (y, w) = week(d);
        return Some(detail(
            format!("Week {w}"),
            format!("{}  ·  ISO week {w} of {y}", long(d)),
        ));
    }
    if let Some(d) = ["day of year", "day of the year"]
        .into_iter()
        .find_map(|prefix| {
            let rest = q.strip_prefix(prefix)?;
            if rest.is_empty() {
                Some(today)
            } else {
                date_operand(rest.strip_prefix(' ')?, today)
            }
        })
    {
        let y = civil(d).0;
        let n = d - day(y, 1, 1) + 1;
        let total = day(y + 1, 1, 1) - day(y, 1, 1);
        return Some(detail(
            format!("Day {n} of {total}"),
            format!(
                "{}  ·  {} remaining in {y}",
                long(d),
                word(total - n, "day")
            ),
        ));
    }
    if let Some(text) = [
        "what day of the week is ",
        "what day of week is ",
        "what day is ",
        "what day was ",
        "what day will ",
        "day of the week ",
        "day of week for ",
        "day of week ",
    ]
    .into_iter()
    .find_map(|p| q.strip_prefix(p))
    {
        let z = date_operand(text.strip_suffix(" be").unwrap_or(text), today)?;
        let (y, m, d) = civil(z);
        return Some(detail(
            WEEKDAY[weekday(z) as usize].into(),
            format!(
                "{} {d}, {y}  ·  Week {}",
                MONTH[(m - 1) as usize],
                week(z).1
            ),
        ));
    }
    if let Some((u, rest)) = q.split_once(" between ") {
        let (a, b) = rest.split_once(" and ")?;
        let a = date_operand(a, today)?;
        let b = date_operand(b, today)?;
        let prefix = if u == "days" {
            String::new()
        } else {
            format!("{}  ·  ", word((b - a).abs(), "day"))
        };
        return Some(detail(
            magnitude(u, a, b)?,
            format!("{prefix}{} → {}", iso_date(a), iso_date(b)),
        ));
    }
    let (unit, expr, forward, post) = if let Some((u, x)) = q.split_once(" until ") {
        (u, x, true, false)
    } else if let Some((u, x)) = q.split_once(" since ") {
        (u, x, false, false)
    } else if let Some((x, u)) = q.rsplit_once(" in ") {
        (u, x, true, true)
    } else {
        return None;
    };
    let mut z = date_operand(expr, today)?;
    if !post
        && ((forward && z < today) || (!forward && z > today))
        && !expr
            .split(|c: char| !c.is_ascii_digit())
            .any(|s| s.len() == 4)
        && !matches!(expr, "today" | "yesterday" | "tomorrow")
        && !["next ", "last ", "this ", "end of ", "start of "]
            .iter()
            .any(|p| expr.starts_with(p))
    {
        let adjacent = civil(today).0 + if forward { 1 } else { -1 };
        z = date_operand(expr, day(adjacent, 1, 1))?;
    }
    let span = magnitude(unit, z, today)?;
    let n = if forward { z - today } else { today - z };
    let sub = format!(
        "{} {}  ·  {}",
        if z >= today { "until" } else { "since" },
        long(z),
        iso_date(z)
    );
    if post {
        return Some(detail(span, sub));
    }
    let days = matches!(unit, "day" | "days");
    let title = if n == 0 && days {
        "Today".into()
    } else if n >= 0 {
        span
    } else if forward {
        format!("{span} ago")
    } else {
        format!("in {span}")
    };
    if days {
        Some(("datetime", title, sub, n.to_string()))
    } else {
        Some(detail(title, format!("{}  ·  {sub}", word(n.abs(), "day"))))
    }
}
