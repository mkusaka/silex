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
        "usd" | "dollar" => ("Money", 1.0, 0.0, "USD"),
        "eur" | "euro" => ("Money", 1.08, 0.0, "EUR"),
        "gbp" | "sterling" => ("Money", 1.27, 0.0, "GBP"),
        "jpy" | "yen" => ("Money", 0.0065, 0.0, "JPY"),
        "cad" => ("Money", 0.72, 0.0, "CAD"),
        "aud" => ("Money", 0.65, 0.0, "AUD"),
        "chf" => ("Money", 1.13, 0.0, "CHF"),
        "cny" | "rmb" => ("Money", 0.138, 0.0, "CNY"),
        "krw" => ("Money", 0.00072, 0.0, "KRW"),
        "inr" => ("Money", 0.0118, 0.0, "INR"),
        "mxn" => ("Money", 0.05, 0.0, "MXN"),
        "sek" => ("Money", 0.094, 0.0, "SEK"),
        "sgd" => ("Money", 0.74, 0.0, "SGD"),
        "hkd" => ("Money", 0.128, 0.0, "HKD"),
        "idr" | "rupiah" | "rp" => ("Money", 0.000054, 0.0, "IDR"),
        "huf" | "forint" | "forints" => ("Money", 0.0029, 0.0, "HUF"),
        _ => return None,
    })
}
fn unit(name: &str) -> Option<Unit> {
    let s = name.strip_prefix('°').unwrap_or(name);
    lookup(s).or_else(|| lookup(s.strip_suffix('s')?))
}
// A partial target is resolved within the source family. Exact forms such
// as "m" take precedence over longer entries like "millimeters".
fn target(family: &str, raw: &str) -> Option<Unit> {
    let name = raw.strip_prefix('°').unwrap_or(raw);
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    if let Some(u) = unit(name).filter(|u| u.0 == family) {
        return Some(u);
    }
    let names = match family {
        "Mass" => "ounces oz kilograms kg pounds lbs grams milligrams mg stones tonnes",
        "Length" => {
            "kilometers kilometres km centimeters centimetres cm millimeters millimetres mm meters metres miles mi feet foot ft inches yards yd nmi"
        }
        "Temp" => "fahrenheit celsius kelvin",
        "Volume" => {
            "milliliters millilitres ml liters litres gallons cups pints quarts tablespoons tbsp teaspoons tsp floz"
        }
        "Data" => "terabytes tb gigabytes gb megabytes mb kilobytes kb bytes gib mib kib tib",
        "Time" => "milliseconds ms seconds sec minutes hours hr days weeks wk months years yr",
        "Speed" => "mph kph kmh mps knots kt",
        "Css" => "pixels px rem em",
        "Money" => {
            "usd dollars eur euros gbp sterling jpy yen cad aud chf cny rmb krw inr mxn sek sgd hkd idr rupiah huf forints"
        }
        _ => return None,
    };
    unit(
        names
            .split_ascii_whitespace()
            .find(|word| word.starts_with(name))?,
    )
}

fn exponent(unit: &str) -> Option<i32> {
    Some(match unit {
        "mg" | "mm" | "ms" | "mL" => -3,
        "cm" => -2,
        "g" | "m" | "s" | "L" | "B" => 0,
        "kg" | "km" | "KB" => 3,
        "t" | "MB" => 6,
        "GB" => 9,
        "TB" => 12,
        _ => return None,
    })
}

// Work in ten-thousandths, preserving all digits until the single final
// rounding step. Smaller nonzero values use the scientific fallback.
fn shifted(raw: &str, from: &str, to: &str) -> Option<String> {
    let exp = exponent(from)? - exponent(to)?;
    let places = raw.split_once('.').map_or(0, |(_, v)| v.len());
    let mut digits: Vec<u8> = raw
        .bytes()
        .filter(u8::is_ascii_digit)
        .skip_while(|b| *b == b'0')
        .collect();
    if digits.is_empty() {
        return Some("0".into());
    }
    if digits.len() > 64 {
        return None;
    }
    let shift = exp + 4 - i32::try_from(places).ok()?;
    if shift >= 0 {
        digits.resize(digits.len() + shift as usize, b'0');
    } else {
        let keep = digits.len().checked_sub(shift.unsigned_abs() as usize)?;
        let mut carry = digits[keep] >= b'5';
        digits.truncate(keep);
        for digit in digits.iter_mut().rev() {
            if !carry {
                break;
            }
            carry = *digit == b'9';
            *digit = if carry { b'0' } else { *digit + 1 };
        }
        if carry {
            digits.insert(0, b'1');
        }
        if digits.is_empty() {
            return None;
        }
    }
    let mut out = String::with_capacity(digits.len() + 7);
    if raw.starts_with('-') {
        out.push('-');
    }
    let whole = digits.len().saturating_sub(4);
    if whole == 0 {
        out.push('0');
    }
    out.push_str(std::str::from_utf8(&digits[..whole]).ok()?);
    out.push('.');
    for _ in digits.len()..4 {
        out.push('0');
    }
    out.push_str(std::str::from_utf8(&digits[whole..]).ok()?);
    out.truncate(out.trim_end_matches('0').trim_end_matches('.').len());
    Some(out)
}

fn height(q: &str) -> Option<f64> {
    let (ft, tail) = measure(q.trim())?;
    let by_mark = tail.starts_with('\'');
    let rest = ["ft", "feet", "foot", "'"].into_iter().find_map(|prefix| {
        tail.get(..prefix.len())?
            .eq_ignore_ascii_case(prefix)
            .then(|| &tail[prefix.len()..])
    })?;
    let (inches, suffix) = measure(rest.trim_start())?;
    if !["in", "inch", "inches", "\""]
        .iter()
        .any(|name| suffix.eq_ignore_ascii_case(name))
        && !(by_mark && suffix.is_empty())
    {
        return None;
    }
    let cm = (number(ft)? * 12. + number(inches)?) * 2.54;
    cm.is_finite().then_some(cm)
}

