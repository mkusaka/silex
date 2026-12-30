//! A bounded Pratt parser. Track percent provenance across parentheses so
//! subtracting a discount differs from subtracting a decimal fraction.
use std::f64::consts::{E, PI, TAU};

#[derive(Clone, Copy)]
struct Value(f64, bool);
fn finite(x: f64) -> Option<Value> {
    x.is_finite().then_some(Value(x, false))
}

pub(super) fn decimal(v: f64, precision: usize) -> String {
    let mut s = format!("{v:.precision$}");
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    if s == "-0" { "0".into() } else { s }
}
pub(super) fn sci(v: f64, precision: usize) -> String {
    let s = format!("{v:.precision$e}");
    let (mant, exp) = s.split_once('e').unwrap();
    format!("{}e{exp}", mant.trim_end_matches('0').trim_end_matches('.'))
}
fn display(v: f64) -> String {
    let abs = v.abs();
    if abs > 1e15 || (1e-11..1e-6).contains(&abs) {
        return sci(v, 6);
    }
    let digits = (abs as u64).checked_ilog10().map_or(0, |n| n + 1);
    decimal(v, 14u32.saturating_sub(digits).min(10) as usize)
}

fn base(s: &str) -> Option<(&str, u32)> {
    match s.get(..2)? {
        "0x" => Some((&s[2..], 16)),
        "0b" => Some((&s[2..], 2)),
        "0o" => Some((&s[2..], 8)),
        _ => None,
    }
}
pub(crate) fn number(s: &str) -> Option<f64> {
    let integer = s
        .split_once('.')
        .map_or(s, |x| x.0)
        .trim_start_matches(['+', '-']);
    if s.contains(',') {
        let mut groups = integer.split(',');
        if !(1..=3).contains(&groups.next()?.len())
            || groups.any(|g| g.len() != 3)
            || s.split_once('.').is_some_and(|x| x.1.contains(','))
        {
            return None;
        }
    }
    s.replace([',', '_'], "")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}
