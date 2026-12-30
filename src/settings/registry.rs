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
const PASSWORD_HINT: &str =
    "use 'switchblade ctl opencode-password' to set or clear the OpenCode server password";

pub(crate) fn requested_spec(raw: &str) -> Result<&'static Value, String> {
    let key = raw.trim();
    match key {
        "" => return Err("key is required".into()),
        "opencode.password" | "opencode_password" => {
            return Err(format!(
                "opencode.password is not exposed via config; {PASSWORD_HINT}"
            ));
        }
        _ => {}
    }
    spec(key).map_err(|_| {
        // Echo ordinary setting names, without disclosing a path, URL or
        // multiline value accidentally passed in the key position.
        let label = if key.len() <= 128
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b))
        {
            key
        } else {
            "<invalid>"
        };
        format!("unknown config key: {label} (run 'switchblade ctl config list' to see valid keys)")
    })
}

pub(crate) fn writable_spec(raw: &str) -> Result<&'static Value, String> {
    let row = requested_spec(raw)?;
    if row["read_only"] == true {
        return Err(format!("{} is read-only; {PASSWORD_HINT}", raw.trim()));
    }
    Ok(row)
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

/// The desktop shell and Settings editor share one validated profile write.
pub const SHELL_KEYS: [&str; 4] = ["dock_icon", "menu_bar_icon", "app_icon", "app_icon_thread"];

pub fn save_shell(config: &Path, previous: [Value; 4], next: [Value; 4]) -> Result<(), String> {
    edit(&path(config), |raw| {
        let mut values = decode(raw)?;
        for ((key, old), new) in SHELL_KEYS.into_iter().zip(previous).zip(next) {
            let default = &writable_spec(key)?["default"];
            // A first write can also migrate the in-memory legacy shell.tsv.
            if !raw.trim().is_empty() && values.get(key).unwrap_or(default) != &old {
                return Err("Shell preferences changed. Reopen Silex before editing.".into());
            }
            let value = validate(key, new)?;
            if &value == default {
                values.remove(key);
            } else {
                values.insert(key.to_owned(), value);
            }
        }
        serde_json::to_string_pretty(&values).map_err(|e| e.to_string())
    })
    .map(|_| ())
}
/// Desktop selection can reference an existing slot. Do not extend the
/// public set-json enum or accept migration aliases as user slot names.
pub fn save_glass_preset(home: &Path, name: &str) -> Result<(), String> {
    if super::glass::preset(name) != Some(name) {
        return Err("Unknown glass preset".into());
    }
    let config = home.join("config");
    edit(&path(&config), |raw| {
        let mut values = decode(raw)?;
        if let Some(slot) = name.strip_prefix("custom")
            && slot
                .parse::<u8>()
                .ok()
                .and_then(|id| super::glass::Fill::load(home, id))
                .is_none()
        {
            return Err("Saved glass slot unavailable".into());
        }
        // Dusk can be explicitly selected over a legacy studio.json tint.
        values.insert("glass.preset".into(), json!(name));
        serde_json::to_string_pretty(&values).map_err(|e| e.to_string())
    })?;
    Ok(())
}

