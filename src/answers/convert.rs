//! Unit names, labels and offline scales from Switchblade v0.1.3.
use super::calc::{decimal, number, sci};
type Unit = (&'static str, f64, f64, &'static str);
fn lookup(name: &str) -> Option<Unit> {
    Some(match name {
        "m" | "meter" | "metre" => ("Length", 1.0, 0.0, "m"),
        "km" | "kilometer" | "kilometre" => ("Length", 1_000.0, 0.0, "km"),
        "cm" | "centimeter" | "centimetre" => ("Length", 0.01, 0.0, "cm"),
        "mm" | "millimeter" | "millimetre" => ("Length", 0.001, 0.0, "mm"),
        "in" | "inch" | "inches" => ("Length", 0.0254, 0.0, "in"),
        "ft" | "foot" | "feet" => ("Length", 0.3048, 0.0, "ft"),
        "yd" | "yard" => ("Length", 0.9144, 0.0, "yd"),
        "mi" | "mile" => ("Length", 1_609.344, 0.0, "mi"),
        "nmi" => ("Length", 1_852.0, 0.0, "nmi"),
        "g" | "gram" => ("Mass", 1.0, 0.0, "g"),
        "kg" | "kilogram" => ("Mass", 1_000.0, 0.0, "kg"),
        "mg" | "milligram" => ("Mass", 0.001, 0.0, "mg"),
        "lb" | "lbs" | "pound" => ("Mass", 453.59237, 0.0, "lb"),
        "oz" | "ounce" => ("Mass", 28.349523125, 0.0, "oz"),
        "tonne" | "tonnes" => ("Mass", 1_000_000.0, 0.0, "t"),
        "st" | "stone" => ("Mass", 6_350.293_18, 0.0, "st"),
        "b" | "byte" => ("Data", 1.0, 0.0, "B"),
        "kb" | "kilobyte" => ("Data", 1_000.0, 0.0, "KB"),
        "mb" | "megabyte" => ("Data", 1_000_000.0, 0.0, "MB"),
        "gb" | "gigabyte" => ("Data", 1_000_000_000.0, 0.0, "GB"),
        "tb" | "terabyte" => ("Data", 1_000_000_000_000.0, 0.0, "TB"),
        "kib" => ("Data", 1_024.0, 0.0, "KiB"),
        "mib" => ("Data", 1_048_576.0, 0.0, "MiB"),
        "gib" => ("Data", 1_073_741_824.0, 0.0, "GiB"),
        "tib" => ("Data", 1_099_511_627_776.0, 0.0, "TiB"),
        "ms" | "millisecond" => ("Time", 0.001, 0.0, "ms"),
        "s" | "sec" | "second" => ("Time", 1.0, 0.0, "s"),
        "min" | "minute" => ("Time", 60.0, 0.0, "min"),
        "hr" | "h" | "hour" => ("Time", 3_600.0, 0.0, "hr"),
        "d" | "day" => ("Time", 86_400.0, 0.0, "d"),
        "wk" | "week" => ("Time", 604_800.0, 0.0, "wk"),
        "mo" | "month" => ("Time", 2_592_000.0, 0.0, "mo"),
        "yr" | "year" => ("Time", 31_536_000.0, 0.0, "yr"),
        "c" | "celsius" => ("Temp", 1.0, 0.0, "°C"),
        "f" | "fahrenheit" => ("Temp", 5.0 / 9.0, -32.0 * 5.0 / 9.0, "°F"),
        "k" | "kelvin" => ("Temp", 1.0, -273.15, "K"),
        "mps" => ("Speed", 1.0, 0.0, "m/s"),
        "kph" | "kmh" => ("Speed", 1.0 / 3.6, 0.0, "km/h"),
        "mph" => ("Speed", 0.44704, 0.0, "mph"),
        "kt" | "knot" => ("Speed", 0.5144444444, 0.0, "kt"),
        "ml" | "milliliter" | "millilitre" => ("Volume", 0.001, 0.0, "mL"),
        "l" | "liter" | "litre" => ("Volume", 1.0, 0.0, "L"),
        "tsp" | "teaspoon" => ("Volume", 0.00492892159375, 0.0, "tsp"),
        "tbsp" | "tablespoon" => ("Volume", 0.01478676478125, 0.0, "tbsp"),
        "floz" => ("Volume", 0.0295735295625, 0.0, "fl oz"),
        "cup" => ("Volume", 0.2365882365, 0.0, "cup"),
        "pt" | "pint" => ("Volume", 0.473176473, 0.0, "pt"),
        "qt" | "quart" => ("Volume", 0.946352946, 0.0, "qt"),
        "gal" | "gallon" => ("Volume", 3.785411784, 0.0, "gal"),
        "px" | "pixel" => ("Css", 1.0, 0.0, "px"),
        "rem" => ("Css", 16.0, 0.0, "rem"),
        "em" => ("Css", 16.0, 0.0, "em"),
        "csspt" => ("Css", 4.0 / 3.0, 0.0, "pt"),
        "usd" => ("Money", 1.0, 0.0, "USD"),
        "eur" => ("Money", 1.08, 0.0, "EUR"),
        "gbp" => ("Money", 1.27, 0.0, "GBP"),
        "jpy" => ("Money", 0.0065, 0.0, "JPY"),
        "cad" => ("Money", 0.72, 0.0, "CAD"),
        "aud" => ("Money", 0.65, 0.0, "AUD"),
        "chf" => ("Money", 1.13, 0.0, "CHF"),
        "cny" => ("Money", 0.138, 0.0, "CNY"),
        "krw" => ("Money", 0.00072, 0.0, "KRW"),
        "inr" => ("Money", 0.0118, 0.0, "INR"),
        "mxn" => ("Money", 0.05, 0.0, "MXN"),
        "sek" => ("Money", 0.094, 0.0, "SEK"),
        "sgd" => ("Money", 0.74, 0.0, "SGD"),
        "hkd" => ("Money", 0.128, 0.0, "HKD"),
        "idr" => ("Money", 0.000054, 0.0, "IDR"),
        "huf" => ("Money", 0.0029, 0.0, "HUF"),
        _ => return None,
    })
}
fn unit(name: &str) -> Option<Unit> {
    let s = name.trim_start_matches('°');
    lookup(s).or_else(|| lookup(s.strip_suffix('s')?))
}
fn default_target(label: &str, x: f64) -> Option<Unit> {
    lookup(match label {
        "°C" => "f",
        "°F" => "c",
        "K" => "c",
        "km" => "mi",
        "mi" => "km",
        "m" => "ft",
        "ft" => "m",
        "mm" => "in",
        "cm" => "in",
        "in" => "cm",
        "yd" => "m",
        "kg" => "lb",
        "lb" => "kg",
        "g" => "oz",
        "oz" => "g",
        "mL" => "floz",
        "fl oz" => "ml",
        "tsp" | "tbsp" => "ml",
        "L" => "gal",
        "gal" => "l",
        "km/h" => "mph",
        "mph" => "kmh",
        "kt" => "kmh",
        "KB" => "kib",
        "KiB" => "kb",
        "MB" => "mib",
        "MiB" => "mb",
        "GB" => "gib",
        "GiB" => "gb",
        "TB" => "tib",
        "TiB" => "tb",
        "rem" | "em" => "px",
        "px" => "rem",
        "B" if x.abs() >= 1e12 => "tb",
        "B" if x.abs() >= 1e9 => "gb",
        "B" if x.abs() >= 1e6 => "mb",
        "B" => "kb",
        "USD" => "eur",
        _ if label.len() == 3 && label.bytes().all(|b| b.is_ascii_uppercase()) => "usd",
        _ => return None,
    })
}