struct Parser<'a> {
    rest: &'a str,
    ops: usize,
}
impl<'a> Parser<'a> {
    fn eat(&mut self, s: &str) -> bool {
        if let Some(r) = self.rest.strip_prefix(s) {
            self.rest = r;
            true
        } else {
            false
        }
    }
    fn word(&self) -> &'a str {
        &self.rest[..self
            .rest
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count()]
    }
    fn literal(&mut self, comma: bool) -> Option<Value> {
        self.eat("$");
        if let Some((tail, radix)) = base(self.rest) {
            let n = tail
                .bytes()
                .take_while(|b| *b == b'_' || (*b as char).is_digit(radix))
                .count();
            let v = magnitude(&tail[..n], radix)?;
            self.rest = &tail[n..];
            return finite(v as f64);
        }
        let n = self
            .rest
            .bytes()
            .take_while(|&b| b.is_ascii_digit() || b == b'.' || b == b'_' || (!comma && b == b','))
            .count();
        let (lit, rest) = self.rest.split_at(n);
        if !lit.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return None;
        }
        self.rest = rest.trim_start();
        let word = self.word();
        let exp = match word {
            "k" | "thousand" | "thousands" => 3,
            "m" | "mn" | "mil" | "million" | "millions" => 6,
            "b" | "bn" | "bil" | "billion" | "billions" => 9,
            "t" | "tn" | "tril" | "trillion" | "trillions" => 12,
            _ => 0,
        };
        let value = number(lit)?;
        if exp == 0 {
            self.rest = rest;
            return finite(value);
        }
        self.eat(word);
        finite(
            format!("{}e{exp}", lit.replace([',', '_'], ""))
                .parse()
                .ok()?,
        )
    }
    fn prefix(&mut self, d: usize, comma: bool) -> Option<Value> {
        self.rest = self.rest.trim_start();
        if self.eat("(") {
            self.ops += 1;
            let v = self.expr(0, d + 1, false)?;
            return self.eat(")").then_some(v);
        }
        let neg = self.eat("-");
        if neg || self.eat("+") {
            if d != 0 {
                self.ops += 1
            }
            let Value(x, p) = self.expr(5, d + 1, comma)?;
            return Some(Value(if neg { -x } else { x }, p));
        }
        let word = self.word();
        if word.is_empty() {
            return self.literal(comma);
        }
        self.eat(word);
        if word == "e" {
            return finite(E);
        }
        self.ops += 1;
        match word {
            "pi" => return finite(PI),
            "tau" => return finite(TAU),
            "min" | "max" => {
                self.rest = self.rest.trim_start();
                if !self.eat("(") {
                    return None;
                }
                let mut x = self.expr(0, d + 1, true)?.0;
                let mut count = 1;
                while self.eat(",") {
                    let y = self.expr(0, d + 1, true)?.0;
                    x = if word == "min" { x.min(y) } else { x.max(y) };
                    count += 1;
                }
                return (self.eat(")") && count > 1).then_some(Value(x, false));
            }
            _ => {}
        }
        let word = if word == "log" && self.eat("10") {
            "log10"
        } else if word == "log" && self.eat("2") {
            "log2"
        } else {
            word
        };
        if matches!(word, "half" | "quarter" | "third" | "double" | "triple") {
            self.rest = self.rest.trim_start();
            if self.word() == "of" {
                self.eat("of");
            }
        }
        let x = self.expr(5, d + 1, comma)?.0;
        finite(match word {
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "asin" => x.asin(),
            "acos" => x.acos(),
            "atan" => x.atan(),
            "sqrt" => x.sqrt(),
            "cbrt" => x.cbrt(),
            "abs" => x.abs(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            "round" => x.round(),
            "log" | "log10" => x.log10(),
            "log2" => x.log2(),
            "exp" => x.exp(),
            "ln" => x.ln(),
            "half" => x / 2.,
            "quarter" => x / 4.,
            "third" => x / 3.,
            "double" => x * 2.,
            "triple" => x * 3.,
            _ => return None,
        })
    }
    fn expr(&mut self, min: u8, d: usize, comma: bool) -> Option<Value> {
        if d >= 128 {
            return None;
        }
        let mut lhs = self.prefix(d, comma)?;
        loop {
            let attached = !self.rest.starts_with(char::is_whitespace);
            self.rest = self.rest.trim_start();
            let word = self.word();
            let op = if word.is_empty() {
                self.rest.get(..1).unwrap_or("")
            } else {
                word
            };
            let Value(x, p) = lhs;
            if op == "%" {
                let after = self.rest[1..].trim_start();
                if after.is_empty()
                    || after.starts_with([')', ',', '*', '/', '^', '!', '%'])
                    || after.starts_with("o")
                    || (attached && after.starts_with(['-', '+']))
                {
                    self.ops += 1;
                    self.eat("%");
                    lhs = Value(x / 100., true);
                    continue;
                }
            }
            if matches!(op, "!" | "squared" | "cubed") {
                self.eat(op);
                self.ops += 1;
                lhs = finite(match op {
                    "squared" => x * x,
                    "cubed" => x * x * x,
                    _ if (0.0..=170.).contains(&x) && x.fract() == 0.0 => {
                        (1..=x as u32).fold(1., |a, b| a * f64::from(b))
                    }
                    _ => return None,
                })?;
                continue;
            }
            let prec = match op {
                "+" | "-" | "plus" | "minus" => 1,
                "*" | "x" | "/" | "%" | "mod" | "times" | "over" | "divided" | "of" | "off"
                | "on" | "pi" | "tau" => 3,
                "^" => 6,
                _ => break,
            };
            if prec < min {
                break;
            }
            if !matches!(op, "pi" | "tau") {
                self.eat(op);
            }
            if op == "divided" {
                self.rest = self.rest.trim_start();
                if !self.eat("by") {
                    return None;
                }
            }
            self.ops += 1;
            let Value(y, q) = self.expr(if op == "^" { prec } else { prec + 1 }, d + 1, comma)?;
            let delta = if q && !p { x * y } else { y };
            let (res, pct) = match op {
                "+" | "plus" => (x + delta, p && q),
                "-" | "minus" => (x - delta, p && q),
                "/" | "over" | "divided" => (x / y, false),
                "%" | "mod" => (x % y, false),
                "^" => (x.powf(y), false),
                "of" if p => (x * y, q),
                "off" if p => (y * (1. - x), false),
                "on" if p => (y * (1. + x), false),
                "of" | "off" | "on" => return None,
                _ => (x * y, false),
            };
            lhs = finite(res)?;
            lhs.1 = pct;
        }
        Some(lhs)
    }
}

fn eval(s: &str, bare: bool) -> Option<Value> {
    let mut parser = Parser { rest: s, ops: 0 };
    let value = parser.expr(0, 0, false)?;
    (parser.rest.is_empty() && (bare || parser.ops > 0)).then_some(value)
}
// Keep all 64 bits until the output base is known. Separators do not
// change the magnitude, but a comma must introduce exactly three digits.
fn magnitude(input: &str, radix: u32) -> Option<u64> {
    let mut value = None;
    for (i, byte) in input.bytes().enumerate() {
        match byte {
            b'_' if radix != 10 || value.is_some() => continue,
            b',' if radix == 10 && value.is_some() => {
                let tail = &input.as_bytes()[i + 1..];
                if tail
                    .iter()
                    .take(4)
                    .take_while(|b| b.is_ascii_digit())
                    .count()
                    != 3
                {
                    return None;
                }
                continue;
            }
            _ => {
                let digit = char::from(byte).to_digit(radix)?;
                value = Some(
                    value
                        .unwrap_or(0u64)
                        .checked_mul(u64::from(radix))?
                        .checked_add(u64::from(digit))?,
                );
            }
        }
    }
    value
}

