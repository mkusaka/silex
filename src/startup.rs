//! Per-launch overrides. Never write these options to the user's profile.
use silex::Launcher;
pub const SETTINGS_TABS: &[&str] = &[
    "general",
    "search",
    "appearance",
    "hotkeys",
    "clipboard",
    "extensions",
    "opencode",
    "permissions",
    "updates",
    "labs",
];
pub const SETTINGS_PAGES: &[&str] = &[
    "ignored-apps",
    "ignored-apps-empty",
    "ignored-patterns",
    "opencode-password",
    "ai-model",
    "ai-model-set",
    "hyperkey",
    "hyperkey-shift",
    "hyperkey-ax",
    "hyperkey-input",
    "hyperkey-waiting",
    "aliases",
    "aliases-empty",
    "aliases-edit",
    "applications",
    "fallbacks",
    "currency",
    "hotkey",
    "personal-ai",
    "extensions-off",
    "extensions-pack-off",
    "hotkeys",
    "hotkeys-empty",
    "hotkeys-conflict",
    "hotkeys-actions",
    "hotkeys-missing",
    "hotkeys-filter",
    "hotkeys-held",
    "hotkeys-replace",
    "hotkeys-change",
];
#[derive(Default, Debug)]
pub struct Start {
    pub roots: Vec<String>,
    pub synthetic_catalog: bool,
    pub perf: bool,
    lab_gif: bool,
    pub query: String,
    pub render: Option<String>,
    mode: String,
    headless_mode: bool,
    pub downs: usize,
    pub pin: bool,
    pub actions: bool,
    pub ticks: Option<usize>,
    pub actions_query: String,
    pub command: bool,
    pub confetti: Option<u32>,
    pub seed: Option<u64>,
    pub reduced: bool,
    overrides: serde_json::Map<String, serde_json::Value>,
    glass: Option<String>,
    hotkey: Option<String>,
    hidden: bool,
    resident: bool,
    pin_dev: bool,
    pub visibility: Option<&'static str>,
    lesson: usize,
    thread: bool,
    settings_tab: Option<String>,
    settings_page: Option<String>,
}
// Linux stores each string in a 256-byte C buffer, including the terminator.
// Keep only complete code points if a multibyte character straddles the limit.
pub(crate) fn capture_text(mut text: String) -> String {
    text.truncate(text.floor_char_boundary(255));
    text
}

fn tour_index(number: &str) -> Result<usize, String> {
    number
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=4).contains(n))
        .map(|n| n - 1)
        .ok_or_else(|| "expected lesson 1 through 4".into())
}

/// A bounded synthetic scan uses the camera service's six-column wire format.
/// The scan is a transient demo override and can never start a device.
pub(crate) fn camera_fixture(raw: &str) -> Option<(&'static str, String, [f32; 4])> {
    if raw.len() > 8192 {
        return None;
    }
    let mut fields = raw.strip_suffix('\r').unwrap_or(raw).split('\t');
    let name = fields.next()?;
    if name.len() > 32 || name.contains(char::is_control) {
        return None;
    }
    let kind = match name.trim().to_ascii_uppercase().as_str() {
        "QR" => "QR",
        "EAN13" | "EAN-13" | "BARCODE" => "EAN-13",
        "EAN8" | "EAN-8" => "EAN-8",
        "UPC-E" | "UPCE" => "UPC-E",
        "CODE-39" | "CODE39" => "CODE-39",
        "CODE-128" | "CODE128" => "CODE-128",
        "PDF417" => "PDF417",
        "DATA-MATRIX" | "DATAMATRIX" => "DATA-MATRIX",
        "AZTEC" => "AZTEC",
        _ => return None,
    };
    let mut payload = String::new();
    let mut chars = fields.next()?.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_control() {
            return None;
        }
        if c == '\\' {
            let replacement = match chars.peek() {
                Some('r') => Some('\r'),
                Some('n') => Some('\n'),
                Some('t') => Some('\t'),
                Some('\\') => Some('\\'),
                _ => None,
            };
            if let Some(ch) = replacement {
                chars.next();
                payload.push(ch);
                continue;
            }
        }
        payload.push(c);
    }
    if payload.trim().is_empty() || payload.len() > 4096 {
        return None;
    }
    let mut unit = || {
        let token = fields.next()?;
        if token.len() > 32 || token.contains(char::is_control) {
            return None;
        }
        let value = token.trim().parse::<f32>().ok()?;
        value.is_finite().then_some(value.clamp(0., 1.))
    };
    let (x, y, w, h) = (unit()?, unit()?, unit()?, unit()?);
    let right = (x + w).min(1.);
    let bottom = (y + h).min(1.);
    if fields.next().is_some() || right <= x || bottom <= y {
        return None;
    }
    Some((kind, payload, [x, y, right, bottom]))
}

