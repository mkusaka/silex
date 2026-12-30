//! Decode the CLI and MCP wire formats before the shared settings transaction.
use crate::settings::registry;
use serde_json::{Value, json};
use std::path::Path;

fn entries(key: &str, raw: Value) -> Result<Value, String> {
    let items = match raw {
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() || (key == "search.fallbacks" && text.eq_ignore_ascii_case("none")) {
                vec![]
            } else if text.starts_with('[') {
                serde_json::from_str::<Vec<Value>>(text)
                    .map_err(|_| format!("invalid value for {key}: malformed JSON string array"))?
            } else {
                text.split(',').map(|s| json!(s.trim())).collect()
            }
        }
        Value::Array(items) => items,
        _ => {
            return Err(format!(
                "invalid value for {key}: expected a list of strings or a comma-separated string"
            ));
        }
    };
    // Decode the complete array before validating any individual member.
    if items.iter().any(|item| !item.is_string()) {
        return Err(format!(
            "invalid value for {key}: every list element must be a string"
        ));
    }
    let mut values = Vec::<String>::new();
    for item in items {
        let item = item
            .as_str()
            .ok_or_else(|| format!("invalid value for {key}: every list element must be a string"))?
            .trim();
        let normalized = match key {
            "clipboard.ignored_apps" => {
                let lower = item.to_lowercase();
                if lower.is_empty() || lower.len() > 128 || lower.chars().any(char::is_control) {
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
                if pattern.len() > 128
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
            "search.fallbacks" => {
                let lower = item.to_lowercase();
                if lower.is_empty() || lower.bytes().any(|b| b.is_ascii_whitespace()) {
                    return Err(format!(
                        "invalid value for {key}: expected quicklink keywords (ql:<keyword>) or 'ai' without spaces"
                    ));
                }
                match lower.as_str() {
                    "ai" | "ask" | "cmd:chat" => "cmd:chat".into(),
                    _ if !lower.contains(':') => format!("ql:{lower}"),
                    _ if lower.starts_with("ql:") && lower.len() > 3 => lower,
                    _ => return Err("invalid fallback key".into()),
                }
            }
            "extensions.disabled"
                if item.starts_with("ext:")
                    && item.len() > 4
                    && !item.bytes().any(|b| b.is_ascii_whitespace()) =>
            {
                item.to_owned()
            }
            "extensions.disabled" => {
                return Err(format!(
                    "invalid value for {key}: '{item}' must start with 'ext:' and contain no spaces"
                ));
            }
            _ => return Err(format!("invalid value for {key}")),
        };
        if !values.contains(&normalized) {
            if key.starts_with("clipboard.") && values.len() >= 64 {
                return Err(format!(
                    "invalid value for {key}: at most 64 entries are allowed"
                ));
            }
            if values.len() >= 1024 || normalized.len() > 1024 {
                return Err(format!("invalid value for {key}"));
            }
            values.push(normalized);
        }
    }
    Ok(json!(values))
}
fn normalize(key: &str, value: Value) -> Result<Value, String> {
    let key = key.trim();
    let spec = registry::writable_spec(key)?;
    let text = value.as_str().unwrap_or_default().trim();
    let lower = text.to_ascii_lowercase();
    match spec["type"].as_str() {
        Some("list") => entries(key, value),
        Some("bool") => match (value.as_bool(), lower.as_str()) {
            (Some(b), _) => Ok(json!(b)),
            (_, "true") => Ok(json!(true)),
            (_, "false") => Ok(json!(false)),
            _ => Err(format!("invalid value for {key}: expected true or false")),
        },
        Some("int") => {
            let n = value
                .as_u64()
                .or_else(|| {
                    value
                        .as_f64()
                        .filter(|n| *n >= 0.0 && n.fract() == 0.0)
                        .map(|n| n as u64)
                })
                .or_else(|| {
                    text.bytes()
                        .all(|b| b.is_ascii_digit())
                        .then(|| text.parse().ok())
                        .flatten()
                });
            n.filter(|&n| n <= 64)
                .map(Value::from)
                .ok_or_else(|| format!("invalid value for {key}: expected an integer from 0 to 64"))
        }
        Some("enum") => {
            let allowed = spec["allowed"].as_array().ok_or("missing enum values")?;
            let choices = || {
                allowed
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let raw = match &value {
                Value::String(_) => text.to_lowercase(),
                Value::Number(n)
                    if key == "clipboard.max_items"
                        && n.as_f64().is_some_and(|v| {
                            (0.0..=u32::MAX as f64).contains(&v) && v.fract() == 0.0
                        }) =>
                {
                    (n.as_f64().unwrap_or_default() as u32).to_string()
                }
                Value::Number(n) => {
                    return Err(format!(
                        "invalid value for {key}: '{n}' (allowed: {})",
                        choices()
                    ));
                }
                _ => {
                    return Err(format!(
                        "invalid value for {key}: expected one of {}",
                        choices()
                    ));
                }
            };
            if allowed
                .iter()
                .any(|entry| entry.as_str() == Some(raw.as_str()))
            {
                Ok(Value::String(raw))
            } else {
                Err(format!(
                    "invalid value for {key}: '{raw}' (allowed: {})",
                    choices()
                ))
            }
        }
        Some("string") if key == "default_currency" => {
            let code = value.as_str().ok_or("invalid value for default_currency: expected a 3-letter ISO fiat currency code")?.trim().to_ascii_uppercase();
            if code.len() != 3
                || !code.bytes().all(|b| b.is_ascii_uppercase())
                || matches!(code.as_str(), "XXX" | "XTS")
            {
                return Err("invalid value for default_currency: expected a 3-letter ISO fiat currency code (for example USD, EUR, PLN)".into());
            }
            Ok(json!(code))
        }
        Some("string") if key == "summon_hotkey" => {
            let raw=value.as_str().ok_or("invalid value for summon_hotkey: expected auto or a shortcut chord (e.g. cmd+space, opt+space, ctrl+space, cmd+shift+space)")?;
            if raw.contains(['\n', '\r', '\t']) {
                return Err(
                    "invalid value for summon_hotkey: must not contain control whitespace".into(),
                );
            }
            crate::settings::chord::slug(text,cfg!(windows)).map(Value::String).map_err(|_| format!("invalid value for summon_hotkey: '{raw}' (expected auto, cmd+space, opt+space, ctrl+space, or a valid chord like cmd+shift+space)"))
        }
        Some("string") if value.is_string() => match key {
            "opencode.url" => {
                let endpoint = text.trim_end_matches('/');
                if endpoint.split_once("://").is_some_and(|(_, rest)| {
                    rest.split(['/', '?', '#'])
                        .next()
                        .is_some_and(|host| host.contains('@'))
                }) {
                    return Err("invalid value for opencode.url: credentials in URL are rejected; use 'switchblade ctl opencode-password' to set or clear the OpenCode server password".into());
                }
                crate::services::Provider::opencode(endpoint.into(), String::new()).map_err(
                    |_| "invalid value for opencode.url: expected http:// or https:// host",
                )?;
                Ok(json!(endpoint))
            }
            "opencode.ai_model" => {
                if text.is_empty()
                    || crate::services::Provider::opencode(String::new(), text.into()).is_err()
                {
                    return Err("Enter provider/model or provider/model#variant without spaces (up to 200 bytes). Use 'config reset opencode.ai_model' to clear.".into());
                }
                Ok(json!(text))
            }
            _ => Ok(json!(text)),
        },
        _ => Ok(value),
    }
}

pub(super) fn command(
    config: &Path,
    demo: bool,
    op: &str,
    fields: &[String],
) -> Result<Value, String> {
    if !demo
        && matches!(op, "set" | "set-json")
        && let [key, raw] = fields
    {
        let typed = if op == "set-json" {
            serde_json::from_str(raw).map_err(|_| "invalid setting")?
        } else {
            json!(raw)
        };
        let normalized = normalize(key, typed)?;
        return registry::command(
            config,
            demo,
            "set-json",
            &[key.clone(), normalized.to_string()],
        );
    }
    registry::command(config, demo, op, fields)
}

/// Offline compatibility response only. Do not contact or discover a server.
pub(super) fn opencode_url(config: &Path, args: &[String]) -> Result<Value, String> {
    const DEFAULT: &str = "http://127.0.0.1:49374";
    const INVALID: &str = "invalid OpenCode URL: expected http:// or https:// host";
    let key = "opencode.url".to_owned();
    let offered = match args {
        [] => None,
        [op] if op == "get" => None,
        [op] if matches!(op.as_str(), "reset" | "default" | "clear") => Some(""),
        [op, raw] if op == "set" => Some(raw.trim()),
        [raw] if raw != "set" => Some(raw.trim()),
        _ => return Err("expected get, set URL or reset".into()),
    };
    let result = match offered {
        None => command(config, false, "get", &[key])?,
        Some("" | "reset" | "default") => command(config, false, "reset", &[key])?,
        Some(raw) => {
            let endpoint = raw.trim_end_matches('/');
            if endpoint.split_once("://").is_some_and(|(_, rest)| {
                rest.split(['/', '?', '#'])
                    .next()
                    .is_some_and(|s| s.contains('@'))
            }) {
                return Err(
                    "invalid OpenCode URL: credentials in URL are rejected; use opencode-password"
                        .into(),
                );
            }
            if !endpoint.starts_with("https://") && !endpoint.starts_with("http://") {
                return Err(INVALID.into());
            }
            crate::services::Provider::opencode(endpoint.into(), String::new())
                .map_err(|_| INVALID)?;
            if endpoint == DEFAULT {
                command(config, false, "reset", &[key])?
            } else {
                command(config, false, "set", &[key, endpoint.into()])?
            }
        }
    };
    let stored = result["value"].as_str().ok_or(INVALID)?;
    crate::services::Provider::opencode(stored.into(), String::new()).map_err(|_| INVALID)?;
    let default = stored.is_empty() || stored == DEFAULT;
    Ok(json!({"url": if default { DEFAULT } else { stored },
        "configured": if default { "" } else { stored }, "is_default":default}))
}
