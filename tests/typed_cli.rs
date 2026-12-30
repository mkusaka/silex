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
fn control_icon_list_wraps_the_existing_packaging_catalog() {
    let home = Home::new();
    let output = home.run(false, &["ext", "icons", "--json"]);
    assert!(output.status.success());
    let names: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(names.len(), 230);
    for command in ["ext", "extensions"] {
        let output = home.run(true, &[command, "icons", "--json"]);
        assert!(output.status.success());
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            response,
            serde_json::json!({
                "ok": true, "data": {"count": names.len(), "icons": names}
            })
        );
    }
    assert!(!home.0.join("config").exists());
}

#[test]
fn read_only_control_aliases_preserve_json_output_and_order() {
    let home = Home::new();
    for (short, long) in [
        (&["state", "--json"][..], &["status"][..]),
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