// Normalize proof flags without widening the persistent settings schema.
fn proof_value(flag: &str, raw: &str) -> Result<(&'static str, String), String> {
    if flag == "--headless-camera-scan" && raw.contains('\t') {
        return camera_fixture(raw)
            .map(|_| ("_scan", raw.to_owned()))
            .ok_or_else(|| "invalid camera scan fixture".into());
    }
    let value = raw.trim().to_ascii_lowercase();
    let (key, canonical) = match (flag, value.as_str()) {
        ("--headless-monitor", v @ ("spikes" | "dense" | "desktop" | "empty")) => ("_monitor", v),
        ("--headless-timers", v @ ("empty" | "single")) => ("_timers", v),
        ("--headless-camera-scan", "qr") => ("_scan", "qr"),
        ("--headless-camera-scan", "barcode" | "ean13" | "ean-13") => ("_scan", "barcode"),
        ("--headless-card", card)
            if !card.is_empty()
                && card.len() <= 64
                && card.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') =>
        {
            ("_card", card)
        }
        (
            "--headless-weather",
            scene @ ("week" | "clear" | "overcast" | "rain" | "storm" | "snow"),
        ) => ("_weather", scene),
        ("--headless-weather", hour) => {
            let hour = hour.parse::<u64>().map_err(|_| "invalid forecast hour")?;
            return Ok(("_weather", hour.min(7).to_string()));
        }
        ("--weather-units", "metric" | "celsius" | "c") => ("_weather_units", "c"),
        ("--weather-units", "imperial" | "fahrenheit" | "f") => ("_weather_units", "f"),
        ("--accent", "mono") => ("accent", "monochrome"),
        ("--accent", v @ ("sapphire" | "monochrome" | "copper" | "teal")) => ("accent", v),
        // Thread is controlled independently by --blood.
        ("--icon", "velvet" | "velvet-blood") => ("app_icon", "velvet"),
        ("--icon", _) => ("app_icon", "vamp"),
        _ => return Err(format!("invalid value for {flag}")),
    };
    Ok((key, canonical.to_owned()))
}

fn proof_fallbacks(raw: &str) -> Result<Vec<String>, String> {
    let mut keys = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for token in raw.split(',').map(|part| part.trim().to_lowercase()) {
        let key = match token.as_str() {
            "" | "none" => continue,
            "ai" | "ask" | "cmd:chat" => "cmd:chat".to_owned(),
            other => {
                let keyword = other.strip_prefix("ql:").unwrap_or(other);
                if keyword.is_empty()
                    || keyword.contains([':', '/'])
                    || keyword.contains(char::is_whitespace)
                    || keyword.contains(char::is_control)
                {
                    return Err("invalid fallback keyword".into());
                }
                format!("ql:{keyword}")
            }
        };
        if seen.insert(key.clone()) {
            keys.push(key);
        }
    }
    Ok(keys)
}

impl Start {
    pub fn launcher(&self, home: std::path::PathBuf, demo: bool) -> Launcher {
        if demo {
            Launcher::demo_catalog(home, self.synthetic_catalog)
        } else {
            Launcher::with_roots(home, false, &self.roots)
        }
    }

