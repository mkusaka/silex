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
fn named_search_only_consumes_a_numeric_trailing_limit() {
    let home = Home::new();
    for words in [
        &["weather", "--limit", "other"][..],
        &["--limit", "-1"],
        &["--limit", "--socket"],
        &["--limit", "18446744073709551616"],
        &["needle", "--limit"],
        &["--limit", "2", "words"],
        &["--socket", "literal"],
    ] {
        let text = words.join(" ");
        let expected = home.run(true, &["search", &text]);
        assert!(expected.status.success());
        let mut args = vec!["search"];
        args.extend_from_slice(words);
        for ctl in [false, true] {
            let out = home.run(ctl, &args);
            assert!(out.status.success() && out.stderr.is_empty());
            assert_eq!(out.stdout, expected.stdout);
        }
    }
    for ctl in [false, true] {
        let out = home.run(ctl, &["search", "window", "--limit", "2"]);
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["data"].as_array().unwrap().len(), 2);
    }
    assert!(!home.0.join("config").exists());
}

#[test]
fn malformed_config_options_fail_before_socket_dispatch() {
    let home = Home::new();
    for args in [
        &["--socket", "absent", "config", "get", "--json"][..],
        &["--socket", "absent", "config", "list", "--json", "--json"],
        &["--socket", "absent", "config", "set", "accent"],
        &["--socket", "absent", "config", "reset"],
    ] {
        let output = home.run(true, args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(
            output
                .stderr
                .starts_with(b"usage: switchblade [ctl] config ")
        );
    }
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}

#[test]
fn missing_socket_screenshot_and_inspect_values_stop_before_dispatch() {
    let home = Home::new();
    for args in [
        &["--socket"][..],
        &["mcp", "--socket"],
        &["screenshot"],
        &["inspect", "ignored", "--mode"],
        &["inspect", "ignored", "--mode", " "],
    ] {
        let out = home.run(true, args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    }
    assert_eq!(home.run(false, &["mcp", "--socket"]).status.code(), Some(2));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}

#[test]
fn trailing_list_arguments_do_not_become_operations() {
    let home = Home::new();
    for collection in ["quicklinks", "snippets"] {
        let expected = home.run(true, &[collection, "list"]);
        let out = home.run(true, &[collection, "list", "remove", "ignored"]);
        assert!(expected.status.success() && out.status.success());
        assert_eq!(out.stdout, expected.stdout);
    }
    for verb in ["icons", "list"] {
        let expected = home.run(false, &["ext", verb, "--demo", "--json"]);
        let out = home.run(
            true,
            &["extensions", verb, "other", "--json", "--demo", "--json"],
        );
        assert!(expected.status.success() && out.status.success());
        assert_eq!(out.stdout, expected.stdout);
    }
    assert!(!home.0.join("config").exists());
}

#[test]
#[cfg(any(unix, windows))]
fn offline_object_reads_match_named_commands_and_never_launch_actions() {
    let home = Home::new();
    for (request, args) in [
        (r#"{"op":"state"}"#, &["status"][..]),
        (r#"{"op":"commands"}"#, &["commands"]),
        (
            r#"{"op":"search","query":"weather","limit":1}"#,
            &["search", "weather", "--limit", "1"],
        ),
        (
            r#"{"op":"config.get","key":"accent"}"#,
            &["config", "get", "accent"],
        ),
        (r#"{"op":"config.list"}"#, &["config", "list", "--json"]),
        (r#"{"op":"snippets.list"}"#, &["snippets", "list"]),
        (r#"{"op":"quicklinks.list"}"#, &["quicklinks", "list"]),
    ] {
        let expected = home.run(true, args);
        let out = home.run(true, &[request]);
        assert!(
            expected.status.success() && out.status.success(),
            "{request}"
        );
        assert_eq!(out.stdout, expected.stdout);
    }
    for request in [r#"{"op":"#, r#"{"op":"show"}"#, r#"{"op":"dev.set"}"#] {
        let out = home.run(true, &[request]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["ok"], false);
        if request.ends_with(':') {
            assert_eq!(reply["error"], "invalid json request");
        }
    }
    assert!(!home.0.join("config").exists());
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

#[test]
#[cfg(any(unix, windows))]
fn offline_json_mutations_are_typed_and_share_the_named_stores() {
    use serde_json::json;
    let home = Home::new();
    let request = |payload: Value| {
        let out = home.run(true, &[&payload.to_string()]);
        assert!(out.status.success() && out.stderr.is_empty());
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["ok"], true);
        reply["data"].clone()
    };
    let read = |args: &[&str]| {
        let out = home.run(true, args);
        assert!(out.status.success());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["data"].clone()
    };
    let initial = read(&["config", "get", "window_gaps"]);
    request(json!({"op":"config.set","key":"window_gaps","value":9}));
    assert_eq!(read(&["config", "get", "window_gaps"])["value"], 9);
    request(json!({"op":"config.reset","key":"window_gaps"}));
    assert_eq!(read(&["config", "get", "window_gaps"]), initial);

    let snippets = read(&["snippets", "list"]);
    let item = request(
        json!({"op":"snippets.add","name":"Sample","keyword":";sample","content":"two\nlines"}),
    );
    assert_eq!(item["content"], "two\nlines");
    assert!(
        read(&["snippets", "list"])
            .as_array()
            .unwrap()
            .contains(&item)
    );
    request(json!({"op":"snippets.remove","keyword":";sample"}));
    assert_eq!(read(&["snippets", "list"]), snippets);

    let links = read(&["quicklinks", "list"]);
    request(
        json!({"op":"quicklinks.add","keyword":"sample","name":"Example","url":"https://example.invalid/"}),
    );
    let renamed = request(
        json!({"op":"quicklinks.add","orig_keyword":"sample","keyword":"sample2","url":"https://example.invalid/new"}),
    );
    assert_eq!(renamed["name"], "Example");
    assert!(
        read(&["quicklinks", "list"])
            .as_array()
            .unwrap()
            .contains(&renamed)
    );
    request(json!({"op":"quicklinks.remove","keyword":"sample2"}));
    assert_eq!(read(&["quicklinks", "list"]), links);
}

#[test]
#[cfg(any(unix, windows))]
fn invalid_or_demo_json_does_not_write_a_profile() {
    let home = Home::new();
    let change = r#"{"op":"config.set","key":"window_gaps","value":10}"#;
    for args in [
        &[change, "--dry-run"][..],
        &[r#"{"op":"config.set","key":"window_gaps","value":{}}"#],
        &[r#"{"op":"config.reset","key":"accent","all":true}"#],
        &[r#"{"op":"snippets.add","name":"Sample","content":false}"#],
        &[r#"{"op":"quicklinks.remove","keyword":"sample","extra":1}"#],
        &[r#"{"op":"import","path":"invalid"}"#],
        &[r#"{"op":"active_tab"}"#],
        &[r#"{"op":"quicklinks.save_tab"}"#],
    ] {
        let out = home.run(true, args);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["ok"],
            false
        );
    }
    for request in [
        change,
        r#"{"op":"snippets.add","name":"Sample","content":"sample"}"#,
        r#"{"op":"quicklinks.add","keyword":"sample","url":"https://example.invalid/"}"#,
    ] {
        let out = home.run(false, &["--demo", "ctl", request]);
        assert!(!out.status.success());
    }
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}
