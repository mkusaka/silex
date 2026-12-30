//! Anomaly Release Protocol v1 metadata, scoped to direct desktop installations.
//! This parser cannot authenticate a manifest. The host verifies the exact bytes.
use serde_json::Value;
use std::collections::HashSet;

pub(super) const MAX_SAFE: u64 = (1 << 53) - 1;
const MAX_ARTIFACT: u64 = 8 << 30;
pub(super) const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub sequence: u64,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    pub rollout: u8,
    pub required: bool,
}

// Every unquoted colon in valid JSON denotes an object member. Value
// collapses repeated decoded keys, strictly reducing the total member count.
// Check after parsing to reject duplicates even inside unknown extensions.
fn unique_keys(text: &str, value: &Value) -> bool {
    fn members(v: &Value) -> usize {
        match v {
            Value::Object(obj) => obj.len() + obj.values().map(members).sum::<usize>(),
            Value::Array(items) => items.iter().map(members).sum(),
            _ => 0,
        }
    }
    let mut quoted = false;
    let mut escaped = false;
    let mut count = 0;
    for byte in text.bytes() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b':' if !quoted => count += 1,
            _ => {}
        }
    }
    count == members(value)
}

fn name(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() <= 32
            && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

pub(super) fn target_name(s: &str) -> bool {
    s.len() <= 64
        && s.split('-').enumerate().all(|(i, part)| {
            i < 4
                && !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || (i > 0 && b == b'_'))
        })
}

fn number(s: &str) -> bool {
    (s.len() == 1 || !s.starts_with('0'))
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u64>().is_ok_and(|n| n <= MAX_SAFE)
}

fn version(s: &str) -> bool {
    let (core, pre) = s.split_once('-').map_or((s, None), |(c, p)| (c, Some(p)));
    s.len() <= 128
        && core.split('.').count() == 3
        && core.split('.').all(number)
        && pre.is_none_or(|tag| {
            tag.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && (!part.bytes().all(|b| b.is_ascii_digit()) || number(part))
            })
        })
}

fn field(s: &str, limit: usize, spaces: bool) -> bool {
    !s.is_empty()
        && s.len() <= limit
        && !s
            .bytes()
            .any(|b| b.is_ascii_control() || (!spaces && b == b' '))
}

fn notes(s: &str) -> bool {
    field(s, 2048, false)
        && s.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split('/').next().unwrap_or_default();
            host.as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && !host.contains(['?', '#'])
        })
}

fn signatures<'a>(nodes: impl IntoIterator<Item = &'a Value>) -> bool {
    let mut seen = None;
    for value in nodes {
        for key in ["signature", "ed25519_sig"] {
            if let Some(v) = value.get(key) {
                let Some(s) = v.as_str().filter(|s| s.len() <= 256) else {
                    return false;
                };
                if seen.replace(s).is_some_and(|prev| prev != s) {
                    return false;
                }
            }
        }
    }
    true
}

fn distributions(value: &Value) -> bool {
    let mut kinds = HashSet::new();
    value.as_array().is_some_and(|items| {
        items.len() <= 32
            && items.iter().all(|v| {
                let Some(kind) = name(&v["kind"]) else {
                    return false;
                };
                kinds.insert(kind)
                    && (kind == "direct"
                        || (v
                            .get("version")
                            .is_none_or(|x| x.as_str().is_some_and(version))
                            && v.get("command")
                                .is_none_or(|x| x.as_str().is_some_and(|s| field(s, 512, true)))
                            && [
                                "package",
                                "formula",
                                "cask",
                                "id",
                                "bucket",
                                "attribute",
                                "repository",
                            ]
                            .iter()
                            .all(|key| {
                                v.get(*key).is_none_or(|x| {
                                    x.as_str().is_some_and(|s| field(s, 256, false))
                                })
                            })))
            })
    })
}

fn valid_target(value: &Value, app: &str) -> bool {
    let Some(hash) = value["sha256"].as_str() else {
        return false;
    };
    let Some(path) = value["url"].as_str() else {
        return false;
    };
    let prefix = format!("/release/{app}/files/{hash}/");
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && path.strip_prefix(&prefix).is_some_and(|file| {
            file.len() <= 200
                && file
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                && file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        })
        && value["size"].as_u64().is_some_and(|n| n <= MAX_ARTIFACT)
        && signatures([value])
}