    pub fn parse(&mut self, args: &mut Vec<String>) -> Result<bool, String> {
        let Some(flag) = args.first().cloned() else {
            return Ok(false);
        };
        let mut value = || {
            if args.len() >= 2 {
                Ok(args.remove(1))
            } else {
                Err(format!("missing value for {flag}"))
            }
        };
        match flag.as_str() {
            "--shader-dir" => {
                let dir = value()?;
                if dir.trim().is_empty() || dir.contains(['\n', '\r']) {
                    return Err("expected shader directory".into());
                }
                self.overrides.insert("_shader_dir".into(), dir.into());
            }
            "--root" => {
                let root = value()?;
                if root.contains(['\r', '\n']) || !std::path::Path::new(&root).is_absolute() {
                    return Err("root must be an absolute directory".into());
                }
                self.roots.push(root);
            }
            "--mode" | "--headless-mode" => {
                self.headless_mode = flag == "--headless-mode";
                self.mode = value()?.trim().to_ascii_lowercase();
                if self.mode.is_empty() {
                    return Err("expected a view".into());
                }
                if let Some(number) = self
                    .mode
                    .strip_prefix("onboarding-")
                    .or_else(|| self.mode.strip_prefix("welcome-"))
                {
                    self.lesson = tour_index(number)?;
                    self.mode = "tour".into();
                }
            }
            "--show" | "--toggle" => {
                self.hidden = false;
                self.visibility = Some(if args[0] == "--toggle" {
                    "toggle"
                } else {
                    "show"
                });
            }
            "--hidden" | "--background" => self.hidden = true,
            "--resident" => self.resident = true,
            "--pin-dev" => self.pin_dev = true,
            "--knobs" => self.mode = "glass".into(),
            "--hotkey" => self.hotkey = Some(value()?),
            "--glass" => {
                self.glass = Some(
                    silex::settings::glass::preset(&value()?)
                        .ok_or("unknown glass preset")?
                        .into(),
                )
            }
            "--lab-gif" => self.lab_gif = true,
            "--perf" => self.perf = true,
            // The v0.1.3 Linux shell consumes both switches and writes only
            // --headless-render. Never create a second file from --png-main.
            "--png-main" => {
                value()?;
            }
            "--sheet" => {}
            "--settings-tab" => {
                let tab = value()?.trim().to_ascii_lowercase();
                if !SETTINGS_TABS.contains(&tab.as_str()) {
                    return Err("Unknown settings tab".into());
                }
                self.settings_tab = Some(tab);
            }
            "--settings-page" => {
                let page = value()?.trim().to_ascii_lowercase();
                if !SETTINGS_PAGES.contains(&page.as_str()) {
                    return Err("Unknown settings page".into());
                }
                self.settings_page = Some(page);
            }
            "--blood" => self.thread = true,
            "--onboarding" => self.mode = "tour".into(),
            "--onboarding-step" => {
                self.lesson = tour_index(&value()?)?;
                self.mode = "tour".into();
            }
            "--headless-render" => self.render = Some(value()?),
            "--headless-query" => self.query = capture_text(value()?),
            "--headless-downs" => {
                self.downs = value()?
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n <= 720)
                    .ok_or("expected 0 to 720 selection steps")?;
            }
            "--headless-ticks" => {
                self.ticks = Some(
                    value()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n <= 720)
                        .ok_or("expected 0 to 720 ticks")?,
                )
            }
            "--headless-actions-query" => {
                let query = capture_text(value()?);
                if query.chars().any(char::is_control) {
                    return Err("invalid action filter character".into());
                }
                self.actions_query = query;
                self.actions = true;
            }
            "--widgets" => {
                let slugs = value()?;
                if slugs.len() > 1024 || slugs.chars().any(char::is_control) {
                    return Err("Invalid widget list".into());
                }
                self.overrides.insert("_widgets".into(), slugs.into());
            }
            "--headless-strip" => {
                self.overrides.insert("_strip".into(), true.into());
            }
            "--headless-cmd-held" => self.command = true,
            "--headless-confetti" => {
                self.confetti = Some(value()?.parse::<u64>().unwrap_or(0).min(60_000) as u32)
            }
            "--confetti-seed" => self.seed = value()?.parse().ok(),
            "--reduced-motion" => self.reduced = true,
            "--headless-monitor"
            | "--headless-timers"
            | "--headless-camera-scan"
            | "--headless-card"
            | "--headless-weather"
            | "--weather-units"
            | "--accent"
            | "--icon" => {
                let (key, v) = proof_value(&flag, &value()?)?;
                self.overrides.insert(key.into(), v.into());
            }
            "--light" | "--dark" => {
                self.overrides.insert("appearance".into(), flag[2..].into());
            }
            "--fallbacks" => {
                let input = value()?;
                if input.is_empty() {
                    self.overrides.remove("search.fallbacks");
                } else {
                    let keys = proof_fallbacks(&input)?;
                    self.overrides
                        .insert("search.fallbacks".into(), serde_json::json!(keys));
                }
            }
            "--headless-pin" => self.pin = true,
            "--headless-actions" => self.actions = true,
            _ => return Ok(false),
        }
        args.remove(0);
        Ok(true)
    }
    pub fn apply(&self, app: &mut Launcher) -> Result<(), String> {
        let mode = match self.mode.as_str() {
            "" | "main" | "home" => "root",
            "clip" => "clipboard",
            "gifs" => "gif",
            "cam" | "mirror" => "camera",
            "proc" | "procs" | "kill" => "processes",
            "dict" | "define" => "dictionary",
            "thesaurus" | "etymology" | "etym" => {
                let tab = if self.mode == "thesaurus" { 1 } else { 2 };
                app.options.insert("_dictionary_tab".into(), tab.into());
                "dictionary"
            }
            "timer" | "countdown" => "timers",
            "tab" => "tabs",
            "window" | "win" | "switcher" => "windows",
            "menu_items" | "menu-items" | "menuitems" | "menu" => "menus",
            "calc-history" | "calc_history" | "calchistory" => "history",
            "calendar" | "cal" => "schedule",
            "contact" | "people" | "addressbook" => "contacts",
            "system-monitor" | "system_monitor" | "sysmon" => "monitor",
            "translator" | "translation" => "translate",
            "chat" | "opencode" | "ask" => "ai",
            "disk" => "storage",
            "widget" => "widgets",
            "sound" | "volume" => "audio",
            "bt" => "bluetooth",
            "snippet" | "snip" => "snippets",
            "quicklink" | "ql" => "quicklinks",
            "prefs" | "preferences" => "settings",
            "studio3d" | "3d" | "app-icon" | "app_icon" | "icon" => "shell",
            "onboarding" | "welcome" => "tour",
            "plugins" => "plugin",
            "files" => "file",
            x => x,
        };
        let mode = match mode {
            "camera" | "audio" | "bluetooth" | "speedtest" => {
                app.options.insert("_overlay".into(), mode.into());
                "root"
            }
            x => x,
        };
        if self.settings_tab.is_some() || self.settings_page.is_some() {
            if !app.demo && self.settings_page.is_some() {
                return Err("Settings page examples require --demo".into());
            }
            app.set_mode("settings")?;
            for (key, v) in [
                ("_settings_tab", &self.settings_tab),
                ("_settings_page", &self.settings_page),
            ] {
                if let Some(v) = v {
                    app.options.insert(key.into(), v.clone().into());
                }
            }
        } else {
            let mode = if app.demo
                && matches!(mode, "root" | "schedule" | "create-event")
                && self
                    .overrides
                    .get("_card")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| matches!(s, "create-event" | "create-event-hover"))
            {
                if !self.query.trim().is_empty() {
                    app.options
                        .insert("_event_query".into(), self.query.clone().into());
                }
                "create-event"
            } else if app.demo
                && matches!(mode, "root" | "clipboard" | "emoji")
                && let Some(card) = self.overrides.get("_card").and_then(|v| v.as_str())
                && matches!(
                    card,
                    "ask-clip" | "save-snippet" | "combo" | "combo-new" | "combo-offer"
                )
            {
                match card {
                    "ask-clip" => "ai",
                    "save-snippet" => "snippets",
                    _ => "emoji",
                }
            } else if app.demo && self.mode.is_empty() {
                match self.overrides.get("_card").and_then(|v| v.as_str()) {
                    Some("save-snippet" | "create-snippet" | "edit-snippet" | "snippets-empty") => {
                        "snippets"
                    }
                    Some(
                        "new-quicklink"
                        | "edit-quicklink"
                        | "quicklink-apps"
                        | "quicklink-apps-hover",
                    ) => "quicklinks",
                    Some(c) if c.starts_with("translate-") || c == "languages" => "translate",
                    Some(c) if c.starts_with("gif-") => "gif",
                    Some(c) if c.starts_with("speedtest-") => {
                        app.options.insert("_overlay".into(), "speedtest".into());
                        "root"
                    }
                    _ => mode,
                }
            } else {
                mode
            };
            if let Err(error) = app.set_mode(mode) {
                if !self.headless_mode || !app.demo {
                    return Err(error);
                }
                app.set_mode("root")?;
            }
        }
        for (key, value) in &self.overrides {
            if app.demo || key == "_shader_dir" {
                app.options.insert(key.clone(), value.clone());
            }
        }
        if self.perf {
            app.options.insert("_perf".into(), true.into());
        }
        if app.demo && (self.lab_gif || app.mode == "gif") {
            app.options.insert("labs.gif_mode".into(), true.into());
        }
        if app.demo && self.thread {
            app.options.insert("app_icon_thread".into(), true.into());
        }
        for (key, v) in [("glass.preset", &self.glass), ("_hotkey", &self.hotkey)] {
            if let Some(v) = v {
                app.options.insert(key.into(), v.clone().into());
            }
        }
        for (key, v) in [
            ("_hidden", self.hidden),
            ("_reduced_motion", self.reduced),
            ("_resident", self.resident),
            ("_pin_dev", self.pin_dev),
        ] {
            if v {
                app.options.insert(key.into(), true.into());
            }
        }
        if self.lesson > 0 {
            app.options.insert("_lesson".into(), self.lesson.into());
        }
        Ok(())
    }
}
#[test]
fn launch_flags_preserve_quoted_terms_and_reject_bad_ranges() {
    let mut s = Start::default();
    let mut args = vec![
        "--headless-query".into(),
        "two words".into(),
        "--headless-downs".into(),
        "4".into(),
        "--headless-pin".into(),
        "--onboarding-step".into(),
        "3".into(),
        "ctl".into(),
    ];
    while s.parse(&mut args).unwrap() {}
    assert_eq!(args, ["ctl"]);
    assert_eq!(s.query, "two words");
    assert!(s.pin);
    assert_eq!(s.downs, 4);
    assert_eq!(s.lesson, 2);
    for (flag, value) in [
        ("--root", "relative"),
        ("--headless-ticks", "999999"),
        ("--headless-downs", "721"),
        ("--headless-actions-query", "a\nb"),
        ("--onboarding-step", "0"),
    ] {
        assert!(s.parse(&mut vec![flag.into(), value.into()]).is_err());
    }
}

