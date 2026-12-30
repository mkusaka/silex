//! Local CLI operations for the launcher profile.
pub mod bindings;
pub(crate) mod chord;
pub mod glass;
pub mod hyperkey;
pub mod ignored;
pub mod registry;
use crate::{private_dir, save, search::Profile};
use serde_json::json;
use std::{fs, io, path::Path};

mod summon;
pub use summon::default_shortcut;

fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn with_settings_lock<T>(
    path: &Path,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let dir = path.parent().ok_or("Missing profile directory")?;
    private_dir(dir).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("settings.lock"))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    action()
}

fn edit(
    path: &Path,
    change: impl FnOnce(&str) -> Result<String, String>,
) -> Result<String, String> {
    with_settings_lock(path, || {
        let old = read(path)?;
        let updated = change(&old)?;
        let changed = updated != old;
        if changed {
            save(path, &updated).map_err(|e| e.to_string())?
        }
        Ok(json!({"ok":true,"changed":changed}).to_string())
    })
}

/// Inspect the two upstream first-run signals without opening personal data.
/// Unreadable or non-regular paths are never treated as a new installation.
pub fn fresh_install(app: &crate::Launcher) -> bool {
    !app.demo
        && app.mode == "root"
        && ["config/overrides.tsv", "share/usage.tsv"]
            .iter()
            .all(|key| match app.home.join(key).symlink_metadata() {
                Ok(meta) => meta.is_file() && meta.len() == 0,
                Err(error) => error.kind() == io::ErrorKind::NotFound,
            })
}

/// Save the walkthrough marker under the ordinary settings lock. Synchronize
/// the live profile only after a successful write, so a later pin retains it.
pub fn complete_tour(app: &mut crate::Launcher) -> Result<(), String> {
    if app.demo || app.mode != "tour" {
        return Ok(());
    }
    edit(&app.home.join("config/overrides.tsv"), |raw| {
        let mut out = if raw.is_empty() {
            "# switchblade-overrides v2\n".to_owned()
        } else {
            String::new()
        };
        for line in raw.lines().filter(|line| !line.starts_with("W\t")) {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("W\t1\n");
        Ok(out)
    })?;
    app.profile.mark_tour_done();
    Ok(())
}

/// Save a reviewed alias only if the item still owns the binding that the
/// user opened. Recheck ownership and conflicts inside the settings lock.
pub fn set_item_alias(
    app: &mut crate::Launcher,
    key: &str,
    expected: &str,
    value: &str,
) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err("Use a single line for the alias.".into());
    }
    if value.trim().is_empty() {
        validate_saved_key(key)?;
    } else {
        validate_key(key)?;
    }
    let apply = |profile: &mut Profile| {
        if profile.aliases().get(key).map_or("", String::as_str) != expected {
            return Err(String::from("Alias changed. Reopen the editor."));
        }
        profile.set_alias(key, value).map_err(String::from)
    };
    let mut next = app.profile.clone();
    apply(&mut next)?;
    if !app.demo {
        edit(&app.home.join("config/overrides.tsv"), |raw| {
            let mut stored = Profile::from_tsv("", raw);
            apply(&mut stored)?;
            Ok(stored.overrides_tsv())
        })?;
    }
    app.profile = next;
    Ok(())
}

fn validate_key(id: &str) -> Result<&str, String> {
    if id.chars().any(char::is_control)
        || !id
            .split_once(':')
            .is_some_and(|(prefix, value)| !prefix.trim().is_empty() && !value.trim().is_empty())
    {
        return Err("Expected a nonempty item key such as command:clipboard".into());
    }
    Ok(id)
}

/// Existing file and application names can contain escaped TSV delimiters.
/// Only lookup/removal paths accept these. Never activate the saved target.
pub(crate) fn validate_saved_key(id: &str) -> Result<&str, String> {
    if let Some(("app" | "file", name)) = id.split_once(':')
        && !name.trim().is_empty()
        && name
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
    {
        return Ok(id);
    }
    validate_key(id)
}

/// Parse a native desktop shortcut and translate its portable modifiers back.
pub fn summon_input(raw: &str, windows: bool) -> Result<Option<String>, String> {
    let slug = chord::slug(raw, windows)?;
    if slug == "auto" {
        return Ok(None);
    }
    chord::native(&slug, windows)
        .map(Some)
        .ok_or_else(|| "Unsupported native shortcut".into())
}

