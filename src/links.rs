//! Only navigation is allowed from untrusted links.
mod open;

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

#[derive(Debug, PartialEq, Eq)]
pub struct Navigation {
    pub mode: String,
    pub query: String,
    pub settings_tab: Option<String>,
}

impl Navigation {
    pub fn opens_overlay(&self) -> bool {
        matches!(
            self.mode.as_str(),
            "audio" | "bluetooth" | "camera" | "speedtest"
        )
    }
}

fn decode(value: &str) -> Result<String, String> {
    // This is a URL component, not an HTML form. Keep '+' literal for C++ and sums.
    let mut input = value.bytes();
    let mut bytes = Vec::with_capacity(value.len().min(1024));
    while let Some(b) = input.next() {
        if bytes.len() == 1024 {
            return Err("query too long".into());
        }
        bytes.push(if b == b'%' {
            let mut nibble = || {
                input
                    .next()
                    .and_then(|b| char::from(b).to_digit(16))
                    .ok_or("invalid encoding")
            };
            (nibble()? * 16 + nibble()?) as u8
        } else {
            b
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| "invalid UTF-8")?;
    if text.chars().any(char::is_control) {
        return Err("invalid query".into());
    }
    Ok(text)
}

fn split(input: &str) -> Result<(String, &str), String> {
    if input.len() > 4096 || input.bytes().any(|b| b <= b' ' || b == 127) || input.contains('#') {
        return Err("invalid link".into());
    }
    let (scheme, raw) = input.split_once("://").ok_or("invalid scheme")?;
    if !scheme.eq_ignore_ascii_case("switchblade") && !scheme.eq_ignore_ascii_case("silex") {
        return Err("invalid scheme".into());
    }
    let (route, args) = raw.split_once('?').unwrap_or((raw, ""));
    let route = route
        .strip_suffix('/')
        .unwrap_or(route)
        .to_ascii_lowercase();
    Ok((route, args))
}

/// Resolve reference aliases before applying the platform catalog.
pub fn check_platform(input: &str) -> Result<(), String> {
    check_on(
        input,
        if cfg!(windows) {
            'w'
        } else if cfg!(target_os = "macos") {
            'm'
        } else {
            'l'
        },
    )
}

fn check_on(input: &str, platform: char) -> Result<(), String> {
    let (route, _) = split(input)?;
    if input
        .split_once("://")
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("silex"))
    {
        return Ok(());
    }
    if let Some(name) = route.strip_prefix("command/") {
        return available(name, platform)
            .then_some(())
            .ok_or_else(|| "command unavailable on this platform".into());
    }
    let target = navigation(input)?;
    if platform == 'l' && target.settings_tab.as_deref() == Some("permissions") {
        return Err("settings tab unavailable on this platform".into());
    }
    let slug = match target.mode.as_str() {
        "ai" => "chat",
        "menus" => "menu_items",
        "history" => "calc-history",
        "shell" => "studio3d",
        "tour" => "onboarding",
        mode => mode,
    };
    if include_str!("control/offline/discovery.tsv")
        .lines()
        .any(|line| {
            let mut fields = line.split('\t');
            fields.next().is_some_and(|mask| mask.contains(platform))
                && fields.next() == Some("mode")
                && fields.next() == Some(slug)
        })
    {
        Ok(())
    } else {
        Err("mode unavailable on this platform".into())
    }
}

#[test]
fn live_reference_modes_and_settings_respect_platforms_after_alias_resolution() {
    for line in include_str!("control/offline/discovery.tsv").lines() {
        let mut fields = line.split('\t');
        let mask = fields.next().unwrap();
        if fields.next() != Some("mode") {
            continue;
        }
        let url = format!("switchblade://mode/{}", fields.next().unwrap());
        for platform in ['l', 'm', 'w'] {
            assert_eq!(
                check_on(&url, platform).is_ok(),
                mask.contains(platform),
                "{platform} {url}"
            );
        }
    }
    for alias in [
        "CAM/",
        "bt",
        "cal",
        "tab",
        "switcher",
        "menus",
        "icon",
        "people",
        "prefs?tab=%50ermissions",
    ] {
        let url = format!("SwItChBlAdE://mode/{alias}");
        assert!(check_on(&url, 'l').is_err());
        assert!(check_on(&url, 'w').is_ok());
    }
    assert!(check_on("switchblade://mode/disk", 'w').is_err());
    assert!(check_on("silex://mode/disk", 'w').is_ok());
    assert!(check_on("switchblade://search?q=test", 'l').is_ok());
}

fn available(name: &str, platform: char) -> bool {
    include_str!("control/offline/commands.tsv")
        .lines()
        .any(|line| {
            let mut fields = line.split('\t');
            fields.next().is_some_and(|mask| mask.contains(platform))
                && fields.next().and_then(|id| id.strip_prefix("cmd:")) == Some(name)
        })
}

#[test]
fn platform_counts_include_denied_commands_without_authorizing_them() {
    for (platform, expected) in [
        ('l', [21, 18, 39, 1]),
        ('m', [33, 31, 46, 3]),
        ('w', [31, 27, 46, 3]),
    ] {
        let mut counts = [0; 4];
        for line in include_str!("control/offline/discovery.tsv").lines() {
            let mut fields = line.split('\t');
            if fields.nth(1) != Some("action") {
                continue;
            }
            let id = fields.next().unwrap().strip_prefix("cmd:").unwrap();
            if available(id, platform) {
                let slot = ["open", "stage", "run", "deny"]
                    .iter()
                    .position(|p| Some(*p) == line.split('\t').next_back())
                    .unwrap();
                counts[slot] += 1;
            }
        }
        assert_eq!(counts, expected);
    }
    assert_eq!(
        check_platform("SWITCHBLADE://COMMAND/CAMERA/").is_ok(),
        cfg!(any(windows, target_os = "macos"))
    );
    assert!(check_platform("silex://command/camera").is_ok());
}

/// Only a direct desktop launch can select an action for later review.
/// Return a catalog identifier, never a query assembled from user input.
pub fn desktop_stage(input: &str) -> Option<&'static str> {
    catalog_command(input, "stage")
}

