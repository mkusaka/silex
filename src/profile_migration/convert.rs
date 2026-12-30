//! Switchblade v0.1.3 search/overrides_io and GlassConfig numeric presets.
use super::{Result, Value, json, legacy_extensions, preferences};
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

pub(super) fn target(id: &str) -> std::borrow::Cow<'_, str> {
    if let Some(keyword) = id.strip_prefix("ql:").filter(|word| !word.is_empty()) {
        return format!("quicklink:{keyword}").into();
    }
    if let Some(keyword) = id
        .strip_prefix("snip:")
        .filter(|word| !word.is_empty() && !word.starts_with('#'))
    {
        return format!("snippet:{keyword}").into();
    }
    match super::commands::target(id) {
        Some(key) => key.into(),
        None => id.into(),
    }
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
            && (id.starts_with("cmd:") || id.starts_with("snip:") || id.starts_with("ext:"))
        {
            out.push_str(&line[..line.len() - start.len()]);
            out.push_str(&target(legacy_extensions::key(id)));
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
    fn list(&mut self, tag: &str, value: &str) -> Result<()> {
        let (key, item, limit, bytes) = match tag {
            "I" => (
                "clipboard.ignored_apps",
                value.trim().to_lowercase(),
                64,
                128,
            ),
            "J" => {
                let item = value.replace(['\t', '\r', '\n'], "").trim().to_owned();
                let body = item
                    .strip_prefix("(?i)")
                    .or_else(|| item.strip_prefix("i:"))
                    .unwrap_or(&item);
                let body = body.strip_prefix('^').unwrap_or(body);
                if body
                    .strip_suffix('$')
                    .unwrap_or(body)
                    .trim_ascii()
                    .is_empty()
                {
                    self.inert += 1;
                    return Ok(());
                }
                ("clipboard.ignored_patterns", item, 64, 128)
            }
            "XE" if value.starts_with("ext:") && value.len() > 4 => {
                ("extensions.disabled", value.to_owned(), 1024, 1024)
            }
            "XE" => {
                // Unscoped IDs are accepted by the local settings editor, but
                // Switchblade ignores them in saved extension switch rows.
                self.inert += 1;
                return Ok(());
            }
            _ => ("search.fallbacks", value.trim().to_owned(), 1024, 1024),
        };
        let list = self
            .values
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or("Bad preference list")?;
        if item.is_empty() || list.iter().any(|old| old == &item) {
            return Ok(());
        }
        if list.len() >= limit || item.len() > bytes || item.chars().any(char::is_control) {
            return Err("Invalid preference list".into());
        }
        list.push(json!(item));
        Ok(())
    }
    pub fn glass(&mut self, raw: &str) -> Result<()> {
        // GlassConfig.decode_tsv splits on LF and accepts exactly two columns.
        // The numeric field is raw (even a trailing CR matters), while the
        // backdrop is trimmed and case insensitive. CLI preset aliases do not
        // apply to saved files.
        for line in raw
            .split('\n')
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let mut columns = line.split('\t');
            match (columns.next(), columns.next(), columns.next()) {
                (Some("preset"), Some(value), None) => {
                    let preset = match value.parse::<u64>() {
                        Ok(id @ 1..=11) => crate::settings::glass::preset(&id.to_string())
                            .ok_or("Missing saved glass preset")?,
                        Ok(12..=15) => "dusk",
                        _ => "custom",
                    };
                    self.values.insert("glass.preset".into(), json!(preset));
                }
                (Some("backdrop"), Some(value), None) => {
                    let normalized = value.trim().to_ascii_lowercase();
                    let backdrop = match normalized.as_str() {
                        "blur" | "acrylic" => "acrylic",
                        "off" | "none" => "none",
                        "mica" | "tabbed" => &normalized,
                        _ => "auto",
                    };
                    self.set("glass.backdrop", json!(backdrop))?;
                }
                _ => self.inert += 1,
            }
        }
        Ok(())
    }
    pub fn overrides(
        &mut self,
        raw: &str,
        mut hotkeys: Option<&mut super::hotkeys::Import>,
    ) -> Result<String> {
        // Switchblade starts in v2 mode, including in headerless exports.
        // Honor per-section version markers without guessing a future schema.
        let mut legacy = false;
        let mut recognized = false;
        let mut out = String::from("# switchblade-overrides v2\n");
        let mut pins = 0;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(version) = trimmed.strip_prefix("# switchblade-overrides ") {
                legacy = match version {
                    "v1" => true,
                    "v2" => false,
                    _ => return Err("Expected Switchblade overrides v1 or v2".into()),
                };
                recognized = true;
                continue;
            }
            if trimmed.starts_with('#') {
                continue;
            }
            let (tag, fields) = line.split_once('\t').ok_or("Malformed override row")?;
            if !recognized {
                if !matches!(
                    tag,
                    "P" | "A"
                        | "X"
                        | "H"
                        | "K"
                        | "C"
                        | "AP"
                        | "N"
                        | "Y"
                        | "Z"
                        | "O"
                        | "WG"
                        | "AM"
                        | "S"
                        | "DC"
                        | "HK"
                        | "R"
                        | "M"
                        | "MB"
                        | "E"
                        | "I"
                        | "J"
                        | "XE"
                        | "FB"
                        | "D"
                        | "B"
                        | "MN"
                        | "Q"
                        | "QW"
                        | "CT"
                        | "U"
                        | "V"
                        | "CS"
                        | "FS"
                        | "IS"
                        | "LP"
                        | "F"
                        | "L"
                        | "T"
                        | "G"
                        | "GM"
                        | "W"
                        | "CO"
                ) {
                    return Err("Unrecognized overrides file".into());
                }
                recognized = true;
            }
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
                out.push_str(&format!(
                    "P\t{}\t{pins}\n",
                    target(legacy_extensions::key(key))
                ));
                pins += 1;
                continue;
            }
            if tag == "A" {
                let (alias, key) = raw.split_once('\t').ok_or("Invalid alias")?;
                if key.is_empty() || key.contains('\t') {
                    return Err("Invalid alias".into());
                }
                out.push_str(&format!("A\t{alias}\t{}\n", target(key)));
                continue;
            } else if tag == "X" {
                // Reject keys that could be hidden but never passed back to
                // settings unhide. Keep valid escapes intact for the TSV writer.
                let id = target(legacy_extensions::key(raw));
                if raw.chars().any(char::is_control) {
                    return Err("Invalid hidden row".into());
                }
                crate::settings::validate_saved_key(&unescape(&id))
                    .map_err(|_| "Invalid hidden row")?;
                out.push_str(&format!("X\t{id}\n"));
                continue;
            }
            // Keep portable ranking and legacy rows for round trips. No
            // plugin, login, hotkey or external process runs during import.
            out.push_str(&format!("{tag}\t{raw}\n"));
            if let Some((key, choice)) = preferences::indexed(tag, raw) {
                self.set(key, json!(choice))?;
                continue;
            }
            let field = unescape(if matches!(tag, "Z" | "DC" | "XE") {
                preferences::field(raw)
            } else {
                raw
            });
            let value = field.as_str();
            match tag {
                "N" => {
                    let (style, threaded) = preferences::icon(raw);
                    if threaded {
                        self.set("app_icon_thread", json!(true))?;
                    }
                    self.set("app_icon", json!(style))?;
                }
                "I" | "J" | "XE" | "FB" => self.list(tag, value)?,
                "H" | "K" => {
                    if let Some(shortcuts) = hotkeys.as_deref_mut() {
                        shortcuts.parse(tag, raw)?;
                    } else {
                        self.inert += 1;
                    }
                }
                "WG" => self.set("window_gaps", json!(preferences::gaps(raw)))?,
                "Z" => self.set("ui_scale", json!(preferences::scale(value)))?,
                "DC" => self.set("default_currency", json!(preferences::currency(value)))?,
                "AM" => {
                    let model = value.trim();
                    crate::services::Provider::opencode(String::new(), model.to_owned())
                        .map_err(|_| "Invalid OpenCode model")?;
                    self.set("opencode.ai_model", json!(model))?;
                }
                "O" => {
                    let endpoint = value.trim().trim_end_matches('/');
                    crate::services::Provider::opencode(endpoint.to_owned(), String::new())
                        .map_err(|_| "Invalid OpenCode URL")?;
                    self.set("opencode.url", json!(endpoint))?;
                }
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
                    // The v0.1.3 reader defaults each field independently and
                    // ignores trailing fields from newer profile writers.
                    let mut parts = value.trim().split(',');
                    let enabled = parts.next() == Some("1");
                    let key = parts
                        .next()
                        .filter(|v| matches!(*v, "rcmd" | "ropt"))
                        .unwrap_or("caps");
                    let shift = parts.next() == Some("1");
                    let quick = parts
                        .next()
                        .filter(|v| matches!(*v, "escape" | "caps" | "summon"))
                        .unwrap_or("none");
                    self.set("hyperkey.enabled", json!(enabled))?;
                    self.set("hyperkey.key", json!(key))?;
                    self.set("hyperkey.shift", json!(shift))?;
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
        if !recognized {
            return Err("Unrecognized overrides file".into());
        }
        legacy_extensions::aliases(out)
    }
}