pub(crate) fn money(x: f64, code: &str) -> String {
    let n = if matches!(code, "JPY" | "KRW" | "IDR") {
        0
    } else {
        2
    };
    let raw = format!("{x:.n$}");
    let (int, frac) = raw.split_at(raw.find('.').unwrap_or(raw.len()));
    let mut text = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && !(i == 1 && int.starts_with('-')) && (int.len() - i).is_multiple_of(3) {
            text.push(',')
        }
        text.push(c);
    }
    text.push_str(frac);
    match code {
        "USD" => format!("${text}"),
        "EUR" => format!("€{text}"),
        "GBP" => format!("£{text}"),
        "JPY" => format!("¥{text}"),
        _ => format!("{text} {code}"),
    }
}
fn format_unit(x: f64, label: &str) -> String {
    // Round midpoint ties away from zero, including byte conversions.
    let rounded = if x.abs() < 1e11 {
        (x * 1e4).round() / 1e4
    } else {
        x
    };
    let value = if rounded == 0.0 && x != 0.0 {
        sci(x, 3)
    } else {
        decimal(rounded, 4)
    };
    format!("{value} {label}")
}
pub(super) fn convert(q: &str) -> Option<String> {
    let q = q
        .trim()
        .to_ascii_lowercase()
        .replace("->", " = ")
        .replace(['→', '='], " = ")
        .replace("km/h", "kmh")
        .replace("m/s", "mps")
        .replace("fl oz", "floz");
    let (currency, q) = match q.chars().next()? {
        '$' => ("usd", &q[1..]),
        '€' => ("eur", &q['€'.len_utf8()..]),
        '£' => ("gbp", &q['£'.len_utf8()..]),
        '¥' => ("jpy", &q['¥'.len_utf8()..]),
        _ => ("", q.as_str()),
    };
    let q = q.trim_start();
    let n = q
        .bytes()
        .take_while(|b| b.is_ascii_digit() || b"+-.,_".contains(b))
        .count();
    let x = number(&q[..n])?;
    let tail = q[n..].trim();
    if let Some(inches) = tail
        .strip_prefix("ft")
        .and_then(|s| s.strip_suffix("in"))
        .or_else(|| tail.strip_prefix('\'').and_then(|s| s.strip_suffix('"')))
    {
        let i = number(inches.trim())?;
        let cm = (x * 12. + i) * 2.54;
        return (cm.is_finite() && x >= 0. && (0.0..12.).contains(&i))
            .then(|| format_unit(cm, "cm"));
    }
    let mut words = tail.split_ascii_whitespace();
    let (family, a, offset, label) = unit(if currency.is_empty() {
        words.next()?
    } else {
        currency
    })?;
    let target = match words.next() {
        None => default_target(label, x)?,
        Some("in" | "into" | "to" | "as" | "=" | "i" | "t" | "a") => match words.next() {
            None => default_target(label, x)?,
            Some("o" | "ou" | "oun" | "ounc") if family == "Mass" => unit("oz")?,
            Some("g") if family == "Money" => unit("gbp")?,
            Some("pt") if family == "Css" => unit("csspt")?,
            Some(name) => unit(name)?,
        },
        _ => return None,
    };
    if words.next().is_some() || target.0 != family {
        return None;
    }
    let (_, b, shift, to) = target;
    let y = match (label, to) {
        ("°F", "K") => (x + 459.67) * 5. / 9.,
        ("K", "°F") => x * 9. / 5. - 459.67,
        ("°F", "°C") => (x - 32.) * 5. / 9.,
        ("°C", "°F") => x * 9. / 5. + 32.,
        _ => (x * a + offset - shift) / b,
    };
    if !y.is_finite() {
        return None;
    }
    Some(if family == "Money" {
        format!("{} (reference rate)", money(y, to))
    } else {
        format_unit(y, to)
    })
}
#[cfg(test)]
#[test]
fn reference_vectors() {
    for line in include_str!("units.tsv").lines() {
        let (q, expected) = line.split_once('\t').unwrap();
        assert_eq!(convert(q).as_deref().unwrap_or("-"), expected, "{q}");
    }
}