fn measure(q: &str) -> Option<(&str, &str)> {
    let n = q
        .bytes()
        .take_while(|b| b.is_ascii_digit() || b"+-.,".contains(b))
        .count();
    (n > 0).then(|| (&q[..n], q[n..].trim()))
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
    let whole = matches!(
        code,
        "BIF"
            | "CLP"
            | "DJF"
            | "GNF"
            | "HUF"
            | "IDR"
            | "ISK"
            | "JPY"
            | "KMF"
            | "KRW"
            | "PYG"
            | "RWF"
            | "UGX"
            | "VND"
            | "VUV"
            | "XAF"
            | "XOF"
            | "XPF"
    );
    let v = x.abs();
    // Rust's default display uses ties to even. The reference rounds
    // half units away from zero, including exact cents such as 15.625.
    let raw = if whole {
        format!("{:.0}", v.round())
    } else if v > 0. && v < 0.01 {
        let tiny = decimal(v, 6);
        if tiny == "0" { sci(v, 3) } else { tiny }
    } else {
        let cents = if v < 1e13 {
            (v * 100.).round() / 100.
        } else {
            v
        };
        format!("{cents:.2}")
    };
    let (int, frac) = raw.split_at(raw.find('.').unwrap_or(raw.len()));
    let mut text = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && !raw.contains('e') && (int.len() - i).is_multiple_of(3) {
            text.push(',')
        }
        text.push(c);
    }
    text.push_str(frac);
    let sign = if x < 0. && raw != "0" { "-" } else { "" };
    let symbol = match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "IDR" => "Rp",
        _ => return format!("{sign}{text} {code}"),
    };
    format!("{sign}{symbol}{text}")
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
pub(crate) fn fiat(token: &str, partial: bool) -> Option<&'static str> {
    let name = token.to_ascii_lowercase();
    if partial {
        target("Money", &name).map(|u| u.3)
    } else {
        unit(&name).filter(|u| u.0 == "Money").map(|u| u.3)
    }
}

pub(crate) fn physical(token: &str) -> bool {
    unit(&token.to_ascii_lowercase()).is_some_and(|u| u.0 != "Money")
}

fn convert(q: &str, preferred: &str) -> Option<String> {
    let q = q.trim();
    let first = q.chars().next()?;
    if !first.is_ascii_digit() && !matches!(first, '+' | '-' | '.' | '$' | '£' | '€' | '¥') {
        return None;
    }
    if let Some(cm) = height(q) {
        return Some(format!("{} cm", decimal(cm, 1)));
    }
    let q = q
        .to_ascii_lowercase()
        .replace("->", " = ")
        .replace(['→', '='], " = ");
    let (currency, q) = match q.chars().next()? {
        '$' => ("usd", &q[1..]),
        '€' => ("eur", &q['€'.len_utf8()..]),
        '£' => ("gbp", &q['£'.len_utf8()..]),
        '¥' => ("jpy", &q['¥'.len_utf8()..]),
        _ => ("", q.as_str()),
    };
    let q = q.trim_start();
    let (raw, tail) = measure(q)?;
    let x = number(raw)?;
    let mut words = tail.split_ascii_whitespace();
    let (family, a, offset, label) = unit(if currency.is_empty() {
        words.next()?
    } else {
        currency
    })?;
    let counterpart = || {
        if family == "Money"
            && label != preferred
            && let Some(u) = lookup(&preferred.to_ascii_lowercase()).filter(|u| u.0 == "Money")
        {
            return Some(u);
        }
        default_target(label, x)
    };
    let target = match words.next() {
        None => counterpart()?,
        Some("i" | "int" | "t" | "a" | "-") => counterpart()?,
        Some("in" | "into" | "to" | "as" | "=") => match words.next() {
            None => counterpart()?,
            Some(name) => target(family, name)?,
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
        shifted(raw, label, to).map_or_else(|| format_unit(y, to), |n| format!("{n} {to}"))
    })
}
#[cfg(test)]
#[test]
fn reference_vectors() {
    for line in include_str!("units.tsv").lines() {
        let (q, expected) = line.split_once('\t').unwrap();
        assert_eq!(convert(q, "USD").as_deref().unwrap_or("-"), expected, "{q}");
    }
}

#[test]
fn conversion_control_rows() {
    // Each line contains the query followed by title, note and copy text.
    // A single dash after the query denotes an absent conversion.
    for line in include_str!("conversion-rows.tsv").lines() {
        let (q, expected) = line.split_once('\t').unwrap();
        let result = row(q).map(|(kind, title, note, copy)| {
            assert_eq!(kind, "convert");
            format!("{title}\t{note}\t{copy}")
        });
        assert_eq!(result.as_deref().unwrap_or("-"), expected, "{q:?}");
    }
}

pub(super) fn row(q: &str) -> Option<super::Row> {
    row_for(q, "USD")
}
pub(crate) fn row_for(q: &str, preferred: &str) -> Option<super::Row> {
    let text = convert(q, preferred)?;
    if let Some(title) = text.strip_suffix(" (reference rate)") {
        let amount = title
            .split_ascii_whitespace()
            .next()?
            .replace(['$', '£', '¥', '€', ','], "")
            .replace("Rp", "");
        let copy = if amount.contains('.') && !amount.contains('e') {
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
    if label == "cm"
        && let Some(cm) = height(q)
    {
        let metres = decimal(cm / 100., 2);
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
    let source = [
        "->", "→", "into", "to", "in", "int", "as", "=", "i", "a", "t", "-",
    ]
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