/// A free-form Studio edit replaces the active named preset. Preserve the
/// previous tint if committing the matching registry update fails.
pub fn save_studio_fill(
    home: &Path,
    fill: super::glass::Fill,
    cards: [bool; 4],
) -> Result<(), String> {
    let config = home.join("config");
    let settings = path(&config);
    let studio = config.join("studio.json");
    super::with_settings_lock(&settings, || {
        let mut values = decode(&read(&settings)?)?;
        let named = values.remove("glass.preset").is_some();
        let updated = serde_json::to_string_pretty(&values).map_err(|e| e.to_string())?;
        let previous = match studio.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= 16384 => Some(read(&studio)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            _ => return Err("Invalid studio settings".into()),
        };
        crate::save(&studio, &json!([fill.alpha, fill.tint, cards]).to_string())
            .map_err(|_| "Could not save studio settings")?;
        if named && crate::save(&settings, &updated).is_err() {
            match previous {
                Some(old) => crate::save(&studio, &old),
                None => std::fs::remove_file(&studio),
            }
            .map_err(|_| "Could not restore previous studio settings")?;
            return Err("Could not clear active preset".into());
        }
        Ok(())
    })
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
/// Removing only the typed override would reactivate a stale legacy binding.
/// Clear the lower-priority file first and restore it on an unsuccessful commit.
pub(super) fn reset_summon(config: &Path) -> Result<bool, String> {
    let settings = path(config);
    let legacy = config.join("hotkey.txt");
    super::with_settings_lock(&settings, || {
        let mut values = decode(&read(&settings)?)?;
        let typed = values.remove("summon_hotkey").is_some();
        let updated = serde_json::to_string_pretty(&values).map_err(|e| e.to_string())?;
        let old = read(&legacy)?;
        if !old.is_empty() {
            crate::save(&legacy, "").map_err(|_| "Could not clear the old shortcut")?;
        }
        if typed && crate::save(&settings, &updated).is_err() {
            if !old.is_empty() {
                crate::save(&legacy, &old).map_err(|_| "Could not restore the old shortcut")?;
            }
            return Err("Could not reset the shortcut".into());
        }
        Ok(typed || !old.is_empty())
    })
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
        let selected = match (op, args) {
            ("list", []) => None,
            ("get", [key]) => Some(requested_spec(key)?),
            _ => return Err("expected list or get KEY".into()),
        };
        let map = if demo {
            Values::new()
        } else {
            overrides(config)?
        };
        return Ok(match selected {
            Some(row) => current(row, &map),
            None => Value::Array(specs().iter().map(|s| current(s, &map)).collect()),
        });
    }
    if demo {
        return Err("profile writes disabled in demo".into());
    }
    // Reject bad keys before acquiring a write lock or creating a profile.
    let change = match (op, args) {
        ("reset", [k]) if k == "--all" => None,
        ("reset", [k]) if k.trim().is_empty() => {
            return Err("specify a config 'key' or pass 'all: true'".into());
        }
        ("reset", [k]) => {
            let row = writable_spec(k)?;
            Some((k.trim(), row, row["default"].clone()))
        }
        ("set" | "set-json", [k, raw]) => {
            let row = writable_spec(k)?;
            let value = if op == "set-json" {
                serde_json::from_str(raw).map_err(|_| "invalid setting")?
            } else {
                Value::String(raw.clone())
            };
            Some((k.trim(), row, validate(k.trim(), value)?))
        }
        _ => return Err("expected set KEY VALUE or reset KEY|--all".into()),
    };
    let mut report = Value::Null;
    edit(&path(config), |raw| {
        let mut m = decode(raw)?;
        if let Some((key, s, value)) = change {
            let previous = m.remove(key).unwrap_or_else(|| s["default"].clone());
            if value != s["default"] {
                m.insert(key.to_owned(), value.clone());
            }
            report = json!({"key":key,"previous":previous,"value":value,"changed":previous!=value});
        } else {
            let mut changed: Vec<_> = specs()
                .iter()
                .filter_map(|s| s["key"].as_str())
                .filter(|k| *k != "launch_at_login" && m.contains_key(*k))
                .collect();
            // Upstream appends the two glass fields after the override store.
            changed.sort_by_key(|key| key.starts_with("glass."));
            report = json!({"reset":"all","changed":!changed.is_empty(),"changed_keys":changed,"preserved":["pins","aliases","hotkeys","hidden","launch_at_login","opencode.password_set"]});
            m.retain(|k, _| k == "launch_at_login");
        }
        serde_json::to_string_pretty(&m).map_err(|e| e.to_string())
    })?;
    // The configuration edit and its lock have completed. Keep history
    // maintenance separate so clipboard and settings locks never nest.
    let limit = |key: &str| {
        matches!(
            key,
            "clipboard.retention" | "clipboard.max_items" | "clipboard.max_bytes"
        )
    };
    let changed = report["changed"] == true
        && (report["key"].as_str().is_some_and(limit)
            || report["changed_keys"]
                .as_array()
                .is_some_and(|keys| keys.iter().filter_map(Value::as_str).any(limit)));
    if changed
        && config.ends_with("config")
        && let Some(home) = config.parent()
        && crate::clipboard::apply_saved_limits(&home.join("share")).is_err()
    {
        report["warning"] = json!(
            "Settings saved. Clipboard cleanup failed. Unpruned entries may still be on disk."
        );
    }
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

#[test]
fn offline_key_errors_precede_any_profile_io() {
    let root = std::env::temp_dir().join(format!("silex-keys-{}", getrandom::u64().unwrap()));
    let invoke = |op: &str, args: &[&str]| {
        command(
            &root,
            false,
            op,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(invoke("get", &["  "]).unwrap_err(), "key is required");
    assert_eq!(
        invoke("reset", &[""]).unwrap_err(),
        "specify a config 'key' or pass 'all: true'"
    );
    for op in ["get", "reset"] {
        assert_eq!(
            invoke(op, &["  UNKNOWN "]).unwrap_err(),
            "unknown config key: UNKNOWN (run 'switchblade ctl config list' to see valid keys)"
        );
        for key in ["opencode.password", "opencode_password"] {
            assert_eq!(
                invoke(op, &[key]).unwrap_err(),
                format!("opencode.password is not exposed via config; {PASSWORD_HINT}")
            );
        }
        assert!(
            !invoke(op, &["private/marker"])
                .unwrap_err()
                .contains("private")
        );
    }
    let key = "opencode.password_set";
    let readonly = format!("{key} is read-only; {PASSWORD_HINT}");
    assert_eq!(invoke("reset", &[key]).unwrap_err(), readonly);
    assert_eq!(invoke("set", &[key, "invalid"]).unwrap_err(), readonly);
    assert_eq!(invoke("set-json", &[key, "{"]).unwrap_err(), readonly);
    assert_eq!(invoke("get", &[key]).unwrap()["read_only"], true);
    assert_eq!(invoke("get", &[" accent "]).unwrap()["key"], "accent");
    assert_eq!(invoke("list", &[]).unwrap().as_array().unwrap().len(), 43);
    assert!(!root.exists());
}

#[test]
fn desktop_glass_selection_preserves_config_and_the_public_enum() {
    let root = std::env::temp_dir().join(format!(
        "silex-glass-registry-{}-{}",
        std::process::id(),
        getrandom::u64().unwrap()
    ));
    let config = root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    super::glass::Fill {
        tint: [10, 20, 30],
        alpha: 222,
    }
    .save(&root, 4)
    .unwrap();
    command(&config, false, "set", &["accent".into(), "copper".into()]).unwrap();
    save_glass_preset(&root, "custom4").unwrap();
    for missing in ["custom", "4", "custom2", "custom7", "custom04", "CUSTOM4"] {
        assert!(save_glass_preset(&root, missing).is_err());
    }
    assert!(
        command(
            &config,
            false,
            "set",
            &["glass.preset".into(), "custom4".into()]
        )
        .is_err()
    );
    command(&config, false, "set", &["appearance".into(), "dark".into()]).unwrap();
    let values = overrides(&config).unwrap();
    assert_eq!(values["accent"], "copper");
    assert_eq!(values["appearance"], "dark");
    assert_eq!(values["glass.preset"], "custom4");
    save_glass_preset(&root, "dusk").unwrap();
    assert_eq!(overrides(&config).unwrap()["glass.preset"], "dusk");
    let studio = config.join("studio.json");
    let old = "[200,[1,2,3],[false,true,true,true]]";
    std::fs::write(&studio, old).unwrap();
    let temp = path(&config).with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, "simulate a busy writer").unwrap();
    let fill = super::glass::Fill {
        alpha: 222,
        tint: [2, 4, 6],
    };
    assert!(save_studio_fill(&root, fill, [true; 4]).is_err());
    assert_eq!(std::fs::read_to_string(&studio).unwrap(), old);
    assert_eq!(overrides(&config).unwrap()["glass.preset"], "dusk");
    std::fs::remove_file(temp).unwrap();
    save_studio_fill(&root, fill, [true; 4]).unwrap();
    let values = overrides(&config).unwrap();
    assert!(!values.contains_key("glass.preset"));
    assert_eq!(values["appearance"], "dark");
    assert_eq!(
        std::fs::read_to_string(&studio).unwrap(),
        "[222,[2,4,6],[true,true,true,true]]"
    );
    std::fs::remove_dir_all(root).unwrap();
}
