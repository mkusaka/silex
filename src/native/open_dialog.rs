//! A read-only Open-panel probe. No text fields, names, selections,
//! keyboard events or clipboard operations cross the native boundary.
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub generation: u64,
    pub pid: u32,
    pub bundle: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    origin: Origin,
    window: u32,
    attached: bool,
    frame: [i64; 4],
    identifier: String,
}

impl Panel {
    /// Consume a single explicit choice. A different summon, origin, sheet
    /// or geometry cannot inherit a pending clipboard request.
    pub fn copy_if_unchanged(
        self,
        current: Option<&Self>,
        path: &str,
        copy: impl FnOnce(&str),
    ) -> bool {
        if current != Some(&self) || !valid_path(path) {
            return false;
        }
        copy(path);
        true
    }
}

fn permitted(origin: &Origin) -> bool {
    let bundle = origin.bundle.to_ascii_lowercase();
    origin.pid != 0
        && origin.pid != std::process::id()
        && !bundle.is_empty()
        && ![
            "com.1password",
            "com.agilebits",
            "com.bitwarden",
            "com.apple.passwords",
            "com.apple.keychainaccess",
            "org.keepassxc",
            "com.anomaly.deadbolt",
            "com.kitlangton.deadbolt",
            "me.proton.pass",
            "in.sinew.enpass",
            "com.dashlane",
            "com.lastpass",
            "com.keepersecurity",
            "com.nordpass",
        ]
        .iter()
        .any(|prefix| bundle.starts_with(prefix))
}

pub fn valid_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 4096
        && !path.bytes().any(|b| b.is_ascii_control())
        && !path.split('/').any(|part| part == "..")
}

fn parse(origin: &Origin, raw: &str) -> Option<Panel> {
    if !permitted(origin) {
        return None;
    }
    let object: Value = serde_json::from_str(raw).ok()?;
    let window = u32::try_from(object["window"].as_u64()?).ok()?;
    let frame: [i64; 4] = serde_json::from_value(object["frame"].clone()).ok()?;
    let identifier = object["identifier"].as_str()?.to_ascii_lowercase();
    let attached = object["attached"].as_bool()?;
    if window == 0
        || frame[2] <= 0
        || frame[3] <= 0
        || !matches!(identifier.as_str(), "open-panel" | "nsopenpanel")
    {
        return None;
    }
    Some(Panel {
        origin: origin.clone(),
        window,
        attached,
        frame,
        identifier,
    })
}

#[cfg(target_os = "macos")]
pub fn probe(origin: &Origin) -> Option<Panel> {
    if !permitted(origin) {
        return None;
    }
    let input =
        serde_json::json!({"pid":origin.pid,"bundle":origin.bundle,"launcher":std::process::id()});
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args([
        "-l",
        "JavaScript",
        "-e",
        include_str!("open_dialog/probe.js"),
    ]);
    let raw = super::execute_bounded::<1024>(command, Some(input.to_string().as_bytes()), true, 2)
        .ok()?;
    parse(origin, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn origin() -> Origin {
        Origin {
            generation: 2,
            pid: std::process::id() + 1,
            bundle: "example.editor".into(),
        }
    }
    #[test]
    fn only_an_unchanged_panel_in_the_same_summon_matches() {
        let mut raw = serde_json::json!({"window":41,"frame":[0,20,1000,700],"identifier":"open-panel","attached":true});
        let parse_row = |origin: &Origin, row: &Value| parse(origin, &row.to_string());
        let panel = parse_row(&origin(), &raw).unwrap();
        let mut written = Vec::new();
        let mut clipboard = |path: &str| written.push(path.to_owned());
        assert!(
            !panel
                .clone()
                .copy_if_unchanged(None, "/fixture/file", &mut clipboard)
        );
        assert!(
            !panel
                .clone()
                .copy_if_unchanged(Some(&panel), "../file", &mut clipboard)
        );
        assert!(
            panel
                .clone()
                .copy_if_unchanged(Some(&panel), "/fixture/file", &mut clipboard)
        );
        assert_eq!(written, ["/fixture/file"]);
        for different in [
            Origin {
                generation: 3,
                ..origin()
            },
            Origin {
                pid: origin().pid + 1,
                ..origin()
            },
            Origin {
                bundle: "example.other".into(),
                ..origin()
            },
        ] {
            assert_ne!(parse_row(&different, &raw).as_ref(), Some(&panel));
        }
        for key in ["window", "attached", "frame"] {
            let mut changed = raw.clone();
            changed[key] = match key {
                "window" => 42.into(),
                "attached" => false.into(),
                _ => serde_json::json!([1, 20, 1000, 700]),
            };
            assert_ne!(parse_row(&origin(), &changed).as_ref(), Some(&panel));
        }
        assert!(
            parse_row(
                &Origin {
                    bundle: "com.1password.example".into(),
                    ..origin()
                },
                &raw
            )
            .is_none()
        );
        raw["identifier"] = "save-panel".into();
        assert!(parse_row(&origin(), &raw).is_none());
    }
    #[test]
    fn only_absolute_control_free_paths_under_the_limit() {
        for bad in [
            "",
            "./note",
            "/tmp/..",
            "/tmp/../note",
            "/example\nname",
            "/x\u{7f}",
        ] {
            assert!(!valid_path(bad))
        }
        assert!(valid_path("/fixtures/資料.txt"));
        assert!(!valid_path(&format!("/{}", "x".repeat(4096))));
    }
}