/// Use the same portable subset whether the desktop feature is enabled or not.
pub fn shortcut(spec: &str) -> Result<String, String> {
    if spec == "default" {
        return Ok(default_shortcut().into());
    }
    if spec.len() > 80 || spec.chars().any(char::is_control) {
        return Err("Invalid hotkey".into());
    }
    let mut parts: Vec<_> = spec.split('+').map(str::trim).collect();
    let key = parts.pop().ok_or("Missing key")?.to_ascii_uppercase();
    let mut mods = Vec::new();
    for part in parts {
        let m = match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl",
            "alt" | "option" => "Alt",
            "cmd" | "command" | "super" => "Super",
            "shift" => "Shift",
            _ => return Err("Expected Ctrl, Alt, Shift or Super before the key".into()),
        };
        if mods.contains(&m) {
            return Err("Duplicate hotkey modifier".into());
        }
        mods.push(m);
    }
    if mods.is_empty() && chord::function(&key).is_none() {
        return Err("A global shortcut requires a modifier".into());
    }
    let main = match key.as_str() {
        "SPACE" => "Space",
        "TAB" => "Tab",
        "RETURN" | "ENTER" => "Enter",
        "LEFT" => "Left",
        "RIGHT" => "Right",
        "UP" => "Up",
        "DOWN" => "Down",
        "BACKSPACE" => "Backspace",
        "DELETE" | "DEL" => "Delete",
        "HOME" => "Home",
        "END" => "End",
        "PAGEUP" | "PGUP" => "PageUp",
        "PAGEDOWN" | "PGDN" => "PageDown",
        k if chord::punctuation(k) => k,
        "ESC" | "ESCAPE" => "Escape",
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k,
        k if k.strip_prefix('F').is_some_and(|n| {
            !n.starts_with('0')
                && n.bytes().all(|b| b.is_ascii_digit())
                && n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
        }) =>
        {
            k
        }
        _ => return Err("Expected a letter, digit, Space, Tab, Enter, Escape or F1–F24".into()),
    };
    mods.push(main);
    let result = mods.join("+");
    #[cfg(feature = "hotkeys")]
    result
        .parse::<global_hotkey::hotkey::HotKey>()
        .map_err(|e| e.to_string())?;
    Ok(result)
}

