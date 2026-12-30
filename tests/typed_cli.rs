//! Read-only control contracts with a fresh profile per test.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("silex-typed-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn run(&self, ctl: bool, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_silex"));
        for key in [
            "SILEX_HOME",
            "SWITCHBLADE_HOME",
            "HOME",
            "USERPROFILE",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "XDG_CONFIG_HOME",
        ] {
            cmd.env(key, &self.0);
        }
        if ctl {
            cmd.arg("ctl");
        }
        cmd.current_dir(&self.0)
            .env_remove("SWITCHBLADE_CONTROL_SOCK")
            .env_remove("SILEX_CONTROL_SOCK")
            .args(args)
            .output()
            .unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ai_model_cli_rejects_invalid_requests_before_profile_access() {
    let home = Home::new();
    for ctl in [false, true] {
        for flag in ["help", "-h", "--help"] {
            let output = home.run(ctl, &["ai-model", flag]);
            assert!(output.status.success());
            assert!(output.stdout.starts_with(b"usage: silex [ctl] ai-model "));
            assert!(output.stderr.is_empty());
        }
        for args in [
            &["ai-model", "get", "--json"][..],
            &["ai-model", "reset", "extra"],
            &["ai-model", "set"],
            &["ai-model", "set", "provider/model", "--json"],
        ] {
            let output = home.run(ctl, args);
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert!(
                output
                    .stderr
                    .starts_with(b"usage: switchblade [ctl] ai-model ")
            );
        }
        for bad in ["", "invalid", "provider/model#bad/variant"] {
            let output = home.run(ctl, &["ai-model", "set", bad]);
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert_eq!(
                String::from_utf8(output.stderr).unwrap().trim(),
                "Enter provider/model or provider/model#variant without spaces (up to 200 bytes)."
            );
        }
    }
    assert!(!home.0.join("config").exists());
}

#[test]
fn extension_aliases_expose_the_same_help_and_catalog() {
    let home = Home::new();
    let text = include_str!("../src/extensions/icons.txt");
    let names: Vec<_> = text.lines().collect();
    assert_eq!(names.len(), 230);
    let expected = serde_json::json!({"ok": true, "data": {"count": 230, "icons": names}});
    for ctl in [true, false] {
        for command in ["ext", "extensions"] {
            let output = home.run(ctl, &[command, "icons", "--json"]);
            assert!(output.status.success());
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout).unwrap(),
                expected
            );
            let output = home.run(ctl, &[command, "icons"]);
            assert!(output.status.success());
            assert_eq!(output.stdout, text.as_bytes());
            for flag in ["help", "-h", "--help"] {
                let output = home.run(ctl, &[command, flag]);
                assert!(output.status.success() && output.stderr.is_empty());
                assert!(output.stdout.starts_with(b"usage: silex ext "));
            }
        }
    }
    assert!(!home.0.join("config").exists());
}

#[test]
fn read_only_control_aliases_preserve_json_output_and_order() {
    let home = Home::new();
    for (short, long) in [
        (&["state", "--json"][..], &["status"][..]),
        (&["state", "help"], &["status"]),
        (&["status", "--help"], &["status"]),
        (&["commands", "-h"], &["commands"]),
        (&["status"], &["status"]),
        (&["commands", "--json"], &["commands"]),
        (&["search", "weather"], &["search", "weather"]),
        (&["quicklinks"], &["quicklinks", "list"]),
        (&["quicklinks", "list", "--json"], &["quicklinks", "list"]),
        (&["snippets"], &["snippets", "list"]),
        (&["snippets", "list", "--json"], &["snippets", "list"]),
    ] {
        let expected = home.run(true, long);
        assert!(expected.status.success());
        for ctl in [false, true] {
            let actual = home.run(ctl, short);
            assert!(actual.status.success(), "{short:?}");
            assert_eq!(actual.stdout, expected.stdout, "{short:?}");
        }
    }
}

#[test]
fn endpoint_aliases_share_validation_and_never_echo_rejected_values() {
    let home = Home::new();
    let endpoint = "https://example.invalid/service";
    let marker = format!("fixture-{}", getrandom::u64().unwrap());
    for ctl in [false, true] {
        let saved = home.run(ctl, &["opencode-url", "set", endpoint]);
        assert!(saved.status.success());
        assert_eq!(
            saved.stdout,
            home.run(!ctl, &["opencode-url", "get"]).stdout
        );
        for raw in [
            format!("https://sample:{marker}@example.invalid"),
            format!("https://example.invalid/?q={marker}"),
            format!("https://example.invalid/#{marker}"),
        ] {
            let out = home.run(ctl, &["opencode-url", &raw]);
            assert!(!out.status.success());
            assert!(!String::from_utf8_lossy(&out.stdout).contains(&marker));
            assert!(!String::from_utf8_lossy(&out.stderr).contains(&marker));
        }
        for tail in [
            &["set"][..],
            &["get", "extra"],
            &["--invalid"],
            &["reset", &marker],
        ] {
            let mut args = vec!["opencode-url"];
            args.extend_from_slice(tail);
            let out = home.run(ctl, &args);
            assert_eq!(out.status.code(), Some(2));
            assert!(out.stdout.is_empty());
            assert!(out.stderr.starts_with(b"usage: silex ctl opencode-url "));
            assert!(!String::from_utf8_lossy(&out.stderr).contains(&marker));
        }
        assert_eq!(saved.stdout, home.run(ctl, &["opencode-url"]).stdout);
        for file in fs::read_dir(home.0.join("config")).unwrap().flatten() {
            if file.file_type().unwrap().is_file() {
                assert!(
                    !String::from_utf8_lossy(&fs::read(file.path()).unwrap()).contains(&marker)
                );
            }
        }
        assert!(home.run(ctl, &["opencode-url", "reset"]).status.success());
    }
}