#[test]
fn capture_arguments_match_the_linux_text_buffers_and_flood_bounds() {
    let prefix = "é".repeat(127);
    let mut args = vec![
        "--headless-mode".into(),
        "nonsense".into(),
        "--headless-query".into(),
        format!("{prefix}🦀"),
        "--headless-actions-query".into(),
        "a".repeat(300),
        "--headless-confetti".into(),
        u64::MAX.to_string(),
        "--confetti-seed".into(),
        "invalid".into(),
    ];
    let mut start = Start::default();
    while start.parse(&mut args).unwrap() {}
    assert!(args.is_empty());
    assert_eq!(start.query, prefix);
    assert_eq!(start.actions_query, "a".repeat(255));
    assert_eq!(start.confetti, Some(60_000));
    assert_eq!(start.seed, None);
    let mut app = Launcher::demo_catalog(Default::default(), true);
    start.apply(&mut app).unwrap();
    assert_eq!(app.mode, "root");
    start
        .parse(&mut vec!["--headless-confetti".into(), "oops".into()])
        .unwrap();
    assert_eq!(start.confetti, Some(0));
}

#[test]
fn proof_overrides_reach_the_in_memory_panel() {
    let mut args =
        "--headless-mode camera --headless-camera-scan qr --light --fallbacks ai,gh --accent teal"
            .split_whitespace()
            .map(String::from)
            .collect();
    let mut start = Start::default();
    while start.parse(&mut args).unwrap() {}
    let mut app = Launcher::new(std::path::PathBuf::new(), true);
    start.apply(&mut app).unwrap();
    assert_eq!(app.options["_scan"], "qr");
    assert_eq!(app.options["_overlay"], "camera");
    assert_eq!(app.options["appearance"], "light");
    assert_eq!(app.options["accent"], "teal");
    assert_eq!(
        app.options["search.fallbacks"],
        serde_json::json!(["cmd:chat", "ql:gh"])
    );
}

