//! Deterministic civil date and time queries. Days are counted from the Unix epoch.
#[path = "calendar.rs"]
mod calendar;
#[path = "instant.rs"]
mod instant;
pub(super) use instant::fields as inspect;
const DAY: i64 = 86400;
const HOUR: i64 = 3600;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEK: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
fn length(y: i64, m: i64) -> i64 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 31,
    }
}
// Count complete Gregorian years before January 1 of the given year.
fn year_start(y: i64) -> i64 {
    let n = y - 1;
    n * 365 + n.div_euclid(4) - n.div_euclid(100) + n.div_euclid(400) - 719162
}
fn day(y: i64, m: i64, d: i64) -> i64 {
    year_start(y) + (1..m).map(|v| length(y, v)).sum::<i64>() + d - 1
}
fn civil(day: i64) -> (i64, i64, i64) {
    let mut year = 1970 + (day * 400).div_euclid(146097);
    while day < year_start(year) {
        year -= 1
    }
    while day >= year_start(year + 1) {
        year += 1
    }
    let mut n = day - year_start(year);
    let mut m = 1;
    while n >= length(year, m) {
        n -= length(year, m);
        m += 1
    }
    (year, m, n + 1)
}
fn weekday(d: i64) -> i64 {
    (d + 4).rem_euclid(7)
}
fn short(d: i64) -> String {
    let (_, m, n) = civil(d);
    format!(
        "{} {} {n}",
        WEEK[weekday(d) as usize],
        MONTHS[(m - 1) as usize]
    )
}
fn clock(t: i64) -> String {
    let h = t.rem_euclid(DAY) / HOUR;
    let min = t.rem_euclid(HOUR) / 60;
    format!(
        "{}:{min:02} {}",
        (h + 11) % 12 + 1,
        if h < 12 { "AM" } else { "PM" }
    )
}
#[derive(Clone, Copy)]
enum Rule {
    Fixed,
    Us,
    Eu,
    Israel,
    Egypt,
    Au,
    Nz,
}
type Zone = (&'static str, i64, Rule);
fn zone(name: &str) -> Option<Zone> {
    Some(match name {
        "utc" | "z" | "zulu" => ("UTC", 0, Rule::Fixed),
        "gmt" => ("GMT", 0, Rule::Fixed),
        "hawaii" | "honolulu" => ("Hawaii", -36000, Rule::Fixed),
        "hst" => ("HST", -36000, Rule::Fixed),
        "alaska" | "anchorage" => ("Alaska", -32400, Rule::Us),
        "akst" => ("AKST", -32400, Rule::Fixed),
        "akdt" => ("AKDT", -28800, Rule::Fixed),
        "pst" => ("PST", -28800, Rule::Fixed),
        "pdt" => ("PDT", -25200, Rule::Fixed),
        "pt" | "pacific" => ("Pacific Time", -28800, Rule::Us),
        "sf" | "san francisco" => ("San Francisco", -28800, Rule::Us),
        "la" | "los angeles" => ("Los Angeles", -28800, Rule::Us),
        "california" | "ca" => ("California", -28800, Rule::Us),
        "san diego" => ("San Diego", -28800, Rule::Us),
        "portland" | "oregon" => ("Portland", -28800, Rule::Us),
        "seattle" | "washington" => ("Seattle", -28800, Rule::Us),
        "las vegas" | "vegas" => ("Las Vegas", -28800, Rule::Us),
        "vancouver" => ("Vancouver", -25200, Rule::Fixed),
        "mst" => ("MST", -25200, Rule::Fixed),
        "mdt" => ("MDT", -21600, Rule::Fixed),
        "mt" | "mountain" => ("Mountain Time", -25200, Rule::Us),
        "denver" | "colorado" => ("Denver", -25200, Rule::Us),
        "salt lake city" | "utah" => ("Salt Lake City", -25200, Rule::Us),
        "calgary" => ("Calgary", -21600, Rule::Fixed),
        "phoenix" | "arizona" => ("Phoenix", -25200, Rule::Fixed),
        "cst" => ("CST", -21600, Rule::Fixed),
        "cdt" => ("CDT", -18000, Rule::Fixed),
        "ct" | "central" => ("Central Time", -21600, Rule::Us),
        "chicago" => ("Chicago", -21600, Rule::Us),
        "austin" | "texas" => ("Austin", -21600, Rule::Us),
        "dallas" => ("Dallas", -21600, Rule::Us),
        "houston" => ("Houston", -21600, Rule::Us),
        "mexico" | "mexico city" => ("Mexico City", -21600, Rule::Fixed),
        "costa rica" => ("Costa Rica", -21600, Rule::Fixed),
        "est" => ("EST", -18000, Rule::Fixed),
        "edt" => ("EDT", -14400, Rule::Fixed),
        "et" | "eastern" => ("Eastern Time", -18000, Rule::Us),
        "nyc" | "ny" | "new york" => ("New York", -18000, Rule::Us),
        "boston" => ("Boston", -18000, Rule::Us),
        "miami" | "florida" => ("Miami", -18000, Rule::Us),
        "atlanta" | "georgia" => ("Atlanta", -18000, Rule::Us),
        "dc" | "washington dc" => ("Washington, DC", -18000, Rule::Us),
        "philadelphia" | "philly" => ("Philadelphia", -18000, Rule::Us),
        "detroit" => ("Detroit", -18000, Rule::Us),
        "toronto" => ("Toronto", -18000, Rule::Us),
        "montreal" => ("Montreal", -18000, Rule::Us),
        "ottawa" => ("Ottawa", -18000, Rule::Us),
        "colombia" | "bogota" => ("Colombia", -18000, Rule::Fixed),
        "peru" | "lima" => ("Peru", -18000, Rule::Fixed),
        "puerto rico" => ("Puerto Rico", -14400, Rule::Fixed),
        "brazil" | "sao paulo" | "rio" => ("Brazil", -10800, Rule::Fixed),
        "argentina" | "buenos aires" => ("Argentina", -10800, Rule::Fixed),
        "iceland" | "reykjavik" => ("Iceland", 0, Rule::Fixed),
        "london" | "uk" | "united kingdom" | "britain" | "england" | "scotland" => {
            ("London", 0, Rule::Eu)
        }
        "dublin" | "ireland" => ("Dublin", 0, Rule::Eu),
        "portugal" | "lisbon" => ("Portugal", 0, Rule::Eu),
        "bst" => ("BST", 3600, Rule::Fixed),
        "wet" => ("WET", 0, Rule::Fixed),
        "west" => ("WEST", 3600, Rule::Fixed),
        "cet" => ("CET", 3600, Rule::Fixed),
        "cest" => ("CEST", 7200, Rule::Fixed),
        "italy" => ("Italy", 3600, Rule::Eu),
        "rome" => ("Rome", 3600, Rule::Eu),
        "milan" => ("Milan", 3600, Rule::Eu),
        "venice" => ("Venice", 3600, Rule::Eu),
        "florence" => ("Florence", 3600, Rule::Eu),
        "naples" => ("Naples", 3600, Rule::Eu),
        "france" => ("France", 3600, Rule::Eu),
        "paris" => ("Paris", 3600, Rule::Eu),
        "germany" => ("Germany", 3600, Rule::Eu),
        "berlin" => ("Berlin", 3600, Rule::Eu),
        "munich" => ("Munich", 3600, Rule::Eu),
        "frankfurt" => ("Frankfurt", 3600, Rule::Eu),
        "spain" => ("Spain", 3600, Rule::Eu),
        "madrid" => ("Madrid", 3600, Rule::Eu),
        "barcelona" => ("Barcelona", 3600, Rule::Eu),
        "netherlands" | "holland" => ("Netherlands", 3600, Rule::Eu),
        "amsterdam" => ("Amsterdam", 3600, Rule::Eu),
        "switzerland" => ("Switzerland", 3600, Rule::Eu),
        "zurich" => ("Zurich", 3600, Rule::Eu),
        "geneva" => ("Geneva", 3600, Rule::Eu),
        "austria" | "vienna" => ("Austria", 3600, Rule::Eu),
        "belgium" | "brussels" => ("Belgium", 3600, Rule::Eu),
        "sweden" => ("Sweden", 3600, Rule::Eu),
        "stockholm" => ("Stockholm", 3600, Rule::Eu),
        "norway" | "oslo" => ("Norway", 3600, Rule::Eu),
        "denmark" | "copenhagen" => ("Denmark", 3600, Rule::Eu),
        "poland" | "warsaw" => ("Poland", 3600, Rule::Eu),
        "czechia" | "czech republic" | "prague" => ("Prague", 3600, Rule::Eu),
        "hungary" | "budapest" => ("Hungary", 3600, Rule::Eu),
        "croatia" | "zagreb" => ("Croatia", 3600, Rule::Eu),
        "nigeria" | "lagos" => ("Nigeria", 3600, Rule::Fixed),
        "morocco" | "casablanca" => ("Morocco", 0, Rule::Fixed),
        "eet" => ("EET", 7200, Rule::Fixed),
        "eest" => ("EEST", 10800, Rule::Fixed),
        "finland" | "helsinki" => ("Finland", 7200, Rule::Eu),
        "greece" | "athens" => ("Greece", 7200, Rule::Eu),
        "romania" | "bucharest" => ("Romania", 7200, Rule::Eu),
        "bulgaria" | "sofia" => ("Bulgaria", 7200, Rule::Eu),
        "ukraine" | "kyiv" => ("Ukraine", 7200, Rule::Eu),
        "israel" | "tel aviv" | "jerusalem" => ("Israel", 7200, Rule::Israel),
        "south africa" | "johannesburg" | "cape town" => ("South Africa", 7200, Rule::Fixed),
        "egypt" | "cairo" | "africa/cairo" => ("Egypt", 7200, Rule::Egypt),
        "turkey" | "istanbul" => ("Turkey", 10800, Rule::Fixed),
        "saudi" | "saudi arabia" | "riyadh" => ("Saudi Arabia", 10800, Rule::Fixed),
        "qatar" | "doha" => ("Qatar", 10800, Rule::Fixed),
        "kenya" | "nairobi" => ("Kenya", 10800, Rule::Fixed),
        "moscow" => ("Moscow", 10800, Rule::Fixed),
        "dubai" | "uae" | "abu dhabi" => ("Dubai", 14400, Rule::Fixed),
        "gst" => ("GST", 14400, Rule::Fixed),
        "pakistan" | "karachi" => ("Pakistan", 18000, Rule::Fixed),
        "india" => ("India", 19800, Rule::Fixed),
        "ist" => ("IST", 19800, Rule::Fixed),
        "mumbai" => ("Mumbai", 19800, Rule::Fixed),
        "bangalore" | "bengaluru" => ("Bangalore", 19800, Rule::Fixed),
        "delhi" | "new delhi" => ("Delhi", 19800, Rule::Fixed),
        "sri lanka" | "colombo" => ("Sri Lanka", 19800, Rule::Fixed),
        "nepal" | "kathmandu" => ("Nepal", 20700, Rule::Fixed),
        "bangladesh" | "dhaka" => ("Bangladesh", 21600, Rule::Fixed),
        "thailand" | "bangkok" => ("Thailand", 25200, Rule::Fixed),
        "vietnam" | "hanoi" | "ho chi minh" => ("Vietnam", 25200, Rule::Fixed),
        "indonesia" | "jakarta" => ("Jakarta", 25200, Rule::Fixed),
        "bali" => ("Bali", 28800, Rule::Fixed),
        "singapore" => ("Singapore", 28800, Rule::Fixed),
        "sgt" => ("SGT", 28800, Rule::Fixed),
        "malaysia" | "kuala lumpur" => ("Malaysia", 28800, Rule::Fixed),
        "philippines" | "manila" => ("Philippines", 28800, Rule::Fixed),
        "taiwan" | "taipei" => ("Taiwan", 28800, Rule::Fixed),
        "hk" | "hong kong" => ("Hong Kong", 28800, Rule::Fixed),
        "china" => ("China", 28800, Rule::Fixed),
        "beijing" => ("Beijing", 28800, Rule::Fixed),
        "shanghai" => ("Shanghai", 28800, Rule::Fixed),
        "shenzhen" => ("Shenzhen", 28800, Rule::Fixed),
        "perth" => ("Perth", 28800, Rule::Fixed),
        "japan" => ("Japan", 32400, Rule::Fixed),
        "tokyo" => ("Tokyo", 32400, Rule::Fixed),
        "osaka" => ("Osaka", 32400, Rule::Fixed),
        "kyoto" => ("Kyoto", 32400, Rule::Fixed),
        "jst" => ("JST", 32400, Rule::Fixed),
        "korea" | "south korea" => ("South Korea", 32400, Rule::Fixed),
        "seoul" => ("Seoul", 32400, Rule::Fixed),
        "kst" => ("KST", 32400, Rule::Fixed),
        "adelaide" => ("Adelaide", 34200, Rule::Au),
        "brisbane" => ("Brisbane", 36000, Rule::Fixed),
        "australia" | "sydney" => ("Sydney", 36000, Rule::Au),
        "melbourne" => ("Melbourne", 36000, Rule::Au),
        "aest" => ("AEST", 36000, Rule::Fixed),
        "aedt" => ("AEDT", 39600, Rule::Fixed),
        "new zealand" | "nz" | "auckland" | "wellington" => ("New Zealand", 43200, Rule::Nz),
        "nzst" => ("NZST", 43200, Rule::Fixed),
        "nzdt" => ("NZDT", 46800, Rule::Fixed),
        _ => return None,
    })
}
fn offset((_, base, rule): Zone, t: i64) -> i64 {
    if matches!(rule, Rule::Fixed) {
        return base;
    }
    let y = civil((t + base).div_euclid(DAY)).0;
    let first_sun = |m| {
        let d = day(y, m, 1);
        d + (-weekday(d)).rem_euclid(7)
    };
    let last = |m, w: i64| {
        let d = day(y, m, length(y, m));
        d - (weekday(d) - w).rem_euclid(7)
    };
    let summer = match rule {
        Rule::Fixed => false,
        Rule::Us => ((first_sun(3) + 7) * DAY + 2 * HOUR - base..first_sun(11) * DAY + HOUR - base)
            .contains(&t),
        Rule::Eu => (last(3, 0) * DAY + HOUR..last(10, 0) * DAY + HOUR).contains(&t),
        Rule::Israel => {
            ((last(3, 0) - 2) * DAY + 2 * HOUR - base..last(10, 0) * DAY + HOUR - base).contains(&t)
        }
        Rule::Egypt => {
            y >= 2023
                && (last(4, 5) * DAY - base..(last(10, 4) + 1) * DAY - HOUR - base).contains(&t)
        }
        Rule::Au | Rule::Nz => {
            let start = if matches!(rule, Rule::Au) {
                first_sun(10)
            } else {
                last(9, 0)
            };
            t < first_sun(4) * DAY + 2 * HOUR - base || t >= start * DAY + 2 * HOUR - base
        }
    };
    base + if summer { HOUR } else { 0 }
}
fn parse_clock(s: &str) -> Option<(i64, &str)> {
    let i = s.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&i) {
        return None;
    }
    let mut h = s[..i].parse::<i64>().ok()?;
    let mut rest = &s[i..];
    let colon = rest.starts_with(':');
    let mut minute = 0;
    if let Some(r) = rest.strip_prefix(':') {
        let mm = r.get(..2)?;
        if !mm.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        minute = mm.parse::<i64>().ok()?;
        if minute > 59 {
            return None;
        }
        rest = &r[2..];
    }
    rest = rest.trim_start();
    if rest.starts_with("am") || rest.starts_with("pm") {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if rest.starts_with('p') { 12 } else { 0 };
        rest = rest[2..].trim_start();
    } else if !colon {
        return None;
    }
    if h > 23 {
        return None;
    }
    Some((h * HOUR + minute * 60, rest))
}
fn duration(delta: i64) -> String {
    let h = delta.abs() / HOUR;
    let m = delta.abs() % HOUR / 60;
    if m == 0 {
        format!("{h}h")
    } else if h == 0 {
        format!("{m}m")
    } else {
        format!("{h}h {m}m")
    }
}
fn iso_date(d: i64) -> String {
    let (y, m, n) = civil(d);
    format!("{y:04}-{m:02}-{n:02}")
}
fn utc_title(t: i64) -> String {
    format!(
        "{} {:02}:{:02}:{:02} UTC",
        iso_date(t.div_euclid(DAY)),
        t.rem_euclid(DAY) / HOUR,
        t.rem_euclid(HOUR) / 60,
        t.rem_euclid(60)
    )
}
fn relative(delta: i64) -> String {
    let n = delta.abs();
    let part = if n < 60 {
        return "just now".into();
    } else if n < HOUR {
        format!("{}m", n / 60)
    } else if n < DAY {
        format!("{}h", n / HOUR)
    } else if n < 365 * DAY {
        format!("{}d", n / DAY)
    } else {
        format!("{}y", n / (DAY * 365))
    };
    if delta > 0 {
        format!("in {part}")
    } else {
        format!("{part} ago")
    }
}
fn detail(title: String, subtitle: String) -> super::Row {
    ("datetime", title.clone(), subtitle, title)
}
fn zones(q: &str, now: i64, local: Option<i64>) -> Option<super::Row> {
    let place = [
        "time in ",
        "now in ",
        "current time in ",
        "what time is it in ",
        "what time in ",
    ]
    .into_iter()
    .find_map(|p| q.strip_prefix(p))
    .or_else(|| q.strip_suffix(" time"));
    if let Some(place) = place {
        let z = zone(place)?;
        let off = offset(z, now);
        let t = now + off;
        let d = t.div_euclid(DAY);
        let gap = off - local?;
        let rel = if gap == 0 {
            "same as local".into()
        } else {
            format!(
                "{} {}",
                duration(gap),
                if gap > 0 { "ahead" } else { "behind" }
            )
        };
        let min = off.abs() % HOUR / 60;
        let extra = if min > 0 {
            format!(":{min:02}")
        } else {
            String::new()
        };
        let label = format!(
            "UTC{}{}{extra}",
            if off < 0 { "-" } else { "+" },
            off.abs() / HOUR
        );
        return Some((
            "datetime",
            format!("{}  ·  {}", clock(t), short(d)),
            format!("{} ({label})  ·  {rel}", z.0),
            format!("{}, {}, {}", clock(t), short(d), civil(d).0),
        ));
    }
    let (tod, tail) = parse_clock(q)?;
    let (from, to) = [" in ", " to ", " as ", "->", "→"]
        .into_iter()
        .find_map(|sep| tail.split_once(sep))
        .or_else(|| {
            ["in ", "to ", "as "]
                .into_iter()
                .find_map(|p| tail.strip_prefix(p).map(|s| ("", s)))
        })?;
    let src = if from.trim().is_empty() {
        ("Local", local?, Rule::Fixed)
    } else {
        zone(from.trim())?
    };
    let dst = zone(to.trim())?;
    let guess = offset(src, now);
    let d = (now + guess).div_euclid(DAY);
    let wall = d * DAY + tod;
    let instant = wall - offset(src, wall - guess);
    let target = instant + offset(dst, instant);
    let shift = target.div_euclid(DAY) - d;
    let mark = if shift == 0 {
        String::new()
    } else {
        format!(" {shift:+}d")
    };
    let delta = target - wall;
    let sign = if delta < 0 { "-" } else { "+" };
    Some(detail(
        format!("{} {}{mark}", clock(target), dst.0),
        format!(
            "{} {}  →  {} ({sign}{})",
            clock(tod),
            src.0,
            dst.0,
            duration(delta)
        ),
    ))
}
fn timestamp(q: &str, now: i64, local: i64) -> Option<super::Row> {
    if matches!(q, "epoch" | "unix" | "timestamp") {
        return Some(detail(
            now.to_string(),
            format!("{}  ·  Unix timestamp", utc_title(now)),
        ));
    }
    let s = ["ts ", "epoch ", "timestamp ", "unix "]
        .into_iter()
        .find_map(|prefix| q.strip_prefix(prefix))
        .or_else(|| matches!(q.len(), 10 | 13).then_some(q))?;
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.len() > 13 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = s.parse::<i64>().ok()?;
    if s == q
        && !(1_000_000_000..=4_102_444_800).contains(&n)
        && !(1_000_000_000_000..=4_102_444_800_000).contains(&n)
    {
        return None;
    }
    let millis = if digits.len() == 13 { n } else { n * 1000 };
    timestamp_answer(millis, now, local)
}
fn timestamp_answer(millis: i64, now: i64, local: i64) -> Option<super::Row> {
    let t = millis.div_euclid(1000) + local;
    let d = t.div_euclid(DAY);
    let year = civil(d).0;
    if !(1..=9999).contains(&year) {
        return None;
    }
    let title = format!(
        "{}, {year} {:02}:{:02}:{:02}",
        short(d),
        t.rem_euclid(DAY) / HOUR,
        t.rem_euclid(HOUR) / 60,
        t.rem_euclid(60)
    );
    let utc = utc_title(t - local);
    let ms = millis.rem_euclid(1000);
    let extra = if ms == 0 {
        String::new()
    } else {
        format!(".{ms:03}")
    };
    let copy = format!("{}{extra}Z", utc.trim_end_matches(" UTC").replace(' ', "T"));
    Some((
        "datetime",
        title,
        format!("{utc}  ·  {}", relative(t - local - now)),
        copy,
    ))
}
fn iso(text: &str) -> Option<i64> {
    if text.len() != 10
        || !text.is_ascii()
        || text.as_bytes()[4] != b'-'
        || text.as_bytes()[7] != b'-'
    {
        return None;
    }
    let y = text[..4].parse::<i64>().ok()?;
    let m = text[5..7].parse::<i64>().ok()?;
    let d = text[8..].parse::<i64>().ok()?;
    (y > 0 && (1..=12).contains(&m) && (1..=length(y, m)).contains(&d)).then(|| day(y, m, d))
}
fn date_operand(text: &str, today: i64) -> Option<i64> {
    let text = text.trim();
    if let Some(value) = iso(text) {
        return Some(value);
    }
    if let Some(d) = calendar::named(text, today) {
        return Some(d);
    }
    let year = civil(today).0;
    match text {
        "today" => return Some(today),
        "tomorrow" => return Some(today + 1),
        "yesterday" => return Some(today - 1),
        "christmas" | "christmas day" => return Some(day(year, 12, 25)),
        _ => {}
    }
    const FULL: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let month = |s: &str| {
        FULL.iter()
            .position(|name| *name == s || &name[..3] == s)
            .map(|n| n as i64 + 1)
    };
    let integer = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<i64>().ok())
            .flatten()
    };
    let words: Vec<_> = text.split_whitespace().take(4).collect();
    let (month, number, year) = match words.as_slice() {
        [m, y] if y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()) && month(m).is_some() => {
            (month(m)?, "1", integer(y)?)
        }
        [a, b] | [a, b, _] => {
            let y = if words.len() == 3 {
                if words[2].len() != 4 {
                    return None;
                }
                integer(words[2])?
            } else {
                year
            };
            if let Some(m) = month(a) {
                (m, *b, y)
            } else {
                (month(b)?, *a, y)
            }
        }
        _ => return None,
    };
    let number = number.strip_suffix(',').unwrap_or(number);
    let n = number.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let d = integer(n)?;
    if !matches!(&number[n.len()..], "" | "st" | "nd" | "rd" | "th")
        || !(1..=9999).contains(&year)
        || !(1..=length(year, month)).contains(&d)
    {
        return None;
    }
    Some(day(year, month, d))
}

