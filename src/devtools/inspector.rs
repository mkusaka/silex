//! Read-only payload expansion for the root result's inspector.
use super::{Engine, Ipv4Addr, STANDARD, STANDARD_NO_PAD, selection};
use serde_json::Value;

type Fields = Vec<(String, String)>;
pub(super) fn scalar(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

pub fn fields(query: &str) -> Fields {
    let q = query.trim();
    let mut out = Vec::new();
    if q.is_empty() || q.len() > 4096 {
        return out;
    }
    if let Some(items) = crate::answers::inspect(q) {
        return items;
    }
    if let Some(summary) = super::explain(q) {
        out.push(("Summary".into(), summary));
        out.extend(
            ["Minute", "Hour", "Day", "Month", "Weekday"]
                .into_iter()
                .zip(q.split_whitespace())
                .map(|(label, value)| (label.into(), value.into())),
        );
        out.extend(
            super::runs(q, chrono::Utc::now())
                .into_iter()
                .enumerate()
                .map(|(i, t)| (format!("Next run {}", i + 1), t)),
        );
        return out;
    }
    if let Some(items) = super::claims::fields(q) {
        return items;
    }
    if q.starts_with(['{', '[']) {
        match serde_json::from_str::<Value>(q) {
            Ok(Value::Object(o)) => {
                if o.is_empty() {
                    out.push(("(empty)".into(), "{}".into()));
                }
                out.extend(o.into_iter().take(64).map(|(k, v)| (k, scalar(&v))));
            }
            Ok(Value::Array(a)) => {
                if a.is_empty() {
                    out.push(("(empty)".into(), "[]".into()));
                }
                out.extend(
                    a.iter()
                        .enumerate()
                        .take(64)
                        .map(|(i, v)| (format!("[{i}]"), scalar(v))),
                );
            }
            _ => {}
        }
    } else if let Ok(url) = url::Url::parse(q)
        && matches!(url.scheme(), "http" | "https")
        && url.password().is_none()
        && url.username().is_empty()
    {
        out.push(("Scheme".into(), url.scheme().into()));
        out.push((
            "Host".into(),
            url[url::Position::BeforeHost..url::Position::AfterPort].into(),
        ));
        out.push(("Path".into(), selection::decode(url.path())));
        if let Some(fragment) = url.fragment() {
            out.push(("Fragment".into(), selection::decode(fragment)));
        }
        out.extend(
            url.query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned())),
        );
    } else if let Some((host, prefix)) = q.split_once('/')
        && let Ok(addr) = host.parse::<Ipv4Addr>()
        && let Ok(bits @ 0..=32) = prefix.parse::<u32>()
    {
        let mask = u32::MAX.checked_shl(32 - bits).unwrap_or_default();
        let network = u32::from(addr) & mask;
        let end = network | !mask;
        let offset = u32::from(bits < 31);
        for (label, address) in [
            ("Network", network),
            ("Broadcast", end),
            ("Netmask", mask),
            ("Wildcard", !mask),
            ("First host", network + offset),
            ("Last host", end - offset),
        ] {
            out.push((label.into(), Ipv4Addr::from(address).to_string()));
        }
        out.push(("Addresses".into(), (1_u64 << (32 - bits)).to_string()));
    } else if let Some(text) = q.strip_prefix("unb64 ")
        && let Ok(bytes) = STANDARD
            .decode(text)
            .or_else(|_| STANDARD_NO_PAD.decode(text))
    {
        out.push(("Bytes".into(), bytes.len().to_string()));
        out.push((
            "Hex".into(),
            bytes
                .iter()
                .take(64)
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
        ));
        if let Ok(decoded) = String::from_utf8(bytes) {
            out.push(("UTF-8".into(), decoded));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_fields_keep_copy_values_and_bounds() {
        assert_eq!(
            fields(r#"["東京",{"a":1},null]"#),
            [
                ("[0]".into(), "東京".into()),
                ("[1]".into(), r#"{"a":1}"#.into()),
                ("[2]".into(), "null".into())
            ]
        );
        assert_eq!(
            fields(&serde_json::json!(vec![0; 100]).to_string()).len(),
            64
        );
        assert!(fields("{bad}").is_empty());
        assert_eq!(fields("{}")[0].1, "{}");
    }
    #[test]
    fn url_decoding_distinguishes_literal_plus_and_query_space() {
        let data = fields("https://example.org:8080/a+b%20c?x=a+b&x=%2B#%E6%97%A5");
        assert_eq!(data[1].1, "example.org:8080");
        assert_eq!(data[2].1, "/a+b c");
        assert_eq!(data[3].1, "日");
        assert_eq!(data[4].1, "a b");
        assert_eq!(data[5].1, "+");
        assert!(fields("https://user@example.org/").is_empty());
    }
    #[test]
    fn edge_masks_and_binary_payload() {
        assert_eq!(fields("192.0.2.3/0")[6].1, "4294967296");
        assert_eq!(fields("192.0.2.3/31")[4].1, "192.0.2.2");
        assert_eq!(fields("192.0.2.3/32")[5].1, "192.0.2.3");
        assert!(fields("192.0.2.3/33").is_empty());
        let data = fields("unb64 /w==");
        assert_eq!(data.len(), 2);
        assert_eq!(data[1].1, "FF");
    }
}

#[test]
fn contrast_preserves_uncomposited_channels() {
    let items = fields("#FF000080 on #FFF");
    assert_eq!(items[0].1, "#FF000080");
    assert_eq!(items[4].1, items[6].1);
    assert_ne!(items[5].1, items[6].1);
}