#[test]
fn widget_flags_do_not_override_live_preferences() {
    let mut start = Start::default();
    let mut args = vec![
        "--headless-strip".into(),
        "--widgets".into(),
        "weather,price:BTC".into(),
        "ctl".into(),
    ];
    while start.parse(&mut args).unwrap() {}
    assert_eq!(args, ["ctl"]);
    let mut app = Launcher::new(Default::default(), true);
    app.demo = false;
    start.apply(&mut app).unwrap();
    assert!(!app.options.contains_key("_strip") && !app.options.contains_key("_widgets"));
    app.demo = true;
    start.apply(&mut app).unwrap();
    assert_eq!(app.options["_strip"], true);
    assert_eq!(app.options["_widgets"], "weather,price:BTC");
    assert!(start.parse(&mut vec!["--widgets".into()]).is_err());
}

#[test]
fn clipboard_and_combo_proofs_route_even_with_explicit_mode() {
    for (mode, card, expected) in [
        ("root", "create-event", "create-event"),
        ("schedule", "create-event-hover", "create-event"),
        ("clipboard", "ask-clip", "ai"),
        ("clipboard", "save-snippet", "snippets"),
        ("root", "combo", "emoji"),
        ("emoji", "combo-offer", "emoji"),
    ] {
        let mut start = Start::default();
        let mut args = vec![
            "--headless-mode".into(),
            mode.into(),
            "--headless-card".into(),
            card.into(),
        ];
        while start.parse(&mut args).unwrap() {}
        let mut app = Launcher::new(Default::default(), true);
        start.apply(&mut app).unwrap();
        assert_eq!(app.mode, expected);
    }
}