fn radix_answer(s: &str, radix: &str) -> Option<String> {
    let s = s.trim();
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s).trim_start();
    let (num, b) = base(digits).unwrap_or((digits, 10));
    let (neg, v) = if let Some(v) = magnitude(num, b) {
        (s.starts_with('-'), v)
    } else {
        let x = eval(s, true)?.0;
        if matches!(radix, "dec" | "decimal") {
            return Some(display(x));
        }
        if x.fract() != 0. || x.abs() >= 9_007_199_254_740_992. {
            return None;
        }
        (x < 0., x.abs() as u64)
    };
    let sign = if neg && v != 0 { "-" } else { "" };
    Some(match radix {
        "hex" | "hexadecimal" => format!("{sign}0x{v:X}"),
        "bin" | "binary" => format!("{sign}0b{v:b}"),
        "oct" | "octal" => format!("{sign}0o{v:o}"),
        "dec" | "decimal" => format!("{sign}{v}"),
        _ => return None,
    })
}

fn percent(s: &str) -> Option<String> {
    let normalized = s.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    // Percent words belong to the question itself. Replacing them inside
    // operands would silently turn unrecognized prose into a numeric delta.
    let is_percent = |word: &str| matches!(word, "%" | "percent" | "percentage");
    for sep in [" is what ", " as ", " as a "] {
        if let Some((a, rest)) = normalized.split_once(sep)
            && let Some((word, b)) = rest.split_once(" of ")
            && is_percent(word)
        {
            return Some(format!(
                "{}%",
                display(finite(eval(a, true)?.0 / eval(b, true)?.0 * 100.)?.0)
            ));
        }
    }
    if let Some((word, rest)) = normalized.split_once(' ')
        && is_percent(word)
        && let Some((verb, change)) = rest.split_once(" from ")
        && matches!(verb, "change" | "increase" | "decrease")
        && let Some((a, b)) = change.split_once(" to ")
    {
        let x = eval(a, true)?.0;
        let p = finite((eval(b, true)?.0 - x) / x.abs() * 100.)?.0;
        return Some(format!("{}{}%", if p > 0. { "+" } else { "" }, display(p)));
    }
    for (prefix, sign) in [("increase ", 1.), ("decrease ", -1.)] {
        if let Some((a, b)) = normalized
            .strip_prefix(prefix)
            .and_then(|r| r.split_once(" by "))
        {
            let Value(x, p) = eval(a, true)?;
            let Value(y, q) = eval(b, true)?;
            return Some(display(
                finite(x + sign * if q && !p { x * y } else { y })?.0,
            ));
        }
    }
    None
}

fn date_like(input: &str) -> bool {
    let bytes = input.as_bytes();
    for (i, part) in bytes.windows(7).enumerate() {
        if part[4] != b'-' && !(bytes.len() == 7 && part[4] == b'/') {
            continue;
        }
        if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || matches!(bytes[i - 1], b'.' | b'_')) {
            continue;
        }
        if bytes
            .get(i + 7)
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'%' | b'.'))
        {
            continue;
        }
        if part[..4].iter().all(u8::is_ascii_digit)
            && matches!(&part[5..], [b'0', b'1'..=b'9'] | [b'1', b'0'..=b'2'])
        {
            return true;
        }
    }
    // Even invalid dates with a day are reserved for the calendar parser.
    let Some((year, rest)) = input.split_once('-') else {
        return false;
    };
    let Some((month, day)) = rest.split_once('-') else {
        return false;
    };
    year.len() == 4
        && (1..=2).contains(&month.len())
        && (1..=2).contains(&day.len())
        && [year, month, day]
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn calculate(query: &str) -> Option<String> {
    if query
        .as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[0] != b'0' && w[1] == b'X' && w[2].is_ascii_digit())
    {
        return None;
    }
    let s = query
        .trim()
        .to_ascii_lowercase()
        .replace('×', "*")
        .replace('÷', "/")
        .replace('π', "pi")
        .replace('τ', "tau");
    if date_like(&s) {
        return None;
    }
    if let Some((a, b)) = s.rsplit_once(" in ").or_else(|| s.rsplit_once(" to "))
        && let Some(ans) = radix_answer(a, b)
    {
        return Some(ans);
    }
    if (s.contains(" of ") || s.contains(" from ") || s.contains(" by "))
        && let Some(ans) = percent(&s)
    {
        return Some(ans);
    }
    Some(display(eval(&s, false)?.0))
}
#[cfg(test)]
#[test]
fn upstream_vectors() {
    let mut failures = Vec::new();
    for row in include_str!("calc.tsv").lines() {
        let (input, expected) = row.split_once('\t').unwrap();
        let actual = calculate(input);
        if actual.as_deref().unwrap_or("-") != expected {
            failures.push((input, expected, actual))
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(
        calculate(&format!("{}1+1{}", "(".repeat(140), ")".repeat(140))),
        None
    );
}