/// Only the explicit run-link subcommand may opt in to background actions.
pub fn background_command(input: &str) -> Option<&'static str> {
    catalog_command(input, "run")
}

fn catalog_command(input: &str, policy: &str) -> Option<&'static str> {
    let (route, args) = split(input).ok()?;
    if !args.is_empty() {
        return None;
    }
    let name = route.strip_prefix("command/")?;
    include_str!("control/offline/discovery.tsv")
        .lines()
        .find_map(|line| {
            let mut fields = line.split('\t');
            if fields.nth(1)? != "action" {
                return None;
            }
            let id = fields.next()?;
            (fields.next()? == policy && id.strip_prefix("cmd:")? == name).then_some(id)
        })
}

#[test]
fn stage_is_not_a_control_command() {
    let mut count = 0;
    let mut runnable = 0;
    for line in include_str!("control/offline/discovery.tsv").lines() {
        let mut fields = line.split('\t');
        if fields.nth(1) != Some("action") {
            continue;
        }
        let id = fields.next().unwrap();
        let url = format!(
            "SILEX://COMMAND/{}/",
            id.strip_prefix("cmd:").unwrap().to_uppercase()
        );
        let policy = fields.next();
        if policy == Some("run") {
            assert_eq!(background_command(&url), Some(id));
            assert!(navigation(&url).is_err());
            assert_eq!(background_command(&format!("{url}?q=run")), None);
            runnable += 1;
        } else {
            assert_eq!(background_command(&url), None);
        }
        if policy == Some("stage") {
            assert_eq!(desktop_stage(&url), Some(id));
            assert!(navigation(&url).is_err());
            assert!(desktop_stage(&format!("{url}?q=go")).is_none());
            count += 1;
        } else {
            assert_eq!(desktop_stage(&url), None);
        }
    }
    assert_eq!(count, 31);
    assert_eq!(runnable, 46);
    for url in [
        "other://command/restart",
        "silex://command/restart#go",
        "silex://command/restart/sub",
        "silex://command/%72estart",
        "silex://command/unknown",
    ] {
        assert_eq!(desktop_stage(url), None);
    }
}

