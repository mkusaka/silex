//! Explicit per-item bindings. No shell text, launch target or alias is stored.
use super::{default_shortcut, edit, read, registry, shortcut, validate_key};
use crate::{Action, Launcher, Row, native::devices::command_panel};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub type Bindings = BTreeMap<String, String>;
const FILE: &str = "item-hotkeys.json";
const LIMIT: usize = 128;

pub fn eligible(row: &Row) -> bool {
    if row.kind == "snippet" {
        return matches!(row.action, Action::Copy(_))
            && row.key.strip_prefix("snippet:") == Some(row.detail.as_str())
            && check_key(&row.key).is_ok();
    }
    matches!(
        (row.kind, &row.action),
        ("app", Action::Open(_)) | ("command", Action::Mode(_))
    ) || matches!(row.action,Action::Native(panel) if Some(panel)==command_panel(&row.key))
}
/// Devices may be asleep during startup. Permit registration by stable key
/// and re-enumerate in the desktop before performing any device operation.
pub fn dispatch(app: &Launcher, key: &str) -> Option<Row> {
    if app.profile.hidden().contains(key) {
        return None;
    }
    if let Some(panel) = command_panel(key) {
        if !cfg!(target_os = "macos") {
            return None;
        }
        return Some(Row {
            key: key.to_owned(),
            title: panel.to_owned(),
            detail: String::new(),
            kind: "command",
            action: Action::Native(panel),
        });
    }
    target(app, key).cloned()
}

/// Refresh a snippet only at delivery. Registering keys must not reread the
/// full collection for every binding. Demo routes never read a profile.
pub fn pressed(app: &Launcher, key: &str) -> Option<Row> {
    let mut row = dispatch(app, key)?;
    if row.kind == "snippet" && !app.demo {
        let body = crate::productivity::editor::shortcut_snippet(
            &app.home.join("config"),
            &row.detail,
            &row.title,
        )?;
        row.action = Action::Copy(body);
    }
    Some(row)
}
/// Resolve only catalog entries that are still available and visible.
pub fn target<'a>(app: &'a Launcher, key: &str) -> Option<&'a Row> {
    // Imported overrides refer to the folded trigger, even when the source
    // collection preserved mixed case. Never shortcut a hidden owner.
    if app.profile.hidden().contains(key)
        || (key.starts_with("snippet:") && app.profile.hidden().contains(&key.to_lowercase()))
    {
        return None;
    }
    let row = app
        .preference_rows()
        .iter()
        .find(|row| row.key == key && eligible(row))?;
    if row.kind == "snippet"
        && app.preference_rows().iter().any(|other| {
            other.kind == "snippet"
                && !std::ptr::eq(other, row)
                && crate::productivity::same_keyword(&other.detail, &row.detail)
        })
    {
        return None;
    }
    Some(row)
}
fn check_key(key: &str) -> Result<(), String> {
    validate_key(key)?;
    if key.len() > 4096
        || !key.starts_with("app:")
            && !key.starts_with("command:")
            && !key.starts_with("snippet:")
            && command_panel(key).is_none()
    {
        return Err("Choose an application, launcher view, snippet or device command".into());
    }
    Ok(())
}
/// Apply the v0.1.3 recorder rules before showing a pending shortcut.
pub fn recorded(raw: &str) -> Result<String, String> {
    super::chord::slug(raw, cfg!(windows)).map_err(|_| {
        "Use a primary modifier, or F1–F20. Choose an unreserved shortcut.".to_owned()
    })?;
    canonical(raw)
}