#[test]
fn ranking_targets_are_converted_independently_of_fallback_and_query_text() {
    let mut preferences = Settings::default();
    let raw = preferences
        .overrides(
            concat!(
                "# switchblade-overrides v2\nP\tql:g\t0\nA\tgreet\tsnip:;hello\n",
                "X\tql:gh\nFB\tql:g\nP\tsnip:#1234\t1\n"
            ),
            None,
        )
        .unwrap();
    let profile = crate::search::Profile::from_tsv("", &raw);
    assert_eq!(profile.pins(), ["quicklink:g", "snip:#1234"]);
    assert_eq!(profile.aliases()["snippet:;hello"], "greet");
    assert!(profile.hidden().contains("quicklink:gh"));
    assert_eq!(preferences.values["search.fallbacks"], json!(["ql:g"]));
    // Usage already canonicalizes quicklinks as ql: at read time.
    assert_eq!(
        usage("U\tql:g\t10\nA\tsnip:text\tsnip:;hello\t20\n"),
        "U\tql:g\t10\nA\tsnip:text\tsnippet:;hello\t20\n"
    );
}

#[test]
fn hidden_rows_must_decode_to_an_addressable_settings_key() {
    for raw in [
        "",
        "  ",
        "cmd",
        "cmd:  ",
        ":missing",
        "app:tab\tcolumn",
        r"cmd:tab\tcolumn",
        "app:invalid\x1b",
        r"app:\t\n",
    ] {
        let input = format!("# switchblade-overrides v2\nX\t{raw}\n");
        let error = Settings::default().overrides(&input, None).unwrap_err();
        assert_eq!(error, "Invalid hidden row");
    }
    let raw = "# switchblade-overrides v2\nX\tapp:first\\trow\\nnext\\rline\n";
    let output = Settings::default().overrides(raw, None).unwrap();
    let profile = crate::search::Profile::from_tsv("", &output);
    assert!(profile.hidden().contains("app:first\trow\nnext\rline"));
    for (version, encoded) in [(1, r"app:folder\name"), (2, r"app:folder\\name")] {
        let input = format!("# switchblade-overrides v{version}\nX\t{encoded}\n");
        let output = Settings::default().overrides(&input, None).unwrap();
        let profile = crate::search::Profile::from_tsv("", &output);
        assert!(profile.hidden().contains(r"app:folder\name"));
    }
}

