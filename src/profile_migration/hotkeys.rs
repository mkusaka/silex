//! Translate only the portable subset of v0.1.3 Carbon keycodes.
//! Display labels are untrusted strings and never determine a chord.
use super::{Files, Result, TYPED, Value, convert::unescape, json, read};
use crate::settings::{
    bindings::{self, Bindings},
    registry,
};
use std::{collections::BTreeSet, path::Path};

pub(super) const ITEMS: &str = "config/item-hotkeys.json";
const BAD: &str = "Invalid shortcut row";
const MAX: u64 = 1024 * 1024;

#[derive(Default)]
pub(super) struct Import {
    entries: Bindings,
    summon: Option<String>,
    pub conflicts: BTreeSet<&'static str>,
    pub unsupported: usize,
}

fn key(code: u8) -> Option<String> {
    // mac_keycode_to_ascii and hotkey_special_canon_keycode from v0.1.3.
    const LETTERS: [u8; 26] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16,
        6,
    ];
    const NUMBERS: [u8; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const FUNCTION: [u8; 20] = [
        122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
    ];
    if let Some(i) = LETTERS.iter().position(|n| *n == code) {
        return Some(char::from(b'A' + i as u8).to_string());
    }
    if let Some(i) = NUMBERS.iter().position(|n| *n == code) {
        return Some(i.to_string());
    }
    if let Some(i) = FUNCTION.iter().position(|n| *n == code) {
        return Some(format!("F{}", i + 1));
    }
    match code {
        36 => Some("Enter".into()),
        49 => Some("Space".into()),
        _ => None,
    }
}

fn hardware(mods: &str, code: &str, windows: bool) -> Result<Option<String>> {
    let mods = mods.parse::<u8>().ok().filter(|n| *n < 16).ok_or(BAD)?;
    let code = code.parse::<u8>().ok().filter(|n| *n < 128).ok_or(BAD)?;
    let Some(key) = key(code) else {
        return Ok(None);
    };
    if mods & (1 | 4 | 8) == 0 {
        return Ok(None);
    }
    let mut chord = String::new();
    for (bit, label) in [
        (if windows { 1 } else { 8 }, "Ctrl+"),
        (4, "Alt+"),
        (2, "Shift+"),
        (if windows { 8 } else { 1 }, "Super+"),
    ] {
        if mods & bit != 0 {
            chord.push_str(label)
        }
    }
    chord.push_str(&key);
    Ok(Some(chord))
}

// K slugs always use macOS modifier names, even in a Windows export.
fn portable(raw: &str, windows: bool) -> Option<String> {
    let raw = raw.trim().to_ascii_lowercase();
    let (mods, key) = raw.rsplit_once('+').unwrap_or(("", raw.as_str()));
    if matches!(
        key,
        "auto"
            | "left"
            | "right"
            | "up"
            | "down"
            | "backspace"
            | "delete"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
    ) || key.len() == 1 && key.as_bytes()[0].is_ascii_punctuation()
        || key
            .strip_prefix('f')
            .is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=20).contains(&n)))
            && matches!(mods, "" | "shift")
    {
        return None;
    }
    let mut parts = mods
        .split('+')
        .map(|m| match m.trim() {
            "ctrl" | "control" if windows => "Super",
            "cmd" | "command" | "super" | "meta" if windows => "Ctrl",
            "meta" => "Super",
            "hyper" => "Ctrl+Alt+Shift+Super",
            other => other,
        })
        .collect::<Vec<_>>();
    parts.push(if key == "return" { "Enter" } else { key });
    Some(parts.join("+"))
}

fn canonical(raw: &str) -> Result<String> {
    let chord =
        bindings::canonical(&raw.to_ascii_lowercase().replace("opt+", "alt+")).map_err(|_| BAD)?;
    if chord.starts_with("Shift+") && !chord[6..].contains('+') {
        return Err(BAD.into());
    }
    // The source recorder excludes single-primary application commands.
    let primary = if cfg!(windows) { "Ctrl+" } else { "Super+" };
    if chord
        .strip_prefix(primary)
        .is_some_and(|k| k.len() == 1 && "QWHMCVXZAKPYTFRDNESOUJG123456789".contains(k))
    {
        return Err(BAD.into());
    }
    Ok(chord)
}

impl Import {
    pub fn parse(&mut self, tag: &str, raw: &str) -> Result<()> {
        let fields = raw.split('\t').take(5).collect::<Vec<_>>();
        let (owner, chord) = match (tag, fields.as_slice()) {
            ("H", [id, mods, code, _label]) => {
                (Some(unescape(id)), hardware(mods, code, cfg!(windows))?)
            }
            ("K", ["custom", mods, code]) => (None, hardware(mods, code, cfg!(windows))?),

            ("K", [spec]) if !spec.is_empty() => (None, portable(spec, cfg!(windows))),
            _ => return Err(BAD.into()),
        };
        let Some(spec) = chord else {
            self.unsupported += 1;
            return Ok(());
        };
        let chord = match canonical(&spec) {
            Ok(value) => value,
            Err(_) => {
                self.conflicts.insert("reserved_or_invalid");
                return Ok(());
            }
        };
        if let Some(owner) = owner {
            let owner = super::convert::target(&owner).into_owned();
            #[cfg(target_os = "macos")]
            let device = crate::native::devices::command_panel(&owner).is_some();
            #[cfg(not(target_os = "macos"))]
            let device = false;
            if !device && !owner.starts_with("command:") && !owner.starts_with("app:") {
                self.unsupported += 1;
                return Ok(());
            }
            if self.entries.get(&owner).is_some_and(|old| old != &chord) {
                self.conflicts.insert("duplicate_target");
            } else if bindings::update(&mut self.entries, &owner, Some(&chord), None, "").is_err() {
                self.conflicts.insert("invalid_or_duplicate_binding");
            }
        } else if self.summon.as_ref().is_some_and(|old| old != &chord) {
            self.conflicts.insert("duplicate_summon");
        } else {
            self.summon = Some(chord)
        }
        Ok(())
    }