fn difference(a: i64, b: i64) -> super::Row {
    if a == b {
        return detail("0 days".into(), format!("Same day  ·  {}", iso_date(a)));
    }
    let (lo, hi, sign) = if a < b { (a, b, "-") } else { (b, a, "") };
    let (y, m, d) = civil(lo);
    let (yy, mm, dd) = civil(hi);
    let months = (yy - y) * 12 + mm - m - i64::from(dd < d);
    let index = y * 12 + m - 1 + months;
    let anchor_year = index.div_euclid(12);
    let anchor_month = index.rem_euclid(12) + 1;
    let anchor = day(
        anchor_year,
        anchor_month,
        d.min(length(anchor_year, anchor_month)),
    );
    let parts = |units: &[(i64, &str)]| {
        units
            .iter()
            .filter(|(n, _)| *n != 0)
            .map(|(n, u)| format!("{n} {u}{}", if *n == 1 { "" } else { "s" }))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let span = parts(&[
        (months / 12, "year"),
        (months % 12, "month"),
        (hi - anchor, "day"),
    ]);
    let days = hi - lo;
    let mut sub = format!("{sign}{}", parts(&[(days, "day")]));
    if days >= 7 {
        sub.push_str("  ·  ");
        sub.push_str(&parts(&[(days / 7, "week"), (days % 7, "day")]));
    }
    sub.push_str(&format!("  ·  {} → {}", iso_date(b), iso_date(a)));
    detail(format!("{sign}{span}"), sub)
}

fn dates(q: &str, now: i64) -> Option<super::Row> {
    let today = now.div_euclid(DAY);
    // A hyphen inside an ISO date cannot separate two complete operands.
    for (offset, _) in q.match_indices('-').take(5) {
        if let Some(a) = date_operand(&q[..offset], today)
            && let Some(b) = date_operand(&q[offset + 1..], today)
        {
            return Some(difference(a, b));
        }
    }
    let absolute = (q != "today").then(|| date_operand(q, today)).flatten();
    if let Some(answer) = calendar::query(q, today) {
        return Some(answer);
    }
    let mut label = q.to_owned();
    let mut timed = false;
    let mut time = now.rem_euclid(DAY);
    let d = if let Some(n) = absolute {
        n
    } else {
        let (anchor, tail) = if let Some(s) = q.strip_prefix("today") {
            (today, s)
        } else if let Some(s) = q.strip_prefix("now") {
            timed = true;
            (today, s)
        } else if let Some(s) = q.strip_prefix("in ") {
            (today, s)
        } else if let Some((n, base)) = q.split_once(" from ") {
            (
                if base == "now" {
                    today
                } else {
                    date_operand(base, today)?
                },
                n,
            )
        } else if let Some(s) = q.strip_suffix(" ago") {
            (today, s)
        } else {
            q.match_indices(['+', '-'])
                .take(6)
                .filter(|(i, _)| *i != 7 || !q.as_bytes().get(4).is_some_and(|b| *b == b'-'))
                .find_map(|(i, _)| Some((date_operand(&q[..i], today)?, &q[i..])))?
        };
        let tail = tail.trim();
        let sign = if tail.starts_with('-') || q.ends_with(" ago") {
            -1
        } else {
            1
        };
        let tail = tail.strip_prefix(['+', '-']).unwrap_or(tail).trim();
        let k = tail.bytes().take_while(u8::is_ascii_digit).count();
        let n = tail[..k].parse::<u32>().ok()? as i64 * sign;
        if n.abs() > 10_000_000 {
            return None;
        }
        let unit = tail[k..].trim();
        if q.starts_with("today") || q.starts_with("now") {
            let base = if timed { "now" } else { "today" };
            let name = match unit {
                "d" | "day" | "days" => "day",
                "w" | "wk" | "week" | "weeks" => "week",
                "min" | "minute" | "minutes" => "minute",
                "h" | "hour" | "hours" => "hour",
                "business day" | "business days" | "weekdays" | "weekday" => "business day",
                "mo" | "month" | "months" => "month",
                "y" | "year" | "years" => "year",
                _ => return None,
            };
            label = format!(
                "{base} {} {} {name}{}",
                if sign < 0 { "-" } else { "+" },
                n.abs(),
                if n.abs() == 1 { "" } else { "s" }
            );
        }
        match unit {
            "business day" | "business days" | "weekdays" | "weekday" => calendar::shift(anchor, n),
            "d" | "day" | "days" => anchor + n,
            "w" | "wk" | "week" | "weeks" => anchor + n * 7,
            "mo" | "month" | "months" | "y" | "year" | "years" => {
                let (y, m, d) = civil(anchor);
                let index = y * 12 + m - 1
                    + n * if tail[k..].trim().starts_with('y') {
                        12
                    } else {
                        1
                    };
                let y = index.div_euclid(12);
                let m = index.rem_euclid(12) + 1;
                day(y, m, d.min(length(y, m)))
            }
            "h" | "hour" | "hours" | "min" | "minute" | "minutes" => {
                if q.starts_with("today") {
                    return None;
                }
                timed = true;
                time += n * if tail[k..].trim().starts_with('h') {
                    HOUR
                } else {
                    60
                };
                anchor + time.div_euclid(DAY)
            }
            _ => return None,
        }
    };
    let y = civil(d).0;
    if !(1..=9999).contains(&y) {
        return None;
    }
    let suffix = if timed {
        format!(" {}", clock(time))
    } else {
        String::new()
    };
    let title = format!("{}, {y}{suffix}", short(d));
    let date = iso_date(d);
    if absolute.is_some() {
        let delta = d - today;
        let desc = match delta {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            -1 => "Yesterday".into(),
            n if n < 0 => format!("{} days ago", -n),
            n => format!("in {n} days"),
        };
        return Some(detail(title, format!("{date}  ·  {desc}")));
    }
    let copy = if timed {
        format!(
            "{date} {:02}:{:02}",
            time.rem_euclid(DAY) / HOUR,
            time.rem_euclid(HOUR) / 60
        )
    } else {
        date
    };
    Some(("datetime", title, format!("{label}  ·  {copy}"), copy))
}
pub(super) fn row(q: &str) -> Option<super::Row> {
    let local = chrono::Local::now();
    let now = local.timestamp();
    if let Some(ms) = instant::parse(q) {
        let at = chrono::DateTime::from_timestamp_millis(ms)?;
        return timestamp_answer(
            ms,
            now,
            i64::from(at.with_timezone(&chrono::Local).offset().local_minus_utc()),
        );
    }
    let mut off = local.offset().local_minus_utc() as i64;
    if let Some(digits) = q
        .split_ascii_whitespace()
        .next_back()
        .filter(|s| matches!(s.len(), 10 | 13) || q.starts_with("ts ") || q.starts_with("epoch "))
        && let Ok(n) = digits.parse::<i64>()
        && let Some(dt) = chrono::DateTime::from_timestamp(
            if digits.len() == 13 {
                n.div_euclid(1000)
            } else {
                n
            },
            0,
        )
    {
        off = dt.with_timezone(&chrono::Local).offset().local_minus_utc() as i64;
    }
    evaluate(q, now, Some(off))
}
#[cfg(test)]
fn answer_at(q: &str, now: i64, local: Option<i64>) -> Option<String> {
    evaluate(q, now, local).map(|x| x.1)
}
fn evaluate(q: &str, now: i64, local: Option<i64>) -> Option<super::Row> {
    if !(-62135596800..=253402300799).contains(&now)
        || local.is_some_and(|x| !(-86400..=86400).contains(&x))
    {
        return None;
    }
    let s = q
        .trim_end_matches('?')
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let off = local.unwrap_or(0);
    timestamp(&s, now, off)
        .or_else(|| zones(&s, now, local))
        .or_else(|| dates(&s, now + off))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_difference_preserves_direction_and_partial_months() {
        let now = day(2026, 12, 7) * DAY;
        let positive = evaluate("today - nov 2024", now, Some(0)).unwrap();
        assert_eq!(positive.1, "2 years, 1 month, 6 days");
        assert_eq!(
            positive.2,
            "766 days  ·  109 weeks, 3 days  ·  2024-11-01 → 2026-12-07"
        );
        assert_eq!(positive.1, positive.3);
        for (query, expected) in [
            ("November 2024 - today", "-2 years, 1 month, 6 days"),
            ("christmas-today", "18 days"),
            ("2024-01-31 - 2024-03-30", "-1 month, 30 days"),
            ("2024-02-29 - 2024-01-31", "29 days"),
            ("Nov 1, 2024 - 1 November 2024", "0 days"),
            ("25th December 2026", "Fri Dec 25, 2026"),
        ] {
            assert_eq!(answer_at(query, now, Some(0)).as_deref(), Some(expected));
        }
        for query in ["today - feb 31", "today - nov", "today - nov 0000"] {
            assert!(answer_at(query, now, Some(0)).is_none());
        }
    }
    #[test]
    fn week_year_boundaries_and_calendar_details() {
        let now = day(2021, 1, 1) * DAY;
        for (q, title, subtitle) in [
            (
                "iso week",
                "Week 53",
                "ISO week 53 of 2020  ·  2020-12-28 → 2021-01-03",
            ),
            (
                "what week is it?",
                "Week 53",
                "ISO week 53 of 2020  ·  2020-12-28 → 2021-01-03",
            ),
            (
                "week number 2025-12-31",
                "Week 1",
                "Wed Dec 31, 2025  ·  ISO week 1 of 2026",
            ),
            (
                "week of 2021-01-01",
                "Week 53",
                "Fri Jan 1, 2021  ·  ISO week 53 of 2020",
            ),
            (
                "iso week 2021-01-04",
                "Week 1",
                "Mon Jan 4, 2021  ·  ISO week 1 of 2021",
            ),
            (
                "day of the year 2024-12-30",
                "Day 365 of 366",
                "Mon Dec 30, 2024  ·  1 day remaining in 2024",
            ),
            (
                "what day will 2024-02-29 be?",
                "Thursday",
                "February 29, 2024  ·  Week 9",
            ),
            (
                "is 1900 leap year",
                "No",
                "1900 is not a leap year  ·  365 days",
            ),
            (
                "leap year 2000",
                "Yes",
                "2000 is a leap year  ·  366 days (Feb 29)",
            ),
        ] {
            let row = evaluate(q, now, Some(0)).unwrap_or_else(|| panic!("{q}"));
            assert_eq!(
                (row.1.as_str(), row.2.as_str(), row.3.as_str()),
                (title, subtitle, title),
                "{q}"
            );
        }
    }
    #[test]
    fn civil_round_trip() {
        for d in -73048..73049 {
            let (y, m, n) = civil(d);
            assert_eq!(day(y, m, n), d)
        }
    }
    #[test]
    fn reference_queries() {
        let now = 1795608000;
        for (q, expected) in [
            ("ts 0", "Wed Dec 31, 1969 16:00:00"),
            ("1700000000000", "Tue Nov 14, 2023 14:13:20"),
            ("time in tokyo", "9:00 PM  ·  Wed Nov 25"),
            ("time in sydney", "11:00 PM  ·  Wed Nov 25"),
            ("3pm pst in est", "6:00 PM EST"),
            ("11pm est to utc", "4:00 AM UTC +1d"),
            ("14:30 utc to jst", "11:30 PM JST"),
            ("9:15am et in london", "2:15 PM London"),
            ("09:00 utc as ist", "2:30 PM IST"),
            ("3 pm pst -> est", "6:00 PM EST"),
            ("12am utc in pst", "4:00 PM PST -1d"),
            ("6pm new york in hong kong", "7:00 AM Hong Kong +1d"),
            ("today + 14 days", "Wed Dec 9, 2026"),
            ("now + 90 min", "Wed Nov 25, 2026 5:30 AM"),
            ("today - 1 month", "Sun Oct 25, 2026"),
            ("30 days from today", "Fri Dec 25, 2026"),
            ("2024-02-29", "Thu Feb 29, 2024"),
            ("days between 2026-11-01 and 2026-11-25", "24 days"),
        ] {
            assert_eq!(
                answer_at(q, now, Some(-28800)).as_deref(),
                Some(expected),
                "{q}"
            )
        }
        assert_eq!(
            answer_at("today + 1 mo", 1769860800, Some(0)).as_deref(),
            Some("Sat Feb 28, 2026")
        );
        assert_eq!(
            answer_at("3pm pt in london", 1782907200, Some(0)).as_deref(),
            Some("11:00 PM London")
        );
        assert_eq!(answer_at("2023-02-29", now, None), None);
    }
}

#[test]
fn frozen_clock_reference() {
    let mut failures = 0;
    for line in include_str!("clock.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [now, offset, q, title, subtitle, copy, reject] = fields.as_slice() else {
            panic!("invalid clock fixture")
        };
        let row = evaluate(q, now.parse().unwrap(), Some(offset.parse().unwrap()));
        let good = match &row {
            Some((_, a, b, c)) => {
                *reject == "0"
                    && [(title, a), (subtitle, b), (copy, c)]
                        .iter()
                        .all(|(want, got)| want.is_empty() || **want == got.as_str())
            }
            None => *reject == "1",
        };
        if !good {
            failures += 1;
            eprintln!("DIFF {line} => {row:?}");
        }
    }
    assert_eq!(failures, 0);
}
