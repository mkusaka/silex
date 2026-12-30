//! Inline selection transformations. Prefix matching never changes the argument.
use super::{Row, pct, simple, web};

pub(super) fn decode(text: &str) -> String {
    let mut bytes = text.as_bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some((&first, rest)) = bytes.split_first() {
        if let [b'%', a, b, tail @ ..] = bytes
            && let Some(hi) = char::from(*a).to_digit(16)
            && let Some(lo) = char::from(*b).to_digit(16)
        {
            out.push((hi * 16 + lo) as u8);
            bytes = tail;
        } else {
            out.push(first);
            bytes = rest;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.into())
}
fn title(text: &str) -> String {
    let mut start = true;
    text.chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                let first = start;
                start = false;
                if first {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                }
            } else {
                if !c.is_ascii_digit() && c != '\'' {
                    start = true;
                }
                c
            }
        })
        .collect()
}
fn identifier(text: &str, separator: Option<char>) -> String {
    let mut chars = text.chars().peekable();
    let mut previous: Option<char> = None;
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphanumeric() {
            previous = None;
            continue;
        }
        let boundary = previous.is_none_or(|p| {
            c.is_ascii_uppercase()
                && (!p.is_ascii_uppercase() || chars.peek().is_some_and(char::is_ascii_lowercase))
        });
        let new_word = boundary && !out.is_empty();
        if new_word && let Some(sep) = separator {
            out.push(sep)
        }
        out.push(if new_word && separator.is_none() {
            c.to_ascii_uppercase()
        } else {
            c.to_ascii_lowercase()
        });
        previous = Some(c);
    }
    out
}

pub(super) fn transform(query: &str) -> Option<Row> {
    let (first, rest) = query.split_once(' ')?;
    let first = first.to_ascii_lowercase();
    let rest = rest.trim_start();
    let (name, text) = if let Some((second, arg)) = rest.split_once(' ') {
        let pair = format!("{first} {}", second.to_ascii_lowercase());
        match pair.as_str() {
            "title case" | "snake case" | "camel case" | "kebab case" | "single line"
            | "url encode" | "url decode" | "wrap backtick" | "wrap backticks" | "pretty json"
            | "strip tracking" | "strip url" | "clean url" | "bold italic" | "bold italics"
            | "bold script" | "double struck" | "small caps" => (pair, arg.trim_start()),
            _ => (first, rest),
        }
    } else {
        (first, rest)
    };
    if text.is_empty() {
        return None;
    }
    let (key, value) = match name.as_str() {
        "url encode" | "urlencode" | "url-encode" => ("url-encode", pct(text)),
        "url decode" | "urldecode" | "url-decode" | "unurl" => ("url-decode", decode(text)),
        "uppercase" | "upper" => ("uppercase", text.to_ascii_uppercase()),
        "lowercase" | "lower" => ("lowercase", text.to_ascii_lowercase()),
        "title case" | "title" | "title-case" | "titlecase" => ("title-case", title(text)),
        "camel case" | "camel" | "camel-case" | "camelcase" => {
            ("camel-case", identifier(text, None))
        }
        "snake case" | "snake" | "snake-case" | "snake_case" | "snakecase" => {
            ("snake-case", identifier(text, Some('_')))
        }
        "kebab case" | "kebab" | "kebab-case" | "kebabcase" | "slug" | "slugify" => {
            ("kebab-case", identifier(text, Some('-')))
        }
        "single line" | "singleline" | "single-line" | "oneline" => (
            "single-line",
            text.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
        ),
        "trim" => ("trim-clean", text.trim().into()),
        "reverse" | "rev" => ("reverse", text.chars().rev().collect()),
        "backtick" | "backticks" | "wrap backtick" | "wrap backticks" => {
            ("wrap-backticks", format!("\u{60}{text}\u{60}"))
        }
        "pretty json" | "prettyjson" | "pretty-json" | "json" => (
            "pretty-json",
            serde_json::to_string_pretty(&serde_json::from_str::<serde_json::Value>(text).ok()?)
                .ok()?,
        ),
        "strip tracking" | "strip url" | "clean url" | "strip" | "strip-url" | "cleanurl"
        | "untrack" => {
            let clean = web(text)?.title;
            if clean == text {
                return None;
            }
            ("strip-tracking-url", clean)
        }
        _ => font(&name, text)?,
    };
    if value.is_empty() {
        return None;
    }
    let mut row = simple(value, "");
    if key == "pretty-json" {
        row.title = row
            .title
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
    }
    row.kind = "transform";
    row.key = format!("transform:copy:{key}");
    Some(row)
}

fn font(name: &str, text: &str) -> Option<(&'static str, String)> {
    let (key, base, digits) = match name {
        "mono" | "monospace" => ("monospace", 0x1d670, 0x1d7f6),
        "bold" => ("bold", 0x1d5d4, 0x1d7ec),
        "italic" | "italics" => ("italic", 0x1d608, 0),
        "bold italic" | "bold italics" | "bold-italic" | "bolditalic" | "bitalic" => {
            ("bold-italic", 0x1d63c, 0)
        }
        "bold script" | "bold-script" | "boldscript" | "bscript" => ("bold-script", 0x1d4d0, 0),
        "script" | "cursive" => ("script", 0x1d49c, 0),
        "fraktur" | "gothic" | "blackletter" => ("fraktur", 0x1d504, 0),
        "double struck" | "double-struck" | "doublestruck" | "blackboard" => {
            ("double-struck", 0x1d538, 0x1d7d8)
        }
        "small caps" | "smallcaps" | "small-caps" | "scaps" => ("small-caps", 0, 0),
        "fullwidth" => ("fullwidth", 0, 0),
        "strike" | "strikethrough" => ("strikethrough", 0, 0),
        _ => return None,
    };
    let mut result = String::new();
    for c in text.chars() {
        if key == "strikethrough" {
            result.push(c);
            if c.is_ascii_graphic() {
                result.push('̶');
            }
            continue;
        }
        let replacement = match key {
            "script" => ("BEFHILMRego", "ℬℰℱℋℐℒℳℛℯℊℴ"),
            "fraktur" => ("CHIRZ", "ℭℌℑℜℨ"),
            "double-struck" => ("CHNPQRZ", "ℂℍℕℙℚℝℤ"),
            "small-caps" => ("abcdefghijklmnopqrstuvwxyz", "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘꞯʀꜱᴛᴜᴠᴡxʏᴢ"),
            _ => ("", ""),
        };
        let mapped = if let Some(special) = replacement
            .0
            .find(c)
            .and_then(|i| replacement.1.chars().nth(i))
        {
            special as u32
        } else if key == "fullwidth" && c == ' ' {
            0x3000
        } else if key == "fullwidth" && c.is_ascii_graphic() {
            c as u32 + 0xfee0
        } else if base != 0 && c.is_ascii_alphabetic() {
            base + 26 * u32::from(c.is_ascii_lowercase()) + c.to_ascii_uppercase() as u32
                - 'A' as u32
        } else if digits != 0 && c.is_ascii_digit() {
            digits + c as u32 - '0' as u32
        } else {
            c as u32
        };
        result.push(char::from_u32(mapped).unwrap_or(c));
    }
    Some((key, result))
}

#[test]
fn boundaries() {
    assert_eq!(identifier("HTTPServer42-ID", Some('_')), "http_server42_id");
    assert_eq!(identifier("HTTPServer42-ID", None), "httpServer42Id");
    assert_eq!(title("don't STOP-now"), "Don't Stop-Now");
    assert_eq!(decode("a%GG%20b+%"), "a%GG b+%");
}