#[test]
fn imported_alias_rows_transfer_ownership_and_clear_previous_bindings() {
    let input = concat!(
        "# switchblade-overrides v2\n",
        "A\tA\tcmd:clipboard\n",
        "A\tb\tcmd:emoji\n",
        "A\t a \tcmd:emoji\n",
        "A\tb\tcmd:settings\n",
        "A\tc\tcmd:clipboard\n",
        "A\t\tcmd:clipboard\n",
        "A\t12345678901234567\tcmd:settings\n",
        "A\t東京\tcmd:weather\n",
    );
    let raw = Settings::default().overrides(input, None).unwrap();
    let mut profile = crate::search::Profile::from_tsv("", &raw);
    assert_eq!(profile.aliases().len(), 2);
    assert_eq!(profile.aliases()["command:emoji"], "a");
    assert_eq!(profile.aliases()["command:weather"], "東京");
    assert!(profile.set_alias("command:clipboard", "a").is_err());
    let saved = profile.overrides_tsv();
    let reloaded = crate::search::Profile::from_tsv("", &saved);
    assert_eq!(reloaded.aliases(), profile.aliases());
}

#[test]
fn headerless_overrides_use_v2_escapes_until_a_version_marker() {
    let raw = concat!(
        "  # export\r\n\r\nP\tapp:first\\\\name\t0\r\n",
        "  # switchblade-overrides v1  \r\nA\tfile\tapp:legacy\\name\r\n",
        "# switchblade-overrides v2\r\nX\tapp:last\\\\name\r\n",
    );
    let output = Settings::default().overrides(raw, None).unwrap();
    let profile = crate::search::Profile::from_tsv("", &output);
    assert_eq!(profile.pins(), [r"app:first\name"]);
    assert_eq!(profile.aliases()[r"app:legacy\name"], "file");
    assert!(profile.hidden().contains(r"app:last\name"));
    for invalid in [
        "",
        "# comment only\n",
        "unknown\tfield\n",
        "# switchblade-overrides v3\nP\tapp:test\n",
        "C\t1\n# switchblade-overrides v0\n",
    ] {
        assert!(Settings::default().overrides(invalid, None).is_err());
    }
}

