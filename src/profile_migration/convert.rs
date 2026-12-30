//! Switchblade v0.1.3 search/overrides_io and GlassConfig numeric presets.
use super::{Result, Value, json};
use serde_json::Map;

#[derive(Default)]
pub(super) struct Settings {
    pub values: Map<String, Value>,
    pub inert: usize,
}

fn boolean(raw: &str) -> Result<bool> {
    match raw {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("Invalid profile flag".into()),
    }
}

pub(super) fn unescape(raw: &str) -> String {
    let mut chars = raw.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(tag) = chars.next_if(|c| matches!(c, 't' | 'r' | 'n' | '\\'))
        {
            out.push(match tag {
                't' => '\t',
                'r' => '\r',
                'n' => '\n',
                _ => '\\',
            });
        } else {
            out.push(c)
        }
    }
    out
}

// Only launcher views with a direct target are portable. Do not turn a
// source command into a different operation merely because its title matches.
pub(super) fn target(id: &str) -> std::borrow::Cow<'_, str> {
    let Some(slug) = id.strip_prefix("cmd:") else {
        return id.into();
    };
    let mode = match slug {
        "clipboard" | "emoji" | "gif" | "processes" | "weather" | "schedule" | "widgets"
        | "snippets" | "dictionary" | "timers" | "tabs" | "windows" | "contacts" | "translate"
        | "storage" | "settings" => slug,
        "search_files" => "file",
        "search_screenshots" => "screenshots",
        "chat" => "ai",
        "glass_settings" => "glass",
        "screen_ocr" => "ocr",
        "import_launcher" => "import",
        "edit_quicklinks" => "quicklinks",
        "save_current_page" => "save-tab",
        "menu_items" => "menus",
        "join_next_meeting" => "join-meeting",
        "create_event" => "create-event",
        "calc_history" => "history",
        "system_monitor" => "monitor",
        "default_ai_model" => "ai-model",
        "onboarding" => "tour",
        _ => return id.into(),
    };
    format!("command:{mode}").into()
}

pub(super) fn usage(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.split_inclusive('\n') {
        let Some((prefix, tail)) = line.split_once('\t') else {
            out.push_str(line);
            continue;
        };
        let start = match prefix {
            "U" | "S" => tail,
            "A" => tail.split_once('\t').map_or("", |(_, rest)| rest),
            _ => "",
        };
        if let Some((id, suffix)) = start.split_once('\t')
            && id.starts_with("cmd:")
        {
            out.push_str(&line[..line.len() - start.len()]);
            out.push_str(&target(id));
            out.push('\t');
            out.push_str(suffix);
        } else {
            out.push_str(line)
        }
    }
    out
}