pub fn canonical(raw: &str) -> Result<String, String> {
    if raw == "default" {
        return Err("Enter a shortcut".into());
    }
    let spec = shortcut(raw)?;
    if super::chord::function(&spec).is_some() {
        return Ok(spec);
    }
    let (mods, key) = spec.rsplit_once('+').ok_or("Missing modifier")?;
    let mut sorted = Vec::new();
    for name in ["Ctrl", "Alt", "Shift", "Super"] {
        if mods.split('+').any(|part| part == name) {
            sorted.push(name);
        }
    }
    sorted.push(key);
    let chord = sorted.join("+");
    if matches!(
        chord.as_str(),
        "Super+Q" | "Alt+F4" | "Alt+Tab" | "Super+Tab" | "Ctrl+Escape" | "Ctrl+Shift+Escape"
    ) {
        return Err("Reserved shortcut. Try adding a modifier".into());
    }
    Ok(chord)
}
fn validated(raw: &str) -> Result<Bindings, String> {
    if raw.trim().is_empty() {
        return Ok(Bindings::new());
    }
    let mut bindings: Bindings = serde_json::from_str(raw).map_err(|_| "Invalid item shortcuts")?;
    if bindings.len() > LIMIT {
        return Err("Too many item shortcuts".into());
    }
    for (key, value) in &mut bindings {
        check_key(key)?;
        *value = canonical(value)?;
    }
    Ok(bindings)
}
fn duplicates(bindings: &Bindings) -> bool {
    let mut seen = BTreeSet::new();
    bindings.values().any(|value| !seen.insert(value))
}
fn decode(raw: &str) -> Result<Bindings, String> {
    let bindings = validated(raw)?;
    if duplicates(&bindings) {
        return Err("Duplicate shortcut".into());
    }
    Ok(bindings)
}
fn snapshot(config: &Path) -> Result<String, String> {
    let path = config.join(FILE);
    if let Ok(meta) = path.metadata()
        && (!meta.is_file() || meta.len() > 1024 * 1024)
    {
        return Err("Invalid item shortcuts file".into());
    }
    read(&path)
}
pub fn load(config: &Path) -> Result<Bindings, String> {
    decode(&snapshot(config)?)
}
/// Settings may display duplicate owners for diagnosis. Only load() may feed
/// registration. The second result marks a read-only, conflicting snapshot.
pub fn review(config: &Path) -> Result<(Bindings, bool), String> {
    let saved = validated(&snapshot(config)?)?;
    let conflicts = duplicates(&saved);
    Ok((saved, conflicts))
}
fn summon(config: &Path) -> Result<String, String> {
    if let Some(key) = registry::hotkey(config) {
        return Ok(key);
    }
    let legacy = read(&config.join("hotkey.txt"))?;
    Ok(if legacy.trim().is_empty() {
        default_shortcut().to_owned()
    } else {
        legacy.trim().to_owned()
    })
}
/// A transfer must name the same previous owner the user explicitly confirmed.
pub fn update(
    map: &mut Bindings,
    key: &str,
    raw: Option<&str>,
    replace: Option<&str>,
    summon: &str,
) -> Result<(), String> {
    check_key(key)?;
    let Some(raw) = raw else {
        map.remove(key);
        return Ok(());
    };
    let chord = canonical(raw)?;
    if canonical(summon).as_ref() == Ok(&chord) {
        return Err("Shortcut already used to open Silex".into());
    }
    let owner = map
        .iter()
        .find(|(id, value)| **value == chord && id.as_str() != key)
        .map(|(id, _)| id.as_str());
    if owner != replace {
        return Err("Shortcut ownership changed. Review the assignment".into());
    }
    if let Some(previous) = replace {
        map.remove(previous);
    }
    if map.len() >= LIMIT && !map.contains_key(key) {
        return Err("Too many item shortcuts".into());
    }
    map.insert(key.into(), chord);
    Ok(())
}
pub fn save(
    config: &Path,
    expected: &Bindings,
    key: &str,
    raw: Option<&str>,
    replace: Option<&str>,
) -> Result<Bindings, String> {
    let mut result = Bindings::new();
    edit(&config.join(FILE), |old| {
        result = decode(old)?;
        if &result != expected {
            return Err("Shortcuts changed. Reload before editing".into());
        }
        update(&mut result, key, raw, replace, &summon(config)?)?;
        serde_json::to_string_pretty(&result).map_err(|_| "Cannot serialize item shortcuts".into())
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collisions_require_exact_owner_and_normalize_order() {
        let mut map = Bindings::new();
        let a = "command:clipboard";
        let b = "command:settings";
        for bad in [
            "q",
            "Alt+Tab",
            "command+Q",
            "default",
            "Ctrl+Ctrl+V",
            "Alt+Ctrl+Space",
        ] {
            assert!(update(&mut map, a, Some(bad), None, "Ctrl+Alt+Space").is_err());
        }
        update(&mut map, a, Some("shift+control+v"), None, "Ctrl+Alt+Space").unwrap();
        assert_eq!(map[a], "Ctrl+Shift+V");
        for stale in [None, Some("command:weather")] {
            assert!(update(&mut map, b, Some("Ctrl+Shift+V"), stale, "Ctrl+Alt+Space").is_err());
            assert!(map.contains_key(a));
        }
        update(&mut map, b, Some("Ctrl+Shift+V"), Some(a), "Ctrl+Alt+Space").unwrap();
        assert!(!map.contains_key(a));
        assert_eq!(map[b], "Ctrl+Shift+V");
    }
    #[test]
    fn device_shortcuts_require_stable_keys_and_respect_hidden_rows() {
        let mut app = Launcher::new(Default::default(), true);
        for bad in [
            "bt:connect:000000000000",
            "bt:forget:021122334401",
            "bt:connect:garbage",
            "audio:out:usb:1:Speakers",
        ] {
            assert!(check_key(bad).is_err());
        }
        for key in [
            "bt:disconnect:021122334401",
            "audio:out:usb:h:00001111222233334444555566667777:Desk",
        ] {
            check_key(key).unwrap();
            assert_eq!(dispatch(&app, key).is_some(), cfg!(target_os = "macos"));
            app.profile.hide(key, true);
            assert!(dispatch(&app, key).is_none());
        }
    }
    #[test]
    fn snippet_bindings_refresh_only_on_delivery_and_reject_ambiguous_owners() {
        let home = std::env::temp_dir().join(format!("silex-item-{}", getrandom::u64().unwrap()));
        let config = home.join("config");
        std::fs::create_dir_all(&config).unwrap();
        let mut app = Launcher::demo_catalog(home.clone(), true);
        let id = "snippet:;sig";
        for bad in ["snippet:", "snippet:  ", "quicklink:g", "script:example"] {
            assert!(check_key(bad).is_err());
        }
        let mut map = Bindings::new();
        update(&mut map, id, Some("F8"), None, "Alt+Space").unwrap();
        assert_eq!(map[id], "F8");
        assert!(pressed(&app, id).is_some());
        app.demo = false;
        assert!(dispatch(&app, id).is_some());
        assert!(pressed(&app, id).is_none());
        let file = config.join("snippets.tsv");
        let source = ";sig\tEmail Sign-off\tstar\tUpdated";
        std::fs::write(&file, source).unwrap();
        assert!(matches!(pressed(&app,id).unwrap().action, Action::Copy(s) if s=="Updated"));
        app.profile.hide(id, true);
        assert!(pressed(&app, id).is_none());
        app.profile.hide(id, false);
        std::fs::write(&file, format!("{source}\n;SIG\tOther\tstar\tAmbiguous")).unwrap();
        assert!(pressed(&app, id).is_none());
        std::fs::write(&file, ";sig\tReplaced\tstar\tOther").unwrap();
        assert!(pressed(&app, id).is_none());
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn imported_hidden_trigger_and_case_ambiguous_items_do_not_route() {
        let mut app = Launcher::new(Default::default(), true);
        let key = "snippet:;Case";
        app.add(
            "snippet",
            "Word",
            ";Case",
            Action::Copy("first".into()),
            ";Case",
        );
        assert!(dispatch(&app, key).is_some());
        app.profile.hide("snippet:;case", true);
        assert!(dispatch(&app, key).is_none());
        app.profile.hide("snippet:;case", false);
        app.add(
            "snippet",
            "Other",
            ";CASE",
            Action::Copy("second".into()),
            ";CASE",
        );
        assert!(dispatch(&app, key).is_none());
        assert!(dispatch(&app, "snippet:;CASE").is_none());
    }
    #[test]
    fn only_visible_apps_and_views_resolve() {
        let mut app = Launcher::new(Default::default(), true);
        assert!(target(&app, "command:clipboard").is_some());
        assert!(target(&app, "app:Terminal.app").is_some());
        for key in [
            "command:quit",
            "command:reload-scripts",
            "app:Missing.app",
            "script:local",
        ] {
            assert!(target(&app, key).is_none());
        }
        app.profile.hide("command:clipboard", true);
        assert!(target(&app, "command:clipboard").is_none());
        assert!(decode(r#"{"command:b":"Shift+Ctrl+K","command:c":"Ctrl+Shift+K"}"#).is_err());
    }
}