pub fn navigation(input: &str) -> Result<Navigation, String> {
    let (route, args) = split(input)?;
    if let Some(id) = route.strip_prefix("command/") {
        if !args.is_empty() {
            return Err("navigation commands do not take parameters".into());
        }
        let mode = open::destination(id).ok_or("command is not a navigation target")?;
        return Ok(Navigation {
            mode: mode.to_owned(),
            query: String::new(),
            settings_tab: None,
        });
    }
    let slug = match route.as_str() {
        "search" => "root",
        other => other
            .strip_prefix("mode/")
            .ok_or("only navigation links are supported")?,
    };
    // Keep this list narrower than the CLI startup modes. A link can
    // originate outside the application and may only select a view.
    let mode = match slug {
        "root" | "main" | "home" => "root",
        "clipboard" | "clip" => "clipboard",
        "gif" | "gifs" => "gif",
        "audio" | "sound" | "volume" => "audio",
        "bluetooth" | "bt" => "bluetooth",
        "camera" | "cam" | "mirror" => "camera",
        "speedtest" => "speedtest",
        "processes" | "proc" | "procs" | "kill" => "processes",
        "dictionary" | "dict" | "define" | "thesaurus" | "etymology" | "etym" => "dictionary",
        "timers" | "timer" | "countdown" => "timers",
        "tabs" | "tab" => "tabs",
        "windows" | "window" | "win" | "switcher" => "windows",
        "menu_items" | "menu-items" | "menuitems" | "menus" | "menu" => "menus",
        "calc-history" | "calc_history" | "calchistory" => "history",
        "schedule" | "calendar" | "cal" => "schedule",
        "contacts" | "contact" | "people" | "addressbook" => "contacts",
        "monitor" | "system-monitor" | "system_monitor" | "sysmon" => "monitor",
        "translate" | "translator" | "translation" => "translate",
        "chat" | "opencode" | "ask" => "ai",
        "storage" | "disk" => "storage",
        "widgets" | "widget" => "widgets",
        "snippets" | "snippet" | "snip" => "snippets",
        "quicklinks" | "quicklink" | "ql" => "quicklinks",
        "settings" | "prefs" | "preferences" => "settings",
        "studio3d" | "3d" | "app-icon" | "app_icon" | "icon" => "shell",
        "onboarding" | "welcome" | "tour" => "tour",
        "file" | "files" => "file",
        "weather" | "emoji" | "calculator" | "app" => slug,
        _ => return Err("unknown mode".into()),
    };
    let mut target = Navigation {
        mode: mode.to_owned(),
        query: String::new(),
        settings_tab: None,
    };
    if !args.is_empty() {
        if args.contains('&') {
            return Err("expected one parameter".into());
        }
        match mode {
            "settings" => {
                let tab =
                    decode(args.strip_prefix("tab=").ok_or("expected tab")?)?.to_ascii_lowercase();
                if !SETTINGS_TABS.contains(&tab.as_str()) {
                    return Err("unknown settings tab".into());
                }
                target.settings_tab = Some(tab);
            }
            "timers" | "widgets" | "monitor" | "tour" | "shell" | "camera" | "speedtest" => {
                return Err("mode does not accept a query".into());
            }
            _ => target.query = decode(args.strip_prefix("q=").ok_or("expected q")?)?,
        }
    }
    Ok(target)
}

pub fn parse(input: &str) -> Result<(String, String), String> {
    let link = navigation(input)?;
    if link.settings_tab.is_some() {
        return Err("settings tab requires desktop".into());
    }
    Ok((link.mode, link.query))
}

#[test]
fn route_validation() {
    assert_eq!(
        parse("switchblade://search?q=20%25%20off%20150").unwrap().1,
        "20% off 150"
    );
    for bad in [
        "switchblade://command/restart",
        "switchblade://mode/../clipboard",
        "silex://search?q=%0a",
        "silex://search?q=%zz",
        "silex://search?q=one&q=two",
        "silex://search?q=%ff",
    ] {
        assert!(parse(bad).is_err())
    }
}