    pub fn has_summon(&self) -> bool {
        self.summon.is_some()
    }
    pub fn report(&self) -> Value {
        json!({"items":self.entries.len(),"summon":self.summon.is_some(),"unsupported":self.unsupported,"conflicts":self.conflicts})
    }

    pub fn merge(
        &mut self,
        root: &Path,
        files: &mut Files,
        settings: &mut serde_json::Map<String, Value>,
    ) -> Result<()> {
        let import = self.summon.is_some() || !self.entries.is_empty();
        if !import && settings.is_empty() {
            return Ok(());
        }
        let config = root.join("config");
        let mut existing = if read(&root.join(TYPED), super::LIMIT)?.is_some() {
            registry::overrides(&config).map_err(|_| "Invalid destination settings")?
        } else {
            Default::default()
        };
        if !import {
            // Preserve unrelated settings, including the current summon key.
            existing.append(settings);
            *settings = existing;
            return Ok(());
        }
        let mut items = if read(&root.join(ITEMS), MAX)?.is_some() {
            bindings::load(&config).map_err(|_| "Invalid destination bindings")?
        } else {
            Bindings::new()
        };
        let saved = existing
            .get("summon_hotkey")
            .and_then(Value::as_str)
            .filter(|s| *s != "auto");
        let legacy = if saved.is_none() {
            read(&config.join("hotkey.txt"), 128)?
        } else {
            None
        };
        let prior = saved
            .or(legacy.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| bindings::canonical(&s.replace("opt+", "Alt+")))
            .transpose()
            .map_err(|_| "Invalid destination shortcut")?;
        if let Some(chord) = &self.summon {
            if prior.as_ref().is_some_and(|old| old != chord) {
                self.conflicts.insert("different_summon");
            }
            let value = registry::validate("summon_hotkey", json!(chord)).map_err(|_| BAD)?;
            settings.insert("summon_hotkey".into(), value);
        }
        let summon = self.summon.as_ref().or(prior.as_ref());
        for (id, chord) in &self.entries {
            if items.get(id).is_some_and(|old| old != chord) {
                self.conflicts.insert("target_already_bound");
            } else if bindings::update(&mut items, id, Some(chord), None, "").is_err() {
                self.conflicts.insert("chord_already_bound_or_limit");
            }
        }
        for chord in items.values() {
            // Reserve automatic fallback chords without probing the OS.
            let fallback = if cfg!(windows) {
                matches!(chord.as_str(), "Ctrl+Space" | "Alt+Space")
            } else if cfg!(target_os = "macos") {
                matches!(chord.as_str(), "Super+Space" | "Alt+Space")
            } else {
                summon.is_none() && chord == "Ctrl+Alt+Space"
            };
            if fallback || summon == Some(chord) {
                self.conflicts.insert("summon_collision");
            }
        }
        if !self.entries.is_empty() {
            let data = serde_json::to_string_pretty(&items).map_err(|_| BAD)?;
            if data.len() as u64 > MAX {
                return Err(BAD.into());
            }
            files.insert(ITEMS.into(), data);
        }
        if !settings.is_empty() {
            existing.append(settings);
            *settings = existing;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_names_and_numeric_chords_match_on_each_platform() {
        for (windows, expected) in [(true, "Ctrl+Shift+V"), (false, "Shift+Super+V")] {
            let raw = hardware("3", "9", windows).unwrap().unwrap();
            let slug = portable("cmd+shift+v", windows).unwrap();
            assert_eq!(canonical(&raw).unwrap(), expected);
            assert_eq!(canonical(&slug).unwrap(), expected);
            let raw = hardware("8", "40", windows).unwrap().unwrap();
            assert_eq!(
                canonical(&raw),
                canonical(&portable("ctrl+k", windows).unwrap())
            );
        }
        for unsupported in ["auto", "f13", "opt+left", "shift+f1", "ctrl+;"] {
            assert!(portable(unsupported, false).is_none());
        }
        let all: BTreeSet<_> = (0..128).filter_map(key).collect();
        assert_eq!(all.len(), 58);
        for invalid in [("16", "9"), ("3", "128"), ("3", "x")] {
            assert!(hardware(invalid.0, invalid.1, false).is_err())
        }
    }
    #[test]
    fn duplicate_source_assignments_are_detected() {
        let mut import = Import::default();
        for spec in [
            "cmd:settings\t4\t40\tK",
            "cmd:settings\t4\t9\tV",
            "cmd:clipboard\t4\t40\tK",
        ] {
            import.parse("H", spec).unwrap();
        }
        import.parse("K", "opt+space").unwrap();
        import.parse("K", "opt+return").unwrap();
        assert_eq!(
            import.conflicts,
            BTreeSet::from([
                "duplicate_target",
                "duplicate_summon",
                "invalid_or_duplicate_binding"
            ])
        );
    }
}