pub fn parse(text: &str, app: &str, channel: &str, target: &str) -> Result<Release, String> {
    if text.len() > MAX_BYTES {
        return Err("Manifest exceeds 1 MiB".into());
    }
    let root: Value = serde_json::from_str(text).map_err(|_| "Invalid release JSON")?;
    if !unique_keys(text, &root)
        || root["schema"].as_u64() != Some(1)
        || name(&root["app"]) != Some(app)
        || name(&root["artifact"]) != Some("desktop")
        || name(&root["channel"]) != Some(channel)
        || !root["published_at"]
            .as_str()
            .is_some_and(|s| s.len() <= 2048)
    {
        return Err("Invalid release identity".into());
    }
    let sequence = root["sequence"]
        .as_u64()
        .filter(|n| (1..=MAX_SAFE).contains(n))
        .ok_or("Invalid release sequence")?;
    let rel = &root["release"];
    if !signatures([&root, rel])
        || rel
            .get("notes_url")
            .is_some_and(|x| !x.as_str().is_some_and(notes))
        || !distributions(&rel["distributions"])
    {
        return Err("Invalid release metadata".into());
    }
    let version = rel["version"]
        .as_str()
        .filter(|s| version(s))
        .ok_or("Invalid release version")?;
    let rollout = rel["rollout_percent"]
        .as_u64()
        .filter(|&n| n <= 100)
        .ok_or("Invalid rollout")? as u8;
    let required = match rel.get("required") {
        Some(Value::Bool(r)) => *r,
        None => false,
        _ => return Err("Invalid required flag".into()),
    };
    let targets = rel["targets"]
        .as_object()
        .ok_or("Missing release targets")?;
    if targets.len() > 64
        || !targets
            .iter()
            .all(|(k, v)| target_name(k) && valid_target(v, app))
    {
        return Err("Invalid release targets".into());
    }
    let selected = targets.get(target).ok_or("No matching release target")?;
    Ok(Release {
        version: version.into(),
        sequence,
        rollout,
        required,
        sha256: selected["sha256"].as_str().ok_or("Missing digest")?.into(),
        url: selected["url"].as_str().ok_or("Missing URL")?.into(),
        size: selected["size"].as_u64().ok_or("Missing size")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        let hash = "ab".repeat(32);
        json!({
            "schema": 1, "app": "silex", "artifact": "desktop", "channel": "dev", "sequence": 42,
            "published_at": "2026-12-01T00:00:00Z",
            "release": {
                "version":"1.0.0-dev.12", "rollout_percent":20,"required":false,
                "targets": {"linux-x64": {
                    "url": format!("/release/silex/files/{hash}/silex.tar.gz"),
                    "size": 11, "sha256": hash
                }},
                "distributions":[{"kind":"direct"},{"kind":"brew","formula":"silex","command":"brew upgrade silex"}]
            }
        })
    }

    fn read(text: &str) -> Result<Release, String> {
        parse(text, "silex", "dev", "linux-x64")
    }

    #[test]
    fn direct_target_binds_app_artifact_channel_and_platform() {
        let text = fixture().to_string();
        let r = read(&text).unwrap();
        assert_eq!((r.sequence, r.rollout, r.size), (42, 20, 11));
        assert!(!r.required);
        assert_eq!(r.version, "1.0.0-dev.12");
        assert_eq!(r.sha256, "ab".repeat(32));
        for (app, channel, target) in [
            ("other", "dev", "linux-x64"),
            ("silex", "stable", "linux-x64"),
            ("silex", "dev", "macos-arm64"),
        ] {
            assert!(parse(&text, app, channel, target).is_err());
        }
        assert!(read(&text.replace("desktop", "cli")).is_err());
    }

    #[test]
    fn rejects_duplicate_keys_in_extensions_and_escaped_aliases() {
        let text = fixture().to_string();
        for prefix in [
            r#"{"schema":1,"#,
            r#"{"sch\u0065ma":1,"#,
            r#"{"other":[{"x":0,"x":1}],"#,
        ] {
            assert!(read(&text.replacen('{', prefix, 1)).is_err());
        }
        let mut root = fixture();
        root["extension"] = json!([{"x:y": "a:\"b\\:c"}]);
        read(&root.to_string()).unwrap();
    }

    #[test]
    fn validates_even_unselected_targets() {
        let mut root = fixture();
        let item = root["release"]["targets"]["linux-x64"].clone();
        for field in ["sha256", "size", "url", "signature"] {
            let mut other = item.clone();
            other[field] = Value::Null;
            root["release"]["targets"]["windows-x64"] = other;
            assert!(read(&root.to_string()).is_err());
        }
        for suffix in [
            "../bad",
            "empty/",
            "bad?query",
            ".abc",
            "x%2fy",
            "wow space",
        ] {
            assert!(read(&fixture().to_string().replace("silex.tar.gz", suffix)).is_err());
        }
        assert!(read(&fixture().to_string().replace("/files/", "/other/")).is_err());
    }

    #[test]
    fn rejects_malformed_numbers_versions_and_distribution_fields() {
        for (pointer, invalid) in [
            ("/sequence", json!(0)),
            ("/sequence", json!(MAX_SAFE + 1)),
            ("/sequence", json!(1.0)),
            ("/release/version", json!("1.0.00")),
            ("/release/version", json!("1.2.3-x.001")),
            ("/release/version", json!("1.2.3+build")),
            ("/release/required", json!(0)),
            ("/release/rollout_percent", json!(101)),
            ("/release/rollout_percent", json!(-1)),
            ("/release/distributions/1/kind", json!("direct")),
            ("/release/distributions/1/command", json!("a\nb")),
            ("/release/distributions/1/formula", json!("a b")),
            ("/release/targets/linux-x64/size", json!(MAX_ARTIFACT + 1)),
        ] {
            let mut root = fixture();
            *root.pointer_mut(pointer).unwrap() = invalid;
            assert!(read(&root.to_string()).is_err(), "{pointer}");
        }
    }

    #[test]
    fn signatures_must_agree_and_notes_must_use_https() {
        let mut root = fixture();
        root["release"]["targets"]["linux-x64"]["signature"] = json!("target");
        root["signature"] = json!("root");
        root["release"]["ed25519_sig"] = json!("root");
        root["release"]["notes_url"] = json!("https://example.invalid/notes?id=1");
        read(&root.to_string()).unwrap();
        root["release"]["notes_url"] = json!("http://example.invalid");
        assert!(read(&root.to_string()).is_err());
        root["release"]["notes_url"] = json!("https://example.invalid");
        root["signature"] = json!("disagree");
        assert!(read(&root.to_string()).is_err());
    }

    #[test]
    fn accepts_exact_limits_and_rejects_extra_members() {
        let mut root = fixture();
        root["sequence"] = json!(MAX_SAFE);
        let rel = &mut root["release"];
        rel["rollout_percent"] = json!(100);
        rel["version"] = json!(format!("0.1.{MAX_SAFE}-beta.{MAX_SAFE}"));
        rel["targets"]["linux-x64"]["size"] = json!(MAX_ARTIFACT);
        let item = rel["targets"]["linux-x64"].clone();
        for i in 1..64 {
            rel["targets"][format!("system-{i}")] = item.clone();
        }
        rel["distributions"] = json!([]);
        read(&root.to_string()).unwrap();
        root["release"]["distributions"] = Value::Array(
            (0..32)
                .map(|i| json!({"kind": format!("manager-{i}")}))
                .collect(),
        );
        let release = read(&root.to_string()).unwrap();
        assert_eq!(release.size, MAX_ARTIFACT);
        assert_eq!(release.sequence, MAX_SAFE);
        root["release"]["distributions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"direct"}));
        assert!(read(&root.to_string()).is_err());
        root["release"]["distributions"] = json!([]);
        root["release"]["targets"]["extra"] = item;
        assert!(read(&root.to_string()).is_err());
    }
}
