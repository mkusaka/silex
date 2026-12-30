//! Typed control settings from the v0.1.3 registry. See LICENSE.
use super::{edit, read, shortcut};
use serde_json::{Map, Value, json};
use std::{path::Path, sync::OnceLock};
type Values = Map<String, Value>;
pub fn specs() -> &'static [Value] {
    static SPECS: OnceLock<Vec<Value>> = OnceLock::new();
    SPECS.get_or_init(|| {
        serde_json::from_str(include_str!("defaults.json")).expect("valid setting declarations")
    })
}
fn spec(key: &str) -> Result<&'static Value, String> {
    specs()
        .iter()
        .find(|s| s["key"] == key)
        .ok_or_else(|| "unknown setting".into())
}
fn decode(raw: &str) -> Result<Values, String> {
    if raw.trim().is_empty() {
        return Ok(Values::new());
    }
    let mut values: Values = serde_json::from_str(raw).map_err(|_| "invalid setting file")?;
    for (key, v) in &mut values {
        // The source can persist custom glass while its public config
        // command only exposes built-in presets.
        if key == "glass.preset"
            && v.as_str().is_some_and(|s| {
                s == "custom" || s.starts_with("custom") && super::glass::preset(s) == Some(s)
            })
        {
            continue;
        }
        *v = validate(key, v.clone())?;
    }
    Ok(values)
}
fn path(config: &Path) -> std::path::PathBuf {
    config.join("control-settings.json")
}
pub fn overrides(config: &Path) -> Result<Values, String> {
    decode(&read(&path(config))?)
}
/// Pin both fields under the same settings lock so a model never crosses servers.
pub(crate) fn save_opencode(config: &Path, url: &str, model: &str) -> Result<(), String> {
    edit(&path(config), |raw| {
        let mut values = decode(raw)?;
        for (key, raw_value) in [("opencode.url", url), ("opencode.ai_model", model)] {
            let v = validate(key, json!(raw_value))?;
            if raw_value.is_empty() {
                values.remove(key);
            } else {
                values.insert(key.into(), v);
            }
        }
        serde_json::to_string_pretty(&values).map_err(|_| "Cannot serialize settings.".into())
    })
    .map(|_| ())
}
pub fn hotkey(config: &Path) -> Option<String> {
    let map = overrides(config).ok()?;
    let key = map.get("summon_hotkey")?.as_str()?;
    super::chord::native(key, cfg!(windows)).or_else(|| shortcut(&key.replace("opt+", "Alt+")).ok())
}
pub fn validate(key: &str, v: Value) -> Result<Value, String> {
    let s = spec(key)?;
    if s["read_only"] == true {
        return Err("read-only setting".into());
    }
    let string = v.as_str().unwrap_or_default();
    if string.len() > 4096 || string.chars().any(char::is_control) {
        return Err("invalid setting text".into());
    }
    let bad = || format!("invalid value for {key}");
    match s["type"].as_str() {
        Some("bool") => match string {
            "true" | "on" | "1" => Ok(json!(true)),
            "false" | "off" | "0" => Ok(json!(false)),
            _ if v.is_boolean() => Ok(v),
            _ => Err(bad()),
        },
        Some("int") => v
            .as_u64()
            .or_else(|| string.parse().ok())
            .filter(|n| *n <= 64)
            .map(Value::from)
            .ok_or_else(bad),
        Some("enum") if s["allowed"].as_array().is_some_and(|a| a.contains(&v)) => Ok(v),
        Some("list") => {
            let entries: Vec<&str> = if let Some(items) = v.as_array() {
                items
                    .iter()
                    .map(|x| x.as_str().ok_or_else(bad))
                    .collect::<Result<_, _>>()?
            } else if v.is_string() {
                string
                    .split(',')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .collect()
            } else {
                return Err(bad());
            };
            if entries.len() > 1024
                || entries
                    .iter()
                    .any(|x| x.is_empty() || x.len() > 1024 || x.chars().any(char::is_control))
            {
                return Err(bad());
            }
            Ok(json!(entries))
        }
        Some("string") if v.is_string() => match key {
            "default_currency"
                if string.len() == 3 && string.bytes().all(|b| b.is_ascii_alphabetic()) =>
            {
                Ok(json!(string.to_ascii_uppercase()))
            }
            "default_currency" => Err(bad()),
            "summon_hotkey" if string != "auto" => {
                if let Ok(slug) = super::chord::slug(string, false) {
                    return Ok(json!(slug));
                }
                // Earlier Silex profiles also support standalone-only chords.
                Ok(json!(
                    shortcut(&string.replace("opt+", "Alt+"))?
                        .to_ascii_lowercase()
                        .replace("alt+", "opt+")
                        .replace("super+", "cmd+")
                ))
            }
            "opencode.url" if !string.is_empty() => {
                let u = url::Url::parse(string).map_err(|_| bad())?;
                if !matches!(u.scheme(), "https" | "http")
                    || !u.username().is_empty()
                    || u.password().is_some()
                    || u.query().is_some()
                    || u.fragment().is_some()
                {
                    return Err(bad());
                }
                Ok(v)
            }
            _ => Ok(v),
        },
        _ => Err(bad()),
    }
}
fn current(s: &Value, m: &Values) -> Value {
    let mut row = s.clone();
    row["value"] = m
        .get(s["key"].as_str().unwrap())
        .unwrap_or(&s["default"])
        .clone();
    row
}
pub fn command(config: &Path, demo: bool, op: &str, args: &[String]) -> Result<Value, String> {
    if matches!(op, "list" | "get") {
        let map = if demo {
            Values::new()
        } else {
            overrides(config)?
        };
        return match (op, args) {
            ("list", []) => Ok(Value::Array(
                specs().iter().map(|s| current(s, &map)).collect(),
            )),
            ("get", [key]) => Ok(current(spec(key)?, &map)),
            _ => Err("expected list or get KEY".into()),
        };
    }
    if demo {
        return Err("profile writes disabled in demo".into());
    }
    let mut report = Value::Null;
    edit(&path(config), |raw| {
        let mut m = decode(raw)?;
        if op == "reset" && args == ["--all"] {
            let mut changed: Vec<_> = specs()
                .iter()
                .filter_map(|s| s["key"].as_str())
                .filter(|k| *k != "launch_at_login" && m.contains_key(*k))
                .collect();
            // Upstream appends the two glass fields after the override store.
            changed.sort_by_key(|key| key.starts_with("glass."));
            report = json!({"reset":"all","changed":!changed.is_empty(),"changed_keys":changed,"preserved":["pins","aliases","hotkeys","hidden","launch_at_login","opencode.password_set"]});
            m.retain(|k, _| k == "launch_at_login");
        } else {
            let (key, value) = match (op, args) {
                ("reset", [k]) => (k, validate(k, spec(k)?["default"].clone())?),
                ("set", [k, v]) => (k, validate(k, Value::String(v.clone()))?),
                ("set-json", [k, v]) => (
                    k,
                    validate(k, serde_json::from_str(v).map_err(|_| "invalid setting")?)?,
                ),
                _ => return Err("expected set KEY VALUE or reset KEY|--all".into()),
            };
            let s = spec(key)?;
            let previous = m.remove(key).unwrap_or_else(|| s["default"].clone());
            if value != s["default"] {
                m.insert(key.clone(), value.clone());
            }
            report = json!({"key":key,"previous":previous,"value":value,"changed":previous!=value});
        }
        serde_json::to_string_pretty(&m).map_err(|e| e.to_string())
    })?;
    Ok(report)
}
type Rules = (bool, Vec<String>, Vec<String>, i64, usize, u64);
pub(crate) fn clipboard_rules(root: &Path) -> Result<Rules, String> {
    let map = if let Some(home) = root.parent().filter(|_| root.ends_with("share")) {
        overrides(&home.join("config"))?
    } else {
        Values::new()
    };
    let get = |k: &str| map.get(k).and_then(Value::as_str).unwrap_or_default();
    let list = |k: &str| {
        map.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let days = match get("clipboard.retention") {
        "7d" => 7,
        "30d" => 30,
        "1y" => 365,
        "forever" => 0,
        _ => 90,
    };
    let bytes = match get("clipboard.max_bytes") {
        "2gb" => 2 << 30,
        "5gb" => 5 << 30,
        "unlimited" => 0,
        _ => 512 << 20,
    };
    let max = match get("clipboard.max_items") {
        "unlimited" => 0,
        s => s.parse().unwrap_or(2000),
    };
    Ok((
        map.get("clipboard.enabled") != Some(&Value::Bool(false)),
        list("clipboard.ignored_apps"),
        list("clipboard.ignored_patterns"),
        days * 86400,
        max,
        bytes,
    ))
}
#[test]
fn registry_defaults_and_bounds() {
    assert_eq!(specs().len(), 43);
    for s in specs() {
        let result = validate(s["key"].as_str().unwrap(), s["default"].clone());
        if s["read_only"] == true {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), s["default"]);
        }
    }
    for (key, v) in [
        ("window_gaps", json!(65)),
        ("appearance", json!("bad")),
        ("clipboard.ignored_apps", json!([3])),
        ("default_currency", json!("XX")),
        ("opencode.url", json!("https://a:b@example.invalid")),
    ] {
        assert!(validate(key, v).is_err());
    }
}
