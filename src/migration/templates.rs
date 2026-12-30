//! Normalize imported field syntax, keeping the source text inert.
use crate::productivity::{closing_brace, imported_argument};
use std::collections::BTreeSet;

// Encoding is always performed once by the launcher. Strip only an explicit
// true encoding flag, and only outside a quoted name or default.
fn strip_encoding(tag: &str) -> Option<String> {
    let mut out = String::new();
    let mut in_quotes = false;
    let mut escape = false;
    let mut start = 0;
    let mut removed = false;
    for (i, c) in tag.char_indices().chain(std::iter::once((tag.len(), ' '))) {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if in_quotes => escape = true,
            '"' => in_quotes = !in_quotes,
            ' ' if !in_quotes => {
                let token = &tag[start..i];
                start = i + 1;
                if let Some(("percent-encoded" | "percentEncoded", v)) = token.split_once('=') {
                    if removed || !matches!(v, "true" | "\"true\"") {
                        return None;
                    }
                    removed = true;
                } else if !token.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(token);
                }
            }
            _ => (),
        }
    }
    (!in_quotes).then_some(out)
}

pub(super) fn quicklink(raw: &str) -> Option<String> {
    if raw.len() > 4096 || raw.chars().any(char::is_control) {
        return None;
    }
    let (scheme, mut rest) = raw.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        return None;
    }
    let mut out = format!("{scheme}://");
    let mut in_host = true;
    let mut host_fields = BTreeSet::new();
    let mut names = BTreeSet::new();
    loop {
        let (literal, tail) = rest
            .split_once('{')
            .map_or((rest, None), |(a, b)| (a, Some(b)));
        if literal.contains([' ', '\\', '<', '>', '`', '\'', '"', '}']) {
            return None;
        }
        in_host &= !literal.contains(['/', '?', '#']);
        out.push_str(literal);
        let Some(tail) = tail else { break };
        let end = closing_brace(tail)?;
        let tag = &tail[..end];
        rest = &tail[end + 1..];
        if tag.eq_ignore_ascii_case("query") || tag.eq_ignore_ascii_case("argument") {
            out.push_str("{query}");
            continue;
        }
        let clean = strip_encoding(tag)?;
        let name = imported_argument(&clean)?.to_lowercase();
        if in_host {
            host_fields.insert(name.clone());
            if host_fields.len() > 1 {
                return None;
            }
        }
        if host_fields.contains(&name) {
            out.push_str("{query}");
        } else {
            names.insert(name);
            if names.len() > 3 {
                return None;
            }
            out.push('{');
            out.push_str(&clean);
            out.push('}');
        }
    }
    let authority = out.split_once("://")?.1.split(['/', '?', '#']).next()?;
    if authority.is_empty()
        || authority.starts_with(['.', '-', ':', ']'])
        || authority.contains('@')
        || authority == "{query}"
        || authority.starts_with("{query}:")
    {
        return None;
    }
    let parsed = url::Url::parse(&out).ok()?;
    (parsed.has_host() && parsed.username().is_empty() && parsed.password().is_none())
        .then_some(out)
}

/// Restrict diagnostics to short field expressions. Never echo the URL, an
/// input default or an arbitrary quoted value.
pub(super) fn link_warning(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let mut rest = url;
    while let Some((_, tail)) = rest.split_once('{') {
        let end = closing_brace(tail)?;
        let tag = &tail[..end];
        rest = &tail[end + 1..];
        if tag.eq_ignore_ascii_case("query")
            || tag.eq_ignore_ascii_case("argument")
            || strip_encoding(tag)
                .and_then(|clean| imported_argument(&clean))
                .is_some()
        {
            continue;
        }
        if tag.len() > 46
            || !tag
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_ -|=\"".contains(&c))
        {
            return Some("unsupported placeholder".into());
        }
        if let Some(named) = tag.strip_prefix("argument name=\"")
            && let Some((name, opts)) = named.split_once('"')
        {
            if name.len() > 16 || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return Some("unsupported placeholder".into());
            }
            if !name.is_empty()
                && matches!(
                    opts.trim(),
                    "| raw"
                        | "percentEncoded=false"
                        | "percent-encoded=false"
                        | "percentEncoded=\"false\""
                        | "percent-encoded=\"false\""
                )
            {
                return Some(format!("unsupported placeholder option in {{{tag}}}"));
            }
            if !opts.is_empty() {
                return Some("unsupported placeholder option".into());
            }
        } else if tag.contains('"') || tag.contains('=') {
            return Some("unsupported placeholder".into());
        }
        return Some(format!("unsupported placeholder {{{tag}}}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_field_rewrites_preserve_quoted_data_and_never_expand_on_import() {
        let named = r#"https://example.invalid/{argument name="Owner" percentEncoded=true}/{argument name="Repo" default="a/b"}?q={QUERY}"#;
        let normalized = quicklink(named).unwrap();
        assert_eq!(
            normalized,
            r#"https://example.invalid/{argument name="Owner"}/{argument name="Repo" default="a/b"}?q={query}"#
        );
        assert!(crate::productivity::resolve(&normalized, "test").is_none());
        let mut args = [
            "quicklinks",
            "expand",
            "demo",
            "two words",
            "Owner=sample & trial",
        ]
        .map(String::from);
        let root =
            std::env::temp_dir().join(format!("silex-template-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(
            root.join("quicklinks.tsv"),
            format!("demo\tExample\t{normalized}\tglobe\n"),
        )
        .unwrap();
        assert_eq!(
            crate::productivity::cli(&args, &root).unwrap(),
            "https://example.invalid/sample%20%26%20trial/a%2Fb?q=two%20words"
        );
        args[4] = "Owner={query}".to_owned();
        assert_eq!(
            crate::productivity::cli(&args, &root).unwrap(),
            "https://example.invalid/%7Bquery%7D/a%2Fb?q=two%20words"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn unknown_options_never_echo_values_in_warnings() {
        for tag in [
            "argument token=sample",
            r#"argument name="n" value="sample""#,
        ] {
            let url = format!("https://example.invalid/{{{tag}}}");
            assert!(!link_warning(&url).unwrap().contains("sample"));
        }
    }
    #[test]
    fn authority_and_encoding_guards_reject_unsafe_or_ambiguous_links() {
        for url in [
            "https://{query}/",
            "https://{query}:1234/",
            "https://example.invalid/unquoted space",
            "https://example.invalid/\\other",
            r#"https://example.invalid/{argument name="input" percent-encoded="false"}"#,
            r#"https://example.invalid/{argument name="input" percentEncoded=true percent-encoded=true}"#,
            r#"https://example.invalid/{argument name="one"}/{argument name="two"}/{argument name="three"}/{argument name="four"}"#,
        ] {
            assert!(quicklink(url).is_none());
        }
        assert_eq!(
            quicklink(r#"https://{argument name="org"}.example.invalid/{argument name="Org"}"#)
                .unwrap(),
            "https://{query}.example.invalid/{query}"
        );
        assert_eq!(
            quicklink(r#"https://example.invalid/?q={argument name="a}b"}"#).unwrap(),
            r#"https://example.invalid/?q={argument name="a}b"}"#
        );
    }
}