#[test]
fn native_command_ranking_ids_survive_migration_without_execution() {
    let input = concat!(
        "# switchblade-overrides v2\n",
        "P\tcmd:paste_deck\nA\trefresh\tcmd:reload_apps\n",
        "X\tcmd:window_left_half\nX\tcmd:quit-all-apps\nX\tcmd:unmapped\n",
    );
    let raw = Settings::default().overrides(input, None).unwrap();
    let profile = crate::search::Profile::from_tsv("", &raw);
    assert_eq!(profile.pins(), ["command:deck"]);
    assert_eq!(profile.aliases()["command:reload-apps"], "refresh");
    assert!(profile.hidden().contains("command:window_left-half"));
    assert!(profile.hidden().contains("command:quit-all-apps"));
    assert!(profile.hidden().contains("cmd:unmapped"));
    assert_eq!(
        usage("U\tcmd:audio_mute\t99\nA\tcmd:quit\tcmd:audio_mute\t100\n"),
        "U\tcommand:toggle-mute\t99\nA\tcmd:quit\tcommand:toggle-mute\t100\n"
    );
}

#[test]
fn unscoped_extension_switches_stay_inert() {
    let mut settings = Settings::default();
    let input = "# switchblade-overrides v2\nXE\tcustom\nXE\text:\nXE\t ext:other\n";
    assert_eq!(settings.overrides(input, None).unwrap(), input);
    assert_eq!(settings.inert, 3);
    assert!(!settings.values.contains_key("extensions.disabled"));
    settings
        .overrides(
            "XE\text:one\tignored\nXE\text:two/look\nXE\text:one\n",
            None,
        )
        .unwrap();
    assert_eq!(
        settings.values["extensions.disabled"],
        json!(["ext:one", "ext:two/look"])
    );
}