pub(super) fn row(q: &str) -> Option<super::Row> {
    let text = convert(q)?;
    if let Some(title) = text.strip_suffix(" (reference rate)") {
        let amount = title
            .split_ascii_whitespace()
            .next()?
            .trim_start_matches(['$', '£', '¥', '€'])
            .replace(',', "");
        let copy = if amount.contains('.') {
            amount
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        } else {
            amount
        };
        return Some(("convert", title.into(), "Reference rate".into(), copy));
    }
    let (value, label) = text.split_once(' ')?;
    if label == "cm" && (q.contains('\'') || q.to_ascii_lowercase().ends_with("in")) {
        let metres = decimal(number(value)? / 100., 2);
        return Some(("convert", text.clone(), format!("{metres} m"), text));
    }
    let note = byte_note(q, label).unwrap_or_default();
    Some(("convert", text.clone(), note, value.into()))
}

fn byte_note(q: &str, target: &str) -> Option<String> {
    let (bin, next) = match target {
        "KB" => ("kib", "mb"),
        "MB" => ("mib", "gb"),
        "GB" => ("gib", "tb"),
        "TB" => ("tib", ""),
        _ => return None,
    };
    let input = q.to_ascii_lowercase();
    let n = input
        .bytes()
        .take_while(|b| b.is_ascii_digit() || b"+-.,_".contains(b))
        .count();
    let bytes = number(&input[..n])?;
    let tail = input[n..].trim();
    let source = ["->", "→", "to", "in", "as", "="]
        .into_iter()
        .find_map(|s| tail.strip_suffix(s))
        .unwrap_or(tail)
        .trim();
    if !matches!(source, "byte" | "bytes" | "b") || bytes.abs() < 1000. {
        return None;
    }
    let (_, scale, _, label) = unit(bin)?;
    let mut note = format!("{} {label}", decimal(bytes / scale, 2));
    if let Some((_, scale, _, label)) = unit(next)
        && bytes.abs() * 10. >= scale
    {
        note.push_str(&format!(" · {} {label}", decimal(bytes / scale, 2)));
    }
    Some(note)
}
