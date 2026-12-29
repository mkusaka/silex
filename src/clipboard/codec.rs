//! The 7/9/10/12-column Switchblade clipboard format. Paths are inert data.
use super::{Clip, Kind, LIMIT};
use std::fmt::Write;

pub(super) const HEADER: &str = "SWITCHBLADE_CLIP_V2";

pub(super) fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out
}
fn read(s: &str, cap: usize) -> Option<String> {
    if s.len() > cap * 2 {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let replacement = if c == '\\' {
            match it.peek() {
                Some('n') => Some('\n'),
                Some('r') => Some('\r'),
                Some('t') => Some('\t'),
                Some('\\') => Some('\\'),
                _ => None,
            }
        } else {
            None
        };
        if let Some(x) = replacement {
            out.push(x);
            it.next();
        } else {
            out.push(c);
        }
    }
    (out.len() <= cap).then_some(out)
}
fn number<T: std::str::FromStr>(s: &str, max: usize) -> Option<T> {
    if s.len() > max || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub(super) fn parse(line: &str) -> Option<Clip> {
    let v: Vec<_> = line.split('\t').take(12).collect();
    if !matches!(v.len(), 7 | 9..=12) {
        return None;
    }
    let field = |i: usize| v.get(i).copied().unwrap_or_default();
    let source = |i| {
        if field(i).len() <= 256 {
            read(field(i), 256).unwrap_or_default()
        } else {
            String::new()
        }
    };
    let pinned = match v[0] {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    let magnitude: i64 = number(v[1].strip_prefix('-').unwrap_or(v[1]), 18)?;
    let at = if v[1].starts_with('-') {
        -magnitude
    } else {
        magnitude
    };
    let kind = match v[2] {
        "0" => Kind::Text,
        "1" => Kind::Link,
        "2" => Kind::Code,
        "3" => Kind::Color,
        "4" => Kind::Image,
        _ => return None,
    };
    let w = number(v[3], 10)?;
    let h = number(v[4], 10)?;
    let size = if field(9).is_empty() {
        0
    } else {
        number(field(9), 12)?
    };
    let mut clip = Clip {
        pinned,
        at,
        kind,
        bundle: source(7),
        app: source(8),
        ..Clip::default()
    };
    if kind == Kind::Image {
        if w == 0 || h == 0 {
            return None;
        }
        clip.text = if v[5].starts_with(super::PNG_PREFIX) {
            if v[5].len() > super::PNG_FIELD {
                return None;
            }
            v[5].to_owned()
        } else {
            read(v[5], LIMIT)?
        };
        if clip.text.is_empty() {
            return None;
        }
        clip.width = w;
        clip.height = h;
        clip.bytes = size;
        clip.ocr = v[6].strip_prefix("OCR1:").and_then(|s| read(s, LIMIT));
    } else {
        clip.text = read(v[6], LIMIT)?;
        if clip.text.trim_ascii().is_empty() {
            return None;
        }
        if kind == Kind::Link && v[5].len() <= 8192 && v[5].starts_with("LP1:") {
            clip.link = read(v[5], 8192).unwrap_or_default();
        }
        if v.len() >= 12 {
            clip.rtf = read(v[10], LIMIT).unwrap_or_default();
            clip.html = read(v[11], LIMIT).unwrap_or_default();
        }
    }
    Some(clip)
}

pub(super) fn encode(clip: &Clip, out: &mut String) {
    let image = clip.kind == Kind::Image;
    let path = if image { &clip.text } else { &clip.link };
    write!(
        out,
        "{}\t{}\t{}\t{}\t{}\t{}\t",
        u8::from(clip.pinned),
        clip.at,
        clip.kind as u8,
        clip.width,
        clip.height,
        escaped(path)
    )
    .unwrap();
    if image {
        if let Some(ocr) = &clip.ocr {
            out.push_str("OCR1:");
            out.push_str(&escaped(ocr));
        }
    } else {
        out.push_str(&escaped(&clip.text));
    }
    let rich = !clip.html.is_empty() || !clip.rtf.is_empty();
    if rich || clip.bytes != 0 || !clip.bundle.is_empty() || !clip.app.is_empty() {
        write!(out, "\t{}\t{}", escaped(&clip.bundle), escaped(&clip.app)).unwrap();
        if clip.bytes != 0 {
            write!(out, "\t{}", clip.bytes).unwrap();
        }
        if rich {
            write!(out, "\t\t{}\t{}", escaped(&clip.rtf), escaped(&clip.html)).unwrap();
        }
    }
    out.push('\n');
}
