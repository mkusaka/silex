//! Only navigation is allowed from untrusted links.
pub fn parse(input: &str) -> Result<(String, String), String> {
    if input.len() > 4096 || input.chars().any(char::is_control) || input.contains(['#', '\\']) {
        return Err("invalid link".into());
    }
    let raw = input
        .strip_prefix("switchblade://")
        .or_else(|| input.strip_prefix("silex://"))
        .ok_or("invalid scheme")?;
    let (route, args) = raw.split_once('?').unwrap_or((raw, ""));
    let mode = match route {
        "search" => "root",
        s if s.starts_with("mode/") => &s[5..],
        _ => return Err("only navigation links are supported".into()),
    };
    if !matches!(
        mode,
        "schedule"
            | "weather"
            | "translate"
            | "timers"
            | "contacts"
            | "settings"
            | "root"
            | "emoji"
            | "clipboard"
            | "quicklinks"
            | "snippets"
            | "calculator"
            | "file"
            | "app"
    ) {
        return Err("unknown mode".into());
    }
    if args.is_empty() {
        return Ok((mode.into(), String::new()));
    }
    let Some(encoded) = args.strip_prefix("q=") else {
        return Err("expected q".into());
    };
    if encoded.contains('&')
        || encoded.match_indices('%').any(|(i, _)| {
            !encoded
                .as_bytes()
                .get(i + 1..i + 3)
                .is_some_and(|b| b.iter().all(u8::is_ascii_hexdigit))
        })
    {
        return Err("invalid query".into());
    }
    let (_, query) = url::form_urlencoded::parse(args.as_bytes())
        .next()
        .ok_or("missing query")?;
    if query.len() > 1024 || query.contains('�') || query.chars().any(char::is_control) {
        return Err("invalid query".into());
    }
    Ok((mode.into(), query.into_owned()))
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
