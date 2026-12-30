//! Contextual transformations never rewrite the source history entry.
use super::{Clip, Kind, actions::Action};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Transform {
    CleanLink,
    PrettyJson,
    SingleLine,
    Trim,
    Title,
    Upper,
    Lower,
}

pub(super) fn append_actions(clip: &Clip, items: &mut Vec<(Action, &'static str)>) {
    use Transform::*;
    let mut push = |transform, paste, copy| {
        items.push((
            Action::Transform(transform),
            if crate::clipboard_os::SUPPORTED {
                paste
            } else {
                copy
            },
        ))
    };
    if clip.kind == Kind::Link && clean_url(&clip.text).is_some() {
        push(
            CleanLink,
            "Paste Clean URL (Strip Tracking)",
            "Copy Clean URL (Strip Tracking)",
        );
    }
    if is_json(&clip.text) {
        push(PrettyJson, "Paste Pretty JSON", "Copy Pretty JSON");
    }
    if clip.text.contains('\n') {
        push(SingleLine, "Paste as Single Line", "Copy as Single Line");
    }
    push(Trim, "Paste Trimmed", "Copy Trimmed");
    push(Title, "Paste Title Case", "Copy Title Case");
    push(Upper, "Paste UPPERCASE", "Copy UPPERCASE");
    push(Lower, "Paste lowercase", "Copy lowercase");
}

impl Transform {
    pub(super) fn apply(self, text: &str) -> Option<String> {
        let result = match self {
            Self::CleanLink => clean_url(text)?,
            Self::PrettyJson => pretty_json(text)?,
            Self::SingleLine => text.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
            Self::Trim => text
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_owned(),
            Self::Title => {
                let mut first = true;
                text.chars()
                    .map(|c| {
                        if c.is_ascii_alphabetic() {
                            let next = if first {
                                c.to_ascii_uppercase()
                            } else {
                                c.to_ascii_lowercase()
                            };
                            first = false;
                            next
                        } else {
                            if !c.is_ascii_digit() && c != '\'' {
                                first = true;
                            }
                            c
                        }
                    })
                    .collect()
            }
            Self::Upper => text.to_ascii_uppercase(),
            Self::Lower => text.to_ascii_lowercase(),
        };
        (!result.is_empty()).then_some(result)
    }
}

fn tracking(pair: &str) -> bool {
    let Some((key, _)) = url::form_urlencoded::parse(pair.as_bytes()).next() else {
        return false;
    };
    let key = key.to_ascii_lowercase();
    key.starts_with("utm_")
        || matches!(
            key.as_str(),
            "fbclid"
                | "gclid"
                | "dclid"
                | "msclkid"
                | "mc_cid"
                | "mc_eid"
                | "igsh"
                | "igshid"
                | "si"
                | "_hsenc"
                | "_hsmi"
                | "ref_src"
                | "ref_url"
        )
}

// Preserve unrecognized pairs byte-for-byte, including malformed percent escapes.
fn clean_url(raw: &str) -> Option<String> {
    let text = raw.trim();
    if !text
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        && !text
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    let (main, fragment) = text.split_at(text.find('#').unwrap_or(text.len()));
    let (base, query) = main.split_once('?')?;
    let mut changed = false;
    let mut output = base.to_owned();
    let mut separator = '?';
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if tracking(pair) {
            changed = true;
            continue;
        }
        output.push(separator);
        output.push_str(pair);
        separator = '&';
    }
    output.push_str(fragment);
    changed.then_some(output)
}

fn is_json(raw: &str) -> bool {
    let s = raw.trim();
    s.len() <= 32_768
        && s.starts_with(['[', '{'])
        && serde_json::from_str::<serde_json::Value>(s).is_ok()
}

/// Validate first, then only change whitespace. Serializing a Value can reorder
/// keys, replace duplicate keys and change the spelling of a number or escape.
fn pretty_json(raw: &str) -> Option<String> {
    if !is_json(raw) {
        return None;
    }
    let mut output = String::with_capacity(raw.len());
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    let mut chars = raw.chars().peekable();
    let newline = |s: &mut String, depth: usize| {
        s.push('\n');
        s.extend(std::iter::repeat_n(' ', 2 * depth.min(16)));
    };
    while let Some(c) = chars.next() {
        if quoted {
            output.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                output.push(c);
            }
            '{' | '[' => {
                output.push(c);
                depth += 1;
                while chars.next_if(|c| c.is_ascii_whitespace()).is_some() {}
                if !matches!(chars.peek(), Some(']' | '}')) {
                    newline(&mut output, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                if !output.ends_with(['[', '{']) {
                    newline(&mut output, depth);
                }
                output.push(c);
            }
            ',' => {
                output.push(c);
                newline(&mut output, depth);
            }
            ':' => output.push_str(": "),
            _ if c.is_whitespace() => {}
            _ => output.push(c),
        }
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracking_keys_are_decoded_once_and_fragments_stay_intact() {
        for (raw, expected) in [
            (
                "https://example.org/?q=tea&utm%5Fsource&%66bclid",
                "https://example.org/?q=tea",
            ),
            (
                "https://example.org/?UTM%5fmedium=email&%5Fhsenc=1#faq?si=7",
                "https://example.org/#faq?si=7",
            ),
            (
                "http://example.org/?foo%5Fbar=1&bad%ZZ=2&utm%5Fsource=x",
                "http://example.org/?foo%5Fbar=1&bad%ZZ=2",
            ),
            ("https://example.org/?si=7#faq", "https://example.org/#faq"),
        ] {
            assert_eq!(clean_url(raw).as_deref(), Some(expected));
        }
        for raw in [
            "https://example.org/#faq?si=7",
            "https://example.org/?utm%255Fsource=x",
            "file://host/?utm_id=secret",
        ] {
            assert!(clean_url(raw).is_none());
        }
    }
    #[test]
    fn json_preserves_duplicate_keys_numbers_strings_and_empty_containers() {
        let raw = r#"{"z":1e-3,"z":[2,3],"a":"x\",y\\","empty": { }}"#;
        assert_eq!(
            pretty_json(raw).unwrap(),
            r#"{
  "z": 1e-3,
  "z": [
    2,
    3
  ],
  "a": "x\",y\\",
  "empty": {}
}"#
        );
        for invalid in [
            "{unquoted: 1}",
            "[1, 2,",
            "true",
            &format!("[{}]", "0,".repeat(16384)),
        ] {
            assert!(pretty_json(invalid).is_none());
        }
    }
    #[test]
    fn preserve_non_ascii_letters_apostrophes_digits_and_blank_lines() {
        use Transform::*;
        assert_eq!(
            SingleLine.apply("  hello\n world\t! ").unwrap(),
            "hello world !"
        );
        assert_eq!(
            Trim.apply("\n  foo  \r\n  \n bar \n").unwrap(),
            "foo\n\nbar"
        );
        assert_eq!(
            Title.apply("don't STOP メモ a1BC").unwrap(),
            "Don't Stop メモ A1bc"
        );
        assert_eq!(Upper.apply("café").unwrap(), "CAFé");
        assert_eq!(Lower.apply("ÖFFNEN").unwrap(), "Öffnen");
        assert_eq!(Trim.apply(" \n "), None);
    }
}
