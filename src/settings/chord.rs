//! Portable v0.1.3 names use Command/Control bits even in a Windows profile.
use super::shortcut;

const CMD: u8 = 1;
const SHIFT: u8 = 2;
const OPT: u8 = 4;
const CTRL: u8 = 8;
const HYPER: u8 = CMD | CTRL | OPT;
const BAD: &str = "Invalid summon shortcut";

pub(crate) fn function(key: &str) -> Option<u8> {
    let digits = key.strip_prefix(['f', 'F'])?;
    if digits.is_empty() || digits.len() > 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u8>().ok().filter(|n| (1..=20).contains(n))
}

pub(crate) fn punctuation(key: &str) -> bool {
    key.len() == 1 && r#"-=[]\;',./`"#.contains(key)
}

pub(crate) fn reserved(key: &str) -> bool {
    key.len() == 1 && "qwhmcvxzakpytfrdnesoujg,123456789".contains(&key.to_ascii_lowercase())
}

/// Parse an input chord and order modifiers in portable storage order.
pub(crate) fn slug(raw: &str, windows_input: bool) -> Result<String, String> {
    if raw.len() > 80 || raw.chars().any(char::is_control) {
        return Err(BAD.into());
    }
    let input = raw.trim().to_ascii_lowercase();
    if input == "auto" {
        return Ok(input);
    }
    let mut parts = input.split('+');
    let key = parts.next_back().ok_or(BAD)?;
    let mut mods = 0;
    for part in parts {
        let bit = match part {
            "ctrl" | "control" if windows_input => CMD,
            "win" | "super" | "meta" if windows_input => CTRL,
            "cmd" | "command" | "super" | "meta" => CMD,
            "alt" | "option" | "opt" => OPT,
            "ctrl" | "control" => CTRL,
            "shift" => SHIFT,
            "hyper" => HYPER,
            _ => return Err(BAD.into()),
        };
        if mods & bit == bit {
            return Err(BAD.into());
        }
        mods |= bit;
    }
    let function = function(key);
    if (mods & HYPER == 0 && function.is_none()) || (mods == CMD && reserved(key)) {
        return Err(BAD.into());
    }
    let key = match key {
        "return" | "enter" => "return".into(),
        "delete" | "del" => "delete".into(),
        "pageup" | "pgup" => "pageup".into(),
        "pagedown" | "pgdn" => "pagedown".into(),
        "space" | "left" | "right" | "up" | "down" | "home" | "end" | "backspace" => key.to_owned(),
        _ if punctuation(key) || (key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric()) => {
            key.to_owned()
        }
        _ => format!("f{}", function.ok_or(BAD)?),
    };
    let mut output = String::new();
    for (bit, name) in [
        (CTRL, "ctrl+"),
        (OPT, "opt+"),
        (CMD, "cmd+"),
        (SHIFT, "shift+"),
    ] {
        if mods & bit != 0 {
            output.push_str(name)
        }
    }
    output.push_str(&key);
    Ok(output)
}

/// Convert a stored portable slug to an operating-system chord without registering it.
pub(crate) fn native(raw: &str, windows: bool) -> Option<String> {
    let slug = slug(raw, false).ok()?;
    if slug == "auto" {
        return None;
    }
    let mut keys = slug.split('+');
    let key = keys.next_back()?;
    let mut mods = Vec::new();
    for part in keys {
        mods.push(match part {
            "ctrl" if windows => "Super",
            "cmd" if windows => "Ctrl",
            "ctrl" => "Ctrl",
            "cmd" => "Super",
            "opt" => "Alt",
            "shift" => "Shift",
            _ => return None,
        })
    }
    mods.push(key);
    shortcut(&mods.join("+")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_names_round_trip_through_native_modifiers() {
        for (input, slugged) in [
            ("meta+shift+left", "cmd+shift+left"),
            ("Ctrl+ALT+enter", "ctrl+opt+return"),
            ("hyper+pgdn", "ctrl+opt+cmd+pagedown"),
            ("hyper+shift+del", "ctrl+opt+cmd+shift+delete"),
            ("ctrl+hyper+k", "ctrl+opt+cmd+k"),
            ("F01", "f1"),
            ("shift+F20", "shift+f20"),
        ] {
            assert_eq!(slug(input, false).unwrap(), slugged);
            for windows in [false, true] {
                let spec = native(slugged, windows).unwrap();
                assert_eq!(slug(&spec, windows).unwrap(), slugged);
            }
        }
        assert_eq!(slug("Ctrl+Win+Shift+K", true).unwrap(), "ctrl+cmd+shift+k");
        assert_eq!(native("ctrl+left", true).as_deref(), Some("Super+Left"));
        assert_eq!(native("cmd+left", true).as_deref(), Some("Ctrl+Left"));
        assert_eq!(native("ctrl+left", false).as_deref(), Some("Ctrl+Left"));
    }

    #[test]
    fn all_navigation_punctuation_and_function_keys_decode_without_registering() {
        for key in [
            "space",
            "left",
            "right",
            "up",
            "down",
            "home",
            "end",
            "backspace",
            "delete",
            "pageup",
            "pagedown",
            "return",
        ] {
            assert!(native(&format!("opt+{key}"), false).is_some(), "{key}");
        }
        for key in r#"-=[]\;',./`"#.chars() {
            assert!(native(&format!("ctrl+{key}"), false).is_some(), "{key}");
        }
        for i in 1..=20 {
            assert_eq!(native(&format!("f{i}"), false).unwrap(), format!("F{i}"));
        }
        for invalid in [
            "left",
            "shift+end",
            "F21",
            "F001",
            "ctrl+tab",
            "alt+escape",
            "cmd+,",
            "cmd+a",
            "hyper+ctrl+x",
            "ctrl+ctrl+left",
            "ctrl + left",
            "meta+f00",
            "opt+arrowright",
        ] {
            assert!(slug(invalid, false).is_err(), "{invalid}");
        }
    }
}