#[test]
fn glass_and_diagnostic_flags_are_scoped_to_the_launch() {
    let mut start = Start::default();
    let mut args = vec![
        "--glass".into(),
        "Custom6".into(),
        "--lab-gif".into(),
        "--perf".into(),
    ];
    while start.parse(&mut args).unwrap() {}
    let mut app = Launcher::new(Default::default(), true);
    app.demo = false;
    start.apply(&mut app).unwrap();
    assert_eq!(app.options["glass.preset"], "custom6");
    assert_eq!(app.options["_perf"], true);
    assert!(!app.options.contains_key("labs.gif_mode"));
    app.demo = true;
    start.apply(&mut app).unwrap();
    assert_eq!(app.options["labs.gif_mode"], true);
    assert!(
        start
            .parse(&mut vec!["--glass".into(), "custom7".into()])
            .is_err()
    );
}

#[test]
fn legacy_capture_options_leave_the_single_output_unchanged() {
    let mut start = Start::default();
    let mut args = [
        "--headless-render",
        "frame.png",
        "--sheet",
        "--png-main",
        "ignored.png",
        "--headless-mode",
        "settings",
    ]
    .map(String::from)
    .to_vec();
    while start.parse(&mut args).unwrap() {}
    assert!(args.is_empty());
    assert_eq!(start.render.as_deref(), Some("frame.png"));
    assert_eq!(start.mode, "settings");
    assert!(start.parse(&mut vec!["--png-main".into()]).is_err());
}

