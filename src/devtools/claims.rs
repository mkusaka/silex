//! Offline parsing only. Claims are untrusted display data.
use super::{Engine, Row, answer};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::{Map, Value};

fn decode(s: &str) -> Option<String> {
    String::from_utf8(
        URL_SAFE_NO_PAD
            .decode(s)
            .or_else(|_| URL_SAFE.decode(s))
            .ok()?,
    )
    .ok()
}

struct Parts<'a> {
    header: &'a str,
    raw: String,
    claims: Map<String, Value>,
    signature: &'a str,
}

fn parts(q: &str) -> Option<Parts<'_>> {
    if !q.starts_with("eyJ") || !(20..=4096).contains(&q.len()) {
        return None;
    }
    let mut sections = q.split('.');
    let header = sections.next()?;
    let raw = decode(sections.next()?)?;
    let signature = sections.next()?;
    if sections.next().is_some() || !raw.starts_with('{') {
        return None;
    }
    Some(Parts {
        header,
        claims: serde_json::from_str(&raw).ok()?,
        raw,
        signature,
    })
}

pub(super) fn preview(q: &str) -> Option<Row> {
    let data = parts(q)?;
    let expiry = data
        .claims
        .get("exp")
        .and_then(Value::as_i64)
        .and_then(chrono::DateTime::from_timestamp_secs)
        .map_or_else(
            || "No exp claim".to_owned(),
            |t| {
                format!(
                    "{} {}",
                    if t < chrono::Utc::now() {
                        "Expired"
                    } else {
                        "Expires"
                    },
                    t.format("%F %T UTC")
                )
            },
        );
    Some(answer(
        format!("JWT · {expiry}"),
        "Unverified · Tab to inspect · Enter to copy payload",
        data.raw,
    ))
}

pub(super) fn fields(q: &str) -> Option<Vec<(String, String)>> {
    let data = parts(q)?;
    let mut out = vec![];
    let header = decode(data.header)
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    for (mut obj, preferred, limit) in [
        (header, &["alg", "typ", "kid"][..], 12),
        (
            data.claims,
            &["sub", "iss", "aud", "iat", "nbf", "exp"][..],
            32,
        ),
    ] {
        for &key in preferred {
            if let Some(v) = obj.remove(key) {
                out.push((key.to_owned(), super::inspector::scalar(&v)));
            }
        }
        out.extend(
            obj.into_iter()
                .take(limit - out.len())
                .map(|(k, v)| (k, super::inspector::scalar(&v))),
        );
    }
    if !data.signature.is_empty() {
        out.push(("sig".into(), data.signature.into()));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(payload: &str) -> String {
        format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(r#"{"typ":"fixture","alg":"example"}"#),
            URL_SAFE_NO_PAD.encode(payload)
        )
    }
    #[test]
    fn preview_keeps_claim_values_out_of_search_labels() {
        let payload = r#"{"exp":123,"sub":"例","aud":["sample"]}"#;
        let input = sample(payload);
        let app = crate::Launcher::new(std::path::PathBuf::new(), true);
        assert!(app.fallback_rows(&input, 10).is_empty());
        assert!(app.fallback_rows(&(input.clone() + "a.b"), 10).is_empty());
        let row = crate::devtools::row(&input).unwrap();
        assert!(row.title.starts_with("JWT · Expired"));
        assert!(!row.title.contains("例") && row.detail.contains("Unverified"));
        assert!(matches!(row.action,crate::Action::Copy(s) if s==payload));
        let fields = crate::devtools::fields(&input);
        assert_eq!(fields[0].0, "alg");
        assert_eq!(fields[2].1, "例");
        assert_eq!(fields[4].1, "123");
        assert!(preview(&sample("[]")).is_none());
        assert!(preview(&(input + "a.b")).is_none());
    }
}