pub fn cli(args: &[String], home: &Path) -> Result<String, String> {
    let config = home.join("config");
    let overrides = config.join("overrides.tsv");
    let hotkey = config.join("hotkey.txt");
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice(){
        []|["show"]|["list"]|["hotkey"]=>{
            let spec = match registry::hotkey(&config) {
                Some(chord) => chord,
                None => read(&hotkey)?,
            };
            let value=if spec.is_empty(){default_shortcut()}else{spec.trim()};
            if args==["hotkey"]{return Ok(json!({"hotkey":value}).to_string())}
            let p=Profile::from_tsv("",&read(&overrides)?);
            Ok(json!({"hotkey":value,"pins":p.pins(),"aliases":p.aliases(),"hidden":p.hidden()}).to_string())
        }
        ["unhide-all"]=>edit(&overrides,|raw|{
            let mut p=Profile::from_tsv("",raw);
            for key in p.hidden().clone(){p.hide(&key,false);}
            Ok(p.overrides_tsv())
        }),
        ["hotkey","default"] => registry::reset_summon(&config).map(|changed|json!({"ok":true,"changed":changed}).to_string()),
        ["hotkey",spec]=>{
            let value=shortcut(spec)?;
            if registry::hotkey(&config).is_some() {
                let slug=chord::slug(&value,cfg!(windows)).unwrap_or(value);
                let result = registry::command(&config, false, "set", &["summon_hotkey".into(), slug])?;
                return Ok(json!({"ok":true,"changed":result["changed"]}).to_string());
            }
            edit(&hotkey,|_|Ok(format!("{value}\n")))
        }
        ["reset","usage",tail @ ..]=>edit(&home.join("share/usage.tsv"),|raw|{
            let mut p=Profile::from_tsv(raw,"");
            match tail{
                []=>p.reset_usage(),
                [key]=>p.reset_item(validate_key(key)?),
                [key,q] if !q.trim().is_empty()=>p.reset_query(validate_key(key)?,q),
                _=>return Err("Expected reset usage [KEY [QUERY]]".into()),
            }
            Ok(p.usage_tsv())
        }),
        [verb @ ("alias"|"unalias"|"pin"|"unpin"|"hide"|"unhide"),key,tail @ ..]=>{
            let key = if matches!(*verb, "unpin" | "unhide" | "unalias") {
                validate_saved_key(key)?
            } else {
                validate_key(key)?
            };
            edit(&overrides,|raw|{
                let mut p=Profile::from_tsv("",raw);
                match (*verb,tail){
                    ("alias",[alias]) if !alias.trim().is_empty() && !alias.chars().any(char::is_control)=>p.set_alias(key,alias)?,
                    ("unalias",[])=>p.set_alias(key,"")?,
                    ("pin",[])=>p.pin(key,0),
                    ("pin",[position])=>p.pin(key,position.parse().map_err(|_|"Expected a zero-based pin position")?),
                    ("unpin",[])=>p.unpin(key),
                    ("hide",[])=>p.hide(key,true),
                    ("unhide",[])=>p.hide(key,false),
                    _=>return Err("Expected alias KEY VALUE, pin KEY [POSITION], or unalias/unpin/hide/unhide KEY".into()),
                }
                Ok(p.overrides_tsv())
            })
        }
        _=>Err("Expected settings show, alias, unalias, pin, unpin, hide, unhide, reset usage or hotkey".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::PathBuf;
    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("silex-settings-{name}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn run(&self, args: &[&str]) -> Result<Value, String> {
            let raw = cli(
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &self.0,
            )?;
            Ok(serde_json::from_str(&raw).unwrap())
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn initial_tour_reads_no_catalog_and_persists_exactly_one_marker() {
        let home = Temp::new("first_tour");
        let mut app = crate::Launcher::new(home.0.clone(), true);
        assert!(!fresh_install(&app));
        app.mode = "tour".into();
        complete_tour(&mut app).unwrap();
        assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
        app.demo = false;
        app.mode = "root".into();
        app.profile = Profile::default();
        assert!(fresh_install(&app));
        let config = home.0.join("config");
        let overrides = config.join("overrides.tsv");
        fs::create_dir(&config).unwrap();
        fs::create_dir(home.0.join("share")).unwrap();
        fs::write(&overrides, "").unwrap();
        assert!(fresh_install(&app));
        fs::write(home.0.join("share/usage.tsv"), "U\tcommand:settings\t1\n").unwrap();
        assert!(!fresh_install(&app));
        fs::remove_file(home.0.join("share/usage.tsv")).unwrap();
        fs::write(&overrides, "A\tfoo\tapp:Notes\nW\t0\n").unwrap();
        assert!(!fresh_install(&app));
        app.profile = Profile::from_tsv("", &fs::read_to_string(&overrides).unwrap());
        app.mode = "tour".into();
        for _ in 0..2 {
            complete_tour(&mut app).unwrap();
        }
        assert_eq!(
            fs::read_to_string(&overrides).unwrap(),
            "A\tfoo\tapp:Notes\nW\t1\n"
        );
        app.mode = "root".into();
        app.pin("app:Notes", true).unwrap();
        assert!(fs::read_to_string(&overrides).unwrap().contains("W\t1\n"));
        assert!(!fresh_install(&app));
    }

    #[test]
    fn edited_alias_checks_the_saved_owner_before_replacing_or_removing() {
        let home = Temp::new("alias_editor");
        let mut app = crate::Launcher::new(home.0.clone(), true);
        let key = "command:example";
        set_item_alias(&mut app, key, "", " Ex ").unwrap();
        assert_eq!(app.profile.aliases()[key], "ex");
        assert_eq!(home.0.read_dir().unwrap().count(), 0);
        app.demo = false;
        app.profile = Profile::default();
        set_item_alias(&mut app, key, "", "ex").unwrap();
        home.run(&["alias", key, "next"]).unwrap();
        assert!(set_item_alias(&mut app, key, "ex", "").is_err());
        assert_eq!(app.profile.aliases()[key], "ex");
        assert_eq!(home.run(&[]).unwrap()["aliases"][key], "next");
    }

    #[test]
    fn read_only_defaults_create_nothing() {
        let home = Temp::new("view");
        assert_eq!(
            home.run(&[]).unwrap(),
            json!({"pins":[],"aliases":{},"hidden":[],"hotkey":default_shortcut()})
        );
        assert_eq!(home.0.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn edits_round_trip_and_reject_conflicts() {
        let home = Temp::new("override");
        let config = home.0.join("config");
        private_dir(&config).unwrap();
        let path = config.join("overrides.tsv");
        fs::write(&path, "C\t2\nK\tcmd-space\n").unwrap();
        let a = "command:clipboard";
        let b = "command:emoji";
        home.run(&["alias", a, " CB "]).unwrap();
        home.run(&["pin", b]).unwrap();
        home.run(&["pin", a, "1"]).unwrap();
        home.run(&["hide", b]).unwrap();
        let state = home.run(&["show"]).unwrap();
        assert_eq!(state["aliases"][a], "cb");
        assert_eq!(state["pins"], json!([b, a]));
        assert_eq!(state["hidden"], json!([b]));
        let before = read(&path).unwrap();
        assert!(before.contains("C\t2\nK\tcmd-space\n"));
        assert!(home.run(&["alias", b, "CB"]).is_err());
        assert!(home.run(&["pin", b, "-1"]).is_err());
        assert!(home.run(&["hide", "unqualified"]).is_err());
        assert_eq!(read(&path).unwrap(), before);
        home.run(&["unhide", b]).unwrap();
        home.run(&["unalias", a]).unwrap();
        home.run(&["unpin", b]).unwrap();
        assert_eq!(
            home.run(&[]).unwrap(),
            json!({"aliases":{},"hidden":[],"pins":[a],"hotkey":default_shortcut()})
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }

    #[test]
    fn escaped_file_targets_can_be_removed_but_cannot_be_assigned_interactively() {
        let home = Temp::new("escaped_keys");
        let config = home.0.join("config");
        fs::create_dir_all(&config).unwrap();
        let key = "app:sample\\name\titem\nsecond\rline";
        let mut profile = Profile::default();
        profile.pin(key, 0);
        profile.hide(key, true);
        profile.set_alias(key, "item").unwrap();
        let file = config.join("overrides.tsv");
        fs::write(&file, profile.overrides_tsv()).unwrap();
        for action in ["pin", "hide", "unhide", "unpin", "unalias"] {
            assert!(home.run(&[action, "app:invalid\x1b"]).is_err());
        }
        assert!(home.run(&["hide", key]).is_err());
        assert!(home.run(&["pin", key]).is_err());
        assert!(home.run(&["alias", key, "other"]).is_err());
        for action in ["unhide", "unpin", "unalias"] {
            assert_eq!(home.run(&[action, key]).unwrap()["changed"], true);
        }
        let saved = Profile::from_tsv("", &read(&file).unwrap());
        assert!(saved.pins().is_empty() && saved.hidden().is_empty() && saved.aliases().is_empty());
    }

    #[test]
    fn shortcut_commands_edit_the_effective_registry_value() {
        let home = Temp::new("registry_shortcut");
        home.run(&["hotkey", "Shift+Enter"]).unwrap();
        let config = home.0.join("config");
        registry::command(
            &config,
            false,
            "set",
            &["summon_hotkey".into(), "opt+k".into()],
        )
        .unwrap();
        assert_eq!(home.run(&["hotkey"]).unwrap()["hotkey"], "Alt+K");
        assert_eq!(
            home.run(&["hotkey", "Ctrl+Shift+F2"]).unwrap()["changed"],
            true
        );
        assert_eq!(registry::hotkey(&config).as_deref(), Some("Ctrl+Shift+F2"));
        home.run(&["hotkey", "default"]).unwrap();
        assert!(registry::hotkey(&config).is_none());
        assert!(read(&config.join("hotkey.txt")).unwrap().is_empty());
        assert_eq!(home.run(&["hotkey"]).unwrap()["hotkey"], default_shortcut());
        assert_eq!(home.run(&["hotkey", "default"]).unwrap()["changed"], false);
    }

    #[test]
    fn shortcut_validation_and_default_restore() {
        let home = Temp::new("shortcut");
        home.run(&["hotkey", "ctrl+shift+k"]).unwrap();
        for bad in [
            "",
            "K",
            "Ctrl++Space",
            "Alt+Option+K",
            "Super+F25",
            "Ctrl+Z+J",
            "Super+X\n",
        ] {
            assert!(home.run(&["hotkey", bad]).is_err(), "{bad}")
        }
        assert_eq!(home.run(&["hotkey"]).unwrap()["hotkey"], "Ctrl+Shift+K");
        home.run(&["hotkey", "default"]).unwrap();
        assert_eq!(home.run(&["hotkey"]).unwrap()["hotkey"], default_shortcut());
    }

    #[test]
    fn selective_resets_preserve_other_history() {
        let home = Temp::new("reset");
        let share = home.0.join("share");
        private_dir(&share).unwrap();
        let path = share.join("usage.tsv");
        let mut p = Profile::default();
        let a = "command:clipboard";
        let b = "command:emoji";
        p.record(a, "cb", 10);
        p.record(b, "em", 10);
        fs::write(&path, p.usage_tsv()).unwrap();
        home.run(&["reset", "usage", a, "CB"]).unwrap();
        let p = Profile::from_tsv(&read(&path).unwrap(), "");
        assert_eq!(p.boosts(a, "cb", 10), (180, 0, false));
        assert_eq!(p.boosts(b, "em", 10), (180, 550, false));
        home.run(&["reset", "usage", a]).unwrap();
        assert_eq!(
            Profile::from_tsv(&read(&path).unwrap(), "").global_score(a, 10),
            0.
        );
        home.run(&["reset", "usage"]).unwrap();
        assert_eq!(read(&path).unwrap(), Profile::default().usage_tsv());
    }
}
