//! Only navigation is allowed from untrusted links.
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

pub fn navigation(input: &str) -> Result<Navigation, String> {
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
    let slug = match route.as_str() {
        "search" => "root",
        other => other
            .strip_prefix("mode/")
            .ok_or("only navigation links are supported")?,
    };
    let mode = match slug {
        "chat" => "ai",
        "menu_items" => "menus",
        "calc-history" => "history",
        "studio3d" => "shell",
        "onboarding" => "tour",
        "root" | "schedule" | "weather" | "translate" | "timers" | "contacts" | "settings"
        | "emoji" | "clipboard" | "quicklinks" | "snippets" | "calculator" | "file" | "app"
        | "processes" | "dictionary" | "tabs" | "windows" | "storage" | "widgets" | "monitor"
        | "gif" => slug,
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
            "timers" | "widgets" | "monitor" | "tour" | "shell" => {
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
