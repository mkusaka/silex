//! Contract between the optional Inno Setup task and the desktop link parser.
//! The synthetic command consists of two quoted fields. This does not simulate
//! ShellExecute, launch another process, or read or write the Windows registry.
use silex::{Launcher, control::enter_navigation, links};

const SETUP: &str = include_str!("../packaging/windows/silex.iss");
const EXE: &str = r"C:\Fixture Space\Silex アプリ\silex.exe";

fn between(start: &str, end: &str) -> &'static str {
    SETUP
        .split_once(start)
        .unwrap()
        .1
        .split_once(end)
        .unwrap()
        .0
}

fn ordered(mut source: &str, required: &[&str]) {
    for &item in required {
        source = source
            .split_once(item)
            .unwrap_or_else(|| panic!("missing or out of order: {item}"))
            .1;
    }
}

// Read the installed expression itself. Accept only a literal before and
// after the executable. A launch verb, additional argument or missing quotes
// would change the contract even if the URL parser remained unchanged.
fn registered_payload(link: &str) -> String {
    let assignment = between("procedure ConfigureScheme(", "if Enable then")
        .split_once("Command := ")
        .unwrap()
        .1
        .trim()
        .strip_suffix(';')
        .unwrap();
    let (before, after) = assignment.split_once(" + Exe + ").unwrap();
    let literal = |text: &str| {
        text.strip_prefix('\'')
            .unwrap()
            .strip_suffix('\'')
            .unwrap()
            .to_owned()
    };
    let template = format!("{}{}{}", literal(before), EXE, literal(after));
    assert_eq!(template, format!(r#""{EXE}" "%1""#));
    let expanded = template.replacen("%1", link, 1);
    let (exe, payload) = expanded
        .strip_prefix('"')
        .unwrap()
        .strip_suffix('"')
        .unwrap()
        .split_once("\" \"")
        .unwrap();
    assert_eq!(exe, EXE);
    assert_eq!(payload, link);
    payload.to_owned()
}

#[test]
fn registration_carries_one_encoded_link_without_converting_it_to_a_cli_action() {
    for (link, query) in [
        ("silex://search?q=c++", "c++"),
        (
            "silex://search?q=%E7%8C%AB%20%26%20%22dog%22",
            "猫 & \"dog\"",
        ),
        (
            "silex://search?q=--background%20--demo",
            "--background --demo",
        ),
        ("silex://search?q=%251%2520", "%1%20"),
    ] {
        let arg = registered_payload(link);
        let target = links::navigation(&arg).unwrap();
        assert_eq!(target.mode, "root");
        assert_eq!(target.query, query);
        assert!(links::desktop_stage(&arg).is_none());
    }
    for link in [
        "silex://mode/camera?q=start",
        "silex://search?q=%00",
        "silex://mode/emoji?q=a&q=b",
        "silex://search?q=%ff",
        "silex://mode/plugin",
        "silex://command/emoji?run=1",
        "silex://command/audio_mute",
        "silex://mode/emoji/extra",
    ] {
        let arg = registered_payload(link);
        assert!(links::navigation(&arg).is_err(), "{link}");
        assert!(links::desktop_stage(&arg).is_none(), "{link}");
    }
    let review = registered_payload("silex://command/copy_latest_download");
    assert_eq!(
        links::desktop_stage(&review),
        Some("cmd:copy_latest_download")
    );
    assert!(links::navigation(&review).is_err());
}

#[test]
fn fresh_launchers_keep_overlay_requests_local() {
    let mut first = Launcher::new(Default::default(), true);
    let mut second = Launcher::new(Default::default(), true);
    let select = |app: &mut Launcher, url: &str| {
        let target = links::navigation(&registered_payload(url)).unwrap();
        enter_navigation(app, &target).unwrap();
    };
    select(&mut first, "silex://mode/mirror");
    select(&mut second, "silex://command/emoji");
    assert_eq!(first.options["_device_navigation"], "camera");
    assert_eq!(second.mode, "emoji");
    assert!(!second.options.contains_key("_device_navigation"));
    select(&mut second, "silex://mode/speedtest");
    select(&mut first, "silex://mode/emoji");
    assert!(!first.options.contains_key("_device_navigation"));
    assert_eq!(second.options["_device_navigation"], "speedtest");
    for app in [first, second] {
        assert!(!app.options.contains_key("_overlay"));
        assert!(!app.options.contains_key("_speed_demo"));
    }
}

#[test]
fn setup_protocol_is_opt_in_and_only_removes_unchanged_owned_values() {
    let task = between("[Tasks]", "[Files]")
        .lines()
        .find(|line| line.starts_with("Name: \"protocol\""))
        .unwrap();
    assert!(task.ends_with("Flags: unchecked"));
    assert!(SETUP.contains(r"SchemeKey = 'Software\Classes\silex';"));
    assert!(SETUP.contains(r"CommandKey = 'Software\Classes\silex\shell\open\command';"));
    let scheme = between("procedure ConfigureScheme(", "function PrepareToInstall(");
    assert!(!scheme.contains("HKLM"));
    assert!(!scheme.contains("RegDeleteKeyIncludingSubkeys"));
    ordered(
        scheme,
        &[
            "if RegKeyExists(HKCU, SchemeKey) then exit;",
            "if not RegWriteStringValue(HKCU, OwnerKey, 'Scheme', Exe) then exit;",
            "RegWriteStringValue(HKCU, SchemeKey, 'URL Protocol', '');",
            "RegWriteStringValue(HKCU, CommandKey, '', Command);",
            "else if Owned('Scheme', Exe) then begin",
            "RegQueryStringValue(HKCU, CommandKey, '', Current) and (Current = Command)",
            "ClearValue(CommandKey, '', Command);",
            "ClearValue(SchemeKey, 'URL Protocol', '');",
            "RegDeleteKeyIfEmpty(HKCU, CommandKey);",
            "RegDeleteKeyIfEmpty(HKCU, SchemeKey);",
            "RegDeleteValue(HKCU, OwnerKey, 'Scheme');",
        ],
    );
    assert!(
        between("function Owned(", "procedure ForgetPath(").contains(
            "RegQueryStringValue(HKCU, OwnerKey, Name, Previous) and (Previous = Expected)"
        )
    );
    ordered(
        between("procedure ClearValue(", "procedure ConfigureStartup("),
        &[
            "RegQueryStringValue(HKCU, Subkey, Name, Value) and (Value = Expected)",
            "RegDeleteValue(HKCU, Subkey, Name);",
        ],
    );
    ordered(
        SETUP,
        &[
            "if CurStep <> ssPostInstall then exit;",
            "ConfigureScheme(Exe, WizardIsTaskSelected('protocol'));",
            "if CurUninstallStep <> usUninstall then exit;",
            "ConfigureScheme(Exe, False);",
        ],
    );
}
