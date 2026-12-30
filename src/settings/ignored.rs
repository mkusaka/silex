//! The clipboard editor and control protocol use identical entry normalization.
pub const MAX_BYTES: usize = 128;
pub const MAX_ENTRIES: usize = 64;

pub fn normalize(key: &str, item: &str) -> Result<String, String> {
    let item = item.trim();
    Ok(match key {
        "clipboard.ignored_apps" => {
            let lower = item.to_lowercase();
            if lower.is_empty() || lower.len() > MAX_BYTES || lower.chars().any(char::is_control) {
                return Err(format!(
                    "invalid value for {key}: each entry must be 1..128 bytes with no tabs or newlines"
                ));
            }
            lower
        }
        "clipboard.ignored_patterns" => {
            let pattern = item.replace(['\t', '\r', '\n'], "");
            let pattern = pattern.trim();
            let body = pattern
                .strip_prefix("(?i)")
                .or_else(|| pattern.strip_prefix("i:"))
                .unwrap_or(pattern);
            let body = body.strip_prefix('^').unwrap_or(body);
            if pattern.len() > MAX_BYTES
                || body
                    .strip_suffix('$')
                    .unwrap_or(body)
                    .trim_ascii()
                    .is_empty()
            {
                return Err(format!(
                    "invalid value for {key}: each pattern must be non-empty (1..128 bytes)"
                ));
            }
            pattern.to_owned()
        }

        _ => return Err("Unknown clipboard exclusion".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_identifiers_are_lowercase_and_bounded_after_normalization() {
        let app = |s: &str| normalize("clipboard.ignored_apps", s);
        assert_eq!(app(" Editor.APP ").unwrap(), "editor.app");
        assert!(app("a\tb").is_err());
        assert!(app(" ").is_err());
        assert!(app(&"é".repeat(64)).is_ok());
        assert!(app(&"é".repeat(65)).is_err());
    }
    #[test]
    fn patterns_keep_case_and_require_a_body_after_flags_and_anchors() {
        let pattern = |s: &str| normalize("clipboard.ignored_patterns", s);
        assert_eq!(pattern(" (?i)^One\tTwo\r\n$ ").unwrap(), "(?i)^OneTwo$");
        for invalid in ["", "   ", "i:^$", "(?i)^  $", "(?i)$", "^"] {
            assert!(pattern(invalid).is_err());
        }
        assert!(pattern(&"x".repeat(129)).is_err());
        assert_eq!(pattern("i:secret*").unwrap(), "i:secret*");
    }
}