impl Settings {
    fn set(&mut self, key: &str, value: Value) -> Result<()> {
        let valid = crate::settings::registry::validate(key, value)
            .map_err(|_| "Invalid typed setting in profile")?;
        self.values.insert(key.into(), valid);
        Ok(())
    }
    fn indexed(&mut self, key: &str, raw: &str, choices: &[&str]) -> Result<()> {
        let choice = raw
            .parse::<usize>()
            .ok()
            .and_then(|i| choices.get(i))
            .ok_or("Invalid setting index")?;
        self.set(key, json!(choice))
    }
    pub fn glass(&mut self, raw: &str) -> Result<()> {
        let mut recognized = false;
        for line in raw.lines().filter(|s| !s.is_empty() && !s.starts_with('#')) {
            let (key, value) = line.split_once('\t').ok_or("Invalid glass preference")?;
            match key {
                "preset" => {
                    recognized = true;
                    match value {
                        "1" => self.set("glass.preset", json!("dusk"))?,
                        "2" => self.set("glass.preset", json!("obsidian"))?,
                        "3" => self.set("glass.preset", json!("carbon"))?,
                        "10" => self.set("glass.preset", json!("mist"))?,
                        "11" => self.set("glass.preset", json!("solid"))?,
                        "0" | "4" | "5" | "6" | "7" | "8" | "9" => self.inert += 1,
                        _ => return Err("Invalid glass preset".into()),
                    }
                }
                "backdrop" => {
                    recognized = true;
                    self.set("glass.backdrop", json!(value))?;
                }
                _ => self.inert += 1,
            }
        }
        if !recognized {
            return Err("Unrecognized glass preferences".into());
        }
        Ok(())
    }
    pub fn overrides(
        &mut self,
        raw: &str,
        mut hotkeys: Option<&mut super::hotkeys::Import>,
    ) -> Result<String> {
        let mut lines = raw.lines();
        let legacy = match lines.next() {
            Some("# switchblade-overrides v2") => false,
            Some("# switchblade-overrides v1") => true,
            _ => return Err("Expected Switchblade overrides v1 or v2".into()),
        };
        let mut out = String::from("# switchblade-overrides v2\n");
        let mut pins = 0;
        for line in lines.filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let (tag, fields) = line.split_once('\t').ok_or("Malformed override row")?;
            let normalized = if legacy {
                fields.replace('\\', "\\\\")
            } else {
                fields.into()
            };
            let raw = normalized.as_str();
            if tag == "P" {
                let key = raw
                    .split('\t')
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("Invalid pin")?;
                out.push_str(&format!("P\t{}\t{pins}\n", target(key)));
                pins += 1;
                continue;
            }
            if tag == "A" {
                let (alias, key) = raw.split_once('\t').ok_or("Invalid alias")?;
                if alias.is_empty() || key.is_empty() || key.contains('\t') {
                    return Err("Invalid alias".into());
                }
                out.push_str(&format!("A\t{alias}\t{}\n", target(key)));
                continue;
            } else if tag == "X" {
                if raw.is_empty() || raw.contains('\t') {
                    return Err("Invalid hidden row".into());
                }
                out.push_str(&format!("X\t{}\n", target(raw)));
                continue;
            }
            // Keep portable ranking and legacy rows for round trips. No
            // plugin, login, hotkey or external process runs during import.
            out.push_str(&format!("{tag}\t{raw}\n"));
            let field = unescape(raw);
            let value = field.as_str();
            match tag {
                "C" => self.indexed(
                    "accent",
                    value,
                    &["sapphire", "monochrome", "copper", "teal"],
                )?,
                "AP" => self.indexed("appearance", value, &["system", "dark", "light"])?,
                "R" => self.indexed(
                    "clipboard.retention",
                    value,
                    &["7d", "30d", "3m", "1y", "forever"],
                )?,
                "M" => self.indexed(
                    "clipboard.max_items",
                    value,
                    &["500", "2000", "5000", "unlimited"],
                )?,
                "MB" => self.indexed(
                    "clipboard.max_bytes",
                    value,
                    &["512mb", "2gb", "5gb", "unlimited"],
                )?,
                "E" => self.indexed("clipboard.enter_action", value, &["paste", "copy"])?,
                "N" => {
                    let name = value.trim().to_lowercase();
                    if name == "blood" || name.ends_with("-blood") {
                        self.set("app_icon_thread", json!(true))?;
                    }
                    let style = if name.trim_end_matches("-blood") == "velvet" {
                        "velvet"
                    } else {
                        "vamp"
                    };
                    self.set("app_icon", json!(style))?;
                }
                "I" | "J" | "XE" | "FB" => {
                    let key = match tag {
                        "I" => "clipboard.ignored_apps",
                        "J" => "clipboard.ignored_patterns",
                        "XE" => "extensions.disabled",
                        _ => "search.fallbacks",
                    };
                    let list = self
                        .values
                        .entry(key)
                        .or_insert_with(|| json!([]))
                        .as_array_mut()
                        .ok_or("Bad preference list")?;
                    if !value.is_empty() {
                        if list.len() >= 1024
                            || value.len() > 1024
                            || value.chars().any(char::is_control)
                        {
                            return Err("Invalid preference list".into());
                        }
                        list.push(json!(value));
                    }
                }
                "H" | "K" => {
                    if let Some(shortcuts) = hotkeys.as_deref_mut() {
                        shortcuts.parse(tag, raw)?;
                    } else {
                        self.inert += 1;
                    }
                }
                "WG" => self.set("window_gaps", json!(value))?,
                "Z" => self.set("ui_scale", json!(value))?,
                "DC" => self.set("default_currency", json!(value))?,
                "AM" => self.set("opencode.ai_model", json!(value))?,
                "O" => self.set("opencode.url", json!(value))?,
                "F" => self.set(
                    "default_panel",
                    json!(if boolean(value)? {
                        "compact"
                    } else {
                        "expanded"
                    }),
                )?,
                "L" => self.set(
                    "labs.expand_motion",
                    json!(if boolean(value)? { "spring" } else { "instant" }),
                )?,
                "HK" => {
                    let [enabled, key, shift, quick]: [&str; 4] = value
                        .split(',')
                        .collect::<Vec<_>>()
                        .try_into()
                        .map_err(|_| "Invalid Hyperkey")?;
                    self.set("hyperkey.enabled", json!(boolean(enabled)?))?;
                    self.set("hyperkey.key", json!(key))?;
                    self.set("hyperkey.shift", json!(boolean(shift)?))?;
                    self.set("hyperkey.quick_press", json!(quick))?;
                }
                _ => {
                    let key = match tag {
                        "D" => "dock_icon",
                        "B" => "menu_bar_icon",
                        "MN" => "meeting_notifications",
                        "Y" => "app_icon_thread",
                        "Q" if !cfg!(windows) => "snippets.auto_expand",
                        "QW" if cfg!(windows) => "snippets.auto_expand",
                        "CT" => "cmd_tab_switcher",
                        "S" => "screen_share_private",
                        "U" => "auto_updates",
                        "V" => "clipboard.enabled",
                        "CS" => "search.clipboard",
                        "FS" => "search.files",
                        "IS" => "clipboard.ignore_secrets",
                        "LP" => "clipboard.link_previews",
                        "T" => "search.hide_row_types",
                        "G" => "search.inline_autocomplete",
                        "GM" => "labs.gif_mode",
                        _ => {
                            self.inert += 1;
                            continue;
                        }
                    };
                    self.set(key, json!(boolean(value)?))?;
                }
            }
        }
        Ok(out)
    }
}