#[test]
fn view_aliases_route_to_desktop_panels_and_overlays() {
    for (name, expected) in [
        (" MAIN ", "root"),
        ("CLIP", "clipboard"),
        ("gifs", "gif"),
        ("procs", "processes"),
        ("define", "dictionary"),
        ("countdown", "timers"),
        ("tab", "tabs"),
        ("switcher", "windows"),
        ("menu_items", "menus"),
        ("calc-history", "history"),
        ("cal", "schedule"),
        ("people", "contacts"),
        ("sysmon", "monitor"),
        ("translation", "translate"),
        ("opencode", "ai"),
        ("disk", "storage"),
        ("widget", "widgets"),
        ("snip", "snippets"),
        ("ql", "quicklinks"),
        ("preferences", "settings"),
        ("icon", "shell"),
        ("welcome", "tour"),
        ("plugins", "plugin"),
    ] {
        let mut start = Start::default();
        start
            .parse(&mut vec!["--mode".into(), name.into()])
            .unwrap();
        let mut app = Launcher::new(Default::default(), true);
        start.apply(&mut app).unwrap();
        assert_eq!(app.mode, expected, "{name}");
    }
    for (name, expected) in [
        ("mirror", "camera"),
        ("volume", "audio"),
        ("BT", "bluetooth"),
    ] {
        let mut start = Start::default();
        start
            .parse(&mut vec!["--headless-mode".into(), name.into()])
            .unwrap();
        let mut app = Launcher::new(Default::default(), true);
        start.apply(&mut app).unwrap();
        assert_eq!(app.mode, "root");
        assert_eq!(app.options["_overlay"], expected);
    }
    for (name, tab) in [("thesaurus", 1), ("etym", 2)] {
        let mut app = Launcher::new(Default::default(), true);
        Start {
            mode: name.into(),
            ..Default::default()
        }
        .apply(&mut app)
        .unwrap();
        assert_eq!(app.mode, "dictionary");
        assert_eq!(app.options["_dictionary_tab"], tab);
    }
    let mut start = Start::default();
    assert!(
        start
            .parse(&mut vec!["--mode".into(), "  ".into()])
            .is_err()
    );
    start
        .parse(&mut vec!["--mode".into(), "unknown-view".into()])
        .unwrap();
    assert!(
        start
            .apply(&mut Launcher::new(Default::default(), true))
            .is_err()
    );
}

#[test]
fn numbered_tour_modes_use_the_same_range_as_the_step_flag() {
    for flag in ["--mode", "--headless-mode"] {
        for name in ["onboarding-2", "WELCOME-2"] {
            let mut cli = Start::default();
            cli.parse(&mut vec![flag.into(), name.into()]).unwrap();
            let mut app = Launcher::new(Default::default(), true);
            cli.apply(&mut app).unwrap();
            assert_eq!(app.mode, "tour");
            assert_eq!(app.options["_lesson"], 1);
        }
        for bad in ["onboarding-", "welcome-0", "onboarding-5", "welcome-2x"] {
            assert!(
                Start::default()
                    .parse(&mut vec![flag.into(), bad.into()])
                    .is_err()
            );
        }
    }
}

#[test]
fn dev_pin_is_independent_of_process_residency() {
    let mut app = silex::Launcher::new(Default::default(), true);
    let mut start = Start::default();
    for flag in ["--resident", "--pin-dev", "--toggle"] {
        assert!(start.parse(&mut vec![flag.into()]).unwrap());
    }
    start.apply(&mut app).unwrap();
    assert_eq!(start.visibility, Some("toggle"));
    assert!(app.options.contains_key("_pin_dev"));
    assert!(!silex::automation::pin_panel(&mut app, "toggle"));
    assert!(!app.options.contains_key("_pin_dev"));
    assert!(app.options.contains_key("_resident"));
}

#[test]
fn reduced_motion_reaches_interactive_sessions_without_persistence() {
    let mut start = Start::default();
    let mut args = vec!["--reduced-motion".into()];
    assert!(start.parse(&mut args).unwrap());
    let mut app = silex::Launcher::new(Default::default(), true);
    start.apply(&mut app).unwrap();
    assert_eq!(
        app.options.get("_reduced_motion"),
        Some(&serde_json::Value::Bool(true))
    );
    let next = silex::Launcher::new(Default::default(), true);
    assert!(!next.options.contains_key("_reduced_motion"));
}

