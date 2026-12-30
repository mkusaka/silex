//! Resolve the platform default without changing a system shortcut.
#[cfg(any(target_os = "macos", test))]
fn holds_command_space(entry: &serde_json::Value) -> bool {
    if entry["enabled"] == false || entry["enabled"] == 0 {
        return false;
    }
    // A missing or unreadable entry is the macOS system default.
    let params = &entry["value"]["parameters"];
    let (Some(key), Some(modifiers)) = (params[1].as_u64(), params[2].as_u64()) else {
        return true;
    };
    key == 49 && (modifiers & (0b1111 << 17)) == 1 << 20
}

#[cfg(target_os = "macos")]
fn spotlight_active() -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return true;
    };
    let path =
        std::path::PathBuf::from(home).join("Library/Preferences/com.apple.symbolichotkeys.plist");
    std::process::Command::new("/usr/bin/plutil")
        .args([
            "-extract",
            "AppleSymbolicHotKeys.64",
            "json",
            "-o",
            "-",
            "--",
        ])
        .arg(path)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| serde_json::from_slice(&output.stdout).ok())
        .is_none_or(|entry| holds_command_space(&entry))
}

fn automatic(platform: &str, spotlight_active: bool) -> &'static str {
    match platform {
        "macos" if !spotlight_active => "Super+Space",
        "windows" | "macos" => "Alt+Space",
        _ => "Ctrl+Alt+Space",
    }
}

/// The chord requested on a clean install. The active binding may differ
/// when the window manager or another application reserves this chord.
pub fn default_shortcut() -> &'static str {
    #[cfg(target_os = "macos")]
    let spotlight = spotlight_active();
    #[cfg(not(target_os = "macos"))]
    let spotlight = false;
    automatic(std::env::consts::OS, spotlight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn automatic_chord_respects_platform_and_spotlight() {
        assert_eq!(automatic("linux", false), "Ctrl+Alt+Space");
        assert_eq!(automatic("windows", false), "Alt+Space");
        assert_eq!(automatic("macos", true), "Alt+Space");
        assert_eq!(automatic("macos", false), "Super+Space");
        assert!(holds_command_space(&json!(null)));
        assert!(holds_command_space(&json!({"enabled":true})));
        assert!(!holds_command_space(&json!({"enabled":false})));
        for (key, mods, held) in [
            (49, 1 << 20, true),
            (49, 3 << 19, false),
            (50, 1 << 20, false),
        ] {
            let entry = json!({"enabled": true, "value":{"parameters":[32,key,mods]}});
            assert_eq!(holds_command_space(&entry), held);
        }
    }
}
