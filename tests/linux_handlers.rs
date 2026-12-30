//! Linux desktop entry contract, checked without a desktop, installed
//! handlers, package database, or subprocess. Use the actual packaging inputs.
use silex::links;

const PACKAGER: &str = include_str!("../tools/package.py");
const FORMATS: &str = include_str!("../tools/linux_formats.py");
const RPM: &str = include_str!("../packaging/linux/silex.spec");

fn desktop() -> &'static str {
    PACKAGER
        .split_once("DESKTOP = \"\"\"")
        .unwrap()
        .1
        .split_once("\"\"\"")
        .unwrap()
        .0
}

fn field<'a>(entry: &'a str, name: &str) -> Option<&'a str> {
    let mut matches = entry
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, value)| (key == name).then_some(value));
    let first = matches.next();
    assert!(matches.next().is_none(), "duplicate desktop field {name}");
    first
}

fn appimage() -> String {
    // AppDir relocates the executable and removes its host-only probe.
    // Keep this transformation in sync with the AppImage builder.
    assert!(FORMATS.contains(r#"DESKTOP.replace("TryExec=/usr/bin/silex\n", "").replace("#));
    assert!(FORMATS.contains(r#""Exec=/usr/bin/silex", "Exec=silex")"#));
    desktop()
        .lines()
        .filter(|line| *line != "TryExec=/usr/bin/silex")
        .map(|line| line.replace("Exec=/usr/bin/silex", "Exec=silex"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn distributions_share_one_single_uri_entry_and_only_the_appimage_relocates() {
    assert!(PACKAGER.contains("usr/share/applications/io.github.mkusaka.silex.desktop"));
    assert!(RPM.contains("%attr(0755,root,root) /usr/bin/silex"));
    assert!(
        RPM.contains(
            "%attr(0644,root,root) /usr/share/applications/io.github.mkusaka.silex.desktop"
        )
    );
    assert!(FORMATS.contains("linux_payload(source, binary)"));
    assert!(FORMATS.contains(r#""AppRun": EXE, "silex.desktop": DESKTOP_FILE"#));
    let image = appimage();
    assert_eq!(field(desktop(), "TryExec"), Some("/usr/bin/silex"));
    assert_eq!(field(&image, "TryExec"), None);
    for (entry, exec) in [
        (desktop(), "/usr/bin/silex %u"),
        (image.as_str(), "silex %u"),
    ] {
        assert_eq!(entry.lines().next(), Some("[Desktop Entry]"));
        assert_eq!(
            entry.lines().filter(|line| line.starts_with('[')).count(),
            1
        );
        assert_eq!(field(entry, "Type"), Some("Application"));
        assert_eq!(field(entry, "Terminal"), Some("false"));
        assert_eq!(field(entry, "DBusActivatable"), None);
        assert_eq!(field(entry, "MimeType"), Some("x-scheme-handler/silex;"));
        assert_eq!(field(entry, "Exec"), Some(exec));
    }
}

#[test]
fn single_uri_expansion_preserves_encoded_query_boundaries_in_both_layouts() {
    let image = appimage();
    for entry in [desktop(), image.as_str()] {
        let (_, argument) = field(entry, "Exec").unwrap().split_once(' ').unwrap();
        assert_eq!(argument, "%u");
        // Expand a complete field once. Do not split, decode or shell-evaluate
        // the substituted URL before passing it to the production parser.
        let expand = |url: &str| argument.replacen("%u", url, 1);
        let url = expand("silex://mode/emoji?q=%25u%20%26%20%24HOME%20%F0%9F%98%80");
        let target = links::navigation(&url).unwrap();
        assert_eq!(target.mode, "emoji");
        assert_eq!(target.query, "%u & $HOME 😀");
        let target = links::navigation(&expand("silex://mode/bt?q=--background")).unwrap();
        assert_eq!(target.mode, "bluetooth");
        assert_eq!(target.query, "--background");
        assert!(target.opens_overlay());
        for input in [
            "silex://mode/cam?q=preview",
            "silex://mode/plugin",
            "silex://command/audio_mute",
            "silex://search?q=a&q=b",
            "silex://search?q=%0A",
        ] {
            let url = expand(input);
            assert!(links::navigation(&url).is_err());
            assert!(links::desktop_stage(&url).is_none());
        }
    }
}