#[test]
fn navigation_decodes_once_and_counts_decoded_bytes() {
    for (encoded, expected) in [
        ("c++", "c++"),
        ("2%2B2", "2+2"),
        ("a%26b%3Dc", "a&b=c"),
        ("%2520", "%20"),
        ("%EF%BF%BD", "�"),
        ("%E6%97%A5", "日"),
    ] {
        assert_eq!(
            parse(&format!("SWITCHBLADE://SEARCH/?q={encoded}"))
                .unwrap()
                .1,
            expected
        );
    }
    let full = "%C3%A9".repeat(512);
    assert_eq!(
        parse(&format!("silex://search?q={full}")).unwrap().1.len(),
        1024
    );
    assert!(parse(&format!("silex://search?q={full}a")).is_err());
    for path in [
        "search?q=a b",
        "mode/root//",
        "mode/%2e",
        "mode/timers?q=",
        "mode/settings?q=x",
        "mode/settings?tab=other",
        "mode/settings?tab=general&q=x",
        "search?q=%C2%80",
        "search?q=%C0%AF",
        "search?q=%ed%a0%80",
        "search?q=%",
        "search?q=%A",
    ] {
        assert!(navigation(&format!("silex://{path}")).is_err(), "{path}");
    }
}

#[test]
fn settings_tabs_are_not_search_queries() {
    for &tab in SETTINGS_TABS {
        let dest = navigation(&format!(
            "Silex://MODE/Settings/?tab={}",
            tab.to_uppercase()
        ))
        .unwrap();
        assert_eq!(dest.mode, "settings");
        assert!(dest.query.is_empty());
        assert_eq!(dest.settings_tab.as_deref(), Some(tab));
    }
    assert_eq!(
        parse("switchblade://mode/CALC-history?q=2+2").unwrap(),
        ("history".into(), "2+2".into())
    );
}

#[test]
fn mode_aliases_inherit_the_destination_parameter_policy() {
    for (canonical, aliases) in [
        ("root", "home main"),
        ("clipboard", "clip"),
        ("gif", "gifs"),
        ("audio", "sound volume"),
        ("bluetooth", "bt"),
        ("camera", "cam mirror"),
        ("processes", "proc procs kill"),
        ("dictionary", "dict define thesaurus etymology etym"),
        ("timers", "timer countdown"),
        ("tabs", "tab"),
        ("windows", "window win switcher"),
        ("menu_items", "menu-items menuitems menus menu"),
        ("calc-history", "calc_history calchistory"),
        ("schedule", "calendar cal"),
        ("contacts", "contact people addressbook"),
        ("monitor", "system-monitor system_monitor sysmon"),
        ("translate", "translator translation"),
        ("chat", "opencode ask"),
        ("storage", "disk"),
        ("widgets", "widget"),
        ("snippets", "snippet snip"),
        ("quicklinks", "quicklink ql"),
        ("settings", "prefs preferences"),
        ("studio3d", "3d app-icon app_icon icon"),
        ("onboarding", "welcome tour"),
        ("file", "files"),
    ] {
        let canonical_link = format!("switchblade://mode/{canonical}");
        let destination = navigation(&canonical_link).unwrap();
        for alias in aliases.split_ascii_whitespace() {
            let url = format!("SILEX://MODE/{}/", alias.to_ascii_uppercase());
            assert_eq!(navigation(&url).unwrap(), destination, "{alias}");
            for params in ["?q=c++", "?tab=APPEARANCE", "?q=a&tab=general"] {
                assert_eq!(
                    navigation(&format!("{url}{params}")),
                    navigation(&format!("{canonical_link}{params}")),
                    "{alias}{params}"
                );
            }
        }
    }
    assert_eq!(
        parse("silex://mode/kill?q=editor").unwrap(),
        ("processes".into(), "editor".into())
    );
}

#[test]
fn landing_pages_reject_parameters_and_keep_executable_routes_closed() {
    for mode in ["camera", "cam", "mirror", "speedtest"] {
        let url = format!("silex://mode/{mode}");
        let target = navigation(&url).unwrap();
        assert!(target.query.is_empty());
        for suffix in ["?q=start", "?run=true", "?preview=true", "/start"] {
            assert!(navigation(&format!("{url}{suffix}")).is_err());
        }
    }
    for name in ["plugin", "plugins", "uninstall", "restart", "open", "run"] {
        assert!(
            navigation(&format!("silex://mode/{name}")).is_err(),
            "{name}"
        );
    }
    for route in [
        "command/kill",
        "command/audio_mute",
        "mode/bt?connect=true",
        "mode/volume?q=100&mute=1",
        "mode/bt/connect",
        "command/emoji?q=yellow",
        "mode/kill/42",
        "mode/home//",
        "mode/%63lip",
    ] {
        assert!(
            navigation(&format!("switchblade://{route}")).is_err(),
            "{route}"
        );
    }
}