#[test]
fn proof_aliases_are_local_to_demo_launches() {
    for (flag, raw, key, expected) in [
        ("--headless-camera-scan", " EAN-13 ", "_scan", "barcode"),
        ("--headless-camera-scan", "ean13", "_scan", "barcode"),
        ("--headless-timers", "SINGLE", "_timers", "single"),
        ("--weather-units", "Metric", "_weather_units", "c"),
        ("--weather-units", "CELSIUS", "_weather_units", "c"),
        ("--weather-units", "imperial", "_weather_units", "f"),
        ("--weather-units", "Fahrenheit", "_weather_units", "f"),
        ("--headless-weather", "12", "_weather", "7"),
        ("--headless-weather", "03", "_weather", "3"),
        ("--headless-weather", "storm", "_weather", "storm"),
        ("--accent", " Mono ", "accent", "monochrome"),
        ("--icon", "Velvet-blood", "app_icon", "velvet"),
        ("--icon", "retired", "app_icon", "vamp"),
    ] {
        assert_eq!(proof_value(flag, raw).unwrap(), (key, expected.to_owned()));
    }
    for (flag, value) in [
        ("--headless-camera-scan", "QR\tdata"),
        ("--headless-weather", "-1"),
        ("--accent", "missing"),
    ] {
        assert!(proof_value(flag, value).is_err());
    }
    let mut start = Start::default();
    let mut args = [
        "--icon",
        "Velvet-blood",
        "--accent",
        "MONO",
        "--fallbacks",
        " AI, ask, none, ,Cmd:Chat, QL:gh, GH, wiki",
    ]
    .map(String::from)
    .to_vec();
    while start.parse(&mut args).unwrap() {}
    assert!(args.is_empty());
    let mut app = Launcher::new(Default::default(), true);
    app.demo = false;
    let before = app.options.clone();
    start.apply(&mut app).unwrap();
    for key in ["app_icon", "accent", "search.fallbacks"] {
        assert_eq!(app.options.get(key), before.get(key));
    }
    app.demo = true;
    start.apply(&mut app).unwrap();
    assert_eq!(app.options["app_icon"], "velvet");
    assert_eq!(app.options["accent"], "monochrome");
    assert_eq!(
        app.options["search.fallbacks"],
        serde_json::json!(["cmd:chat", "ql:gh", "ql:wiki"])
    );
    assert_ne!(
        app.options.get("app_icon_thread"),
        Some(&serde_json::json!(true))
    );
    assert!(proof_fallbacks("none, ,None").unwrap().is_empty());
    assert!(proof_fallbacks("cmd:quit").is_err());
}

#[test]
fn camera_proofs_validate_bounded_tsv_without_changing_payload_case() {
    let flag = "--headless-camera-scan";
    let raw = "qr\tAbC\\n東京\\tZ\\\\Q\t-1\t.25\t0.5\t2";
    assert_eq!(proof_value(flag, raw).unwrap(), ("_scan", raw.to_owned()));
    assert_eq!(
        camera_fixture(raw).unwrap(),
        ("QR", "AbC\n東京\tZ\\Q".to_owned(), [0., 0.25, 0.5, 1.])
    );
    for invalid in [
        "QR\tok\t0\t0\tNaN\t1",
        "QR\tok\t0\t0\t1\tinf",
        "QR\tok\t0\t0\t1\t1\textra",
        "QR\t\\n\t0\t0\t1\t1",
        "unknown\tok\t0\t0\t1\t1",
        "QR\n\tok\t0\t0\t1\t1",
        "QR\tok\t1\t0\t1\t1",
        "QR\tok\nnew\t0\t0\t1\t1",
        "QR\tok\t0\t0\t0\t1",
    ] {
        assert!(proof_value(flag, invalid).is_err());
    }
    assert!(proof_value(flag, &format!("QR\t{}\t0\t0\t1\t1", "x".repeat(4097))).is_err());
    for alias in ["cam", "mirror", "camera"] {
        let mut start = Start::default();
        let mut args = ["--headless-mode", alias, flag, raw]
            .map(String::from)
            .to_vec();
        while start.parse(&mut args).unwrap() {}
        let mut app = Launcher::new(Default::default(), true);
        start.apply(&mut app).unwrap();
        assert_eq!(app.options["_overlay"], "camera");
        assert_eq!(app.options["_scan"], raw);
        let mut live = Launcher::new(Default::default(), true);
        live.demo = false;
        start.apply(&mut live).unwrap();
        assert!(!live.options.contains_key("_scan"));
    }
}
