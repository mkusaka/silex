//! Real control calls against private, generated profiles only.
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("silex-control-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn output(&self, args: &[&str]) -> std::process::Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_silex"));
        for var in [
            "SILEX_HOME",
            "HOME",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "XDG_CONFIG_HOME",
        ] {
            cmd.env(var, &self.0);
        }
        cmd.current_dir(&self.0)
            .arg("ctl")
            .args(args)
            .output()
            .unwrap()
    }
    fn call(&self, args: &[&str]) -> Value {
        let out = self.output(args);
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["ok"], out.status.success());
        reply
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn offline_counts_and_unexpanded_templates_survive_restarts() {
    let h = Home::new();
    let state = &h.call(&["status"])["data"];
    assert_eq!(state["running"], false);
    assert_eq!(state["quicklinks"], 10);
    assert_eq!(state["snippets"], 6);
    assert_eq!(
        h.call(&["snippets", "list"])["data"][0]["content"],
        "{date}"
    );
    assert!(!h.0.join("config").exists());
    let item = h.call(&["snippets", "add", ";synthetic", "Sample", "Hello", "{date}"]);
    assert_eq!(
        item["data"],
        json!({"keyword":";synthetic","name":"Sample","content":"Hello {date}","symbol":"text.quote"})
    );
    assert_eq!(
        h.call(&["snippets", "add", ";Synthetic", "Other", "Rejected"])["ok"],
        false
    );
    assert_eq!(h.call(&["status"])["data"]["snippets"], 7);
    assert_eq!(
        h.call(&["snippets", "remove", ";synthetic"])["data"]["removed"],
        ";synthetic"
    );
    let link = h.call(&[
        "quicklinks",
        "add",
        "docs2",
        "https://example.invalid/?q={query}",
        "--name",
        "Example",
        "--symbol",
        "book",
        "--app",
        "Browser",
    ]);
    assert_eq!(link["data"]["takes_query"], true);
    assert_eq!(link["data"]["builtin"], false);
    assert_eq!(h.call(&["quicklinks", "list"])["data"][10], link["data"]);
    let missing = h.output(&[
        "quicklinks",
        "add",
        "bad",
        "https://example.invalid",
        "--app",
    ]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&missing.stderr).trim(),
        "silex: --app needs a value"
    );
    assert_eq!(
        h.call(&["quicklinks", "remove", "gh"])["data"]["removed"],
        "gh"
    );
    assert_eq!(h.call(&["status"])["data"]["quicklinks"], 10);
    fs::remove_file(h.0.join("config/snippets.tsv")).unwrap();
    fs::create_dir(h.0.join("config/snippets.tsv")).unwrap();
    assert!(h.call(&["status"])["data"]["snippets"].is_null());
    assert_eq!(h.call(&["snippets", "list"])["ok"], false);
}

#[test]
fn normalized_control_edits_reject_invalid_values_without_changing_saved_settings() {
    let h = Home::new();
    let set = |key: &str, value: &str| h.call(&["config", "set", key, value]);
    assert_eq!(
        set("search.fallbacks", "g,ai,ask,gh")["data"]["value"],
        json!(["ql:g", "cmd:chat", "ql:gh"])
    );
    assert_eq!(
        set("clipboard.ignored_apps", r#"["Editor","editor","Writer"]"#)["data"]["value"],
        json!(["editor", "writer"])
    );
    assert_eq!(set("glass.preset", " MIST ")["data"]["value"], "mist");
    assert_eq!(
        set("summon_hotkey", "Shift+Ctrl+K")["data"]["value"],
        if cfg!(windows) {
            "cmd+shift+k"
        } else {
            "ctrl+shift+k"
        }
    );
    assert_eq!(
        h.call(&["config.set-json", "clipboard.max_items", "500"])["data"]["value"],
        "500"
    );
    let path = h.0.join("config/control-settings.json");
    let before = fs::read(&path).unwrap();
    for (key, value) in [
        ("search.fallbacks", "bad key"),
        ("window_gaps", "65"),
        ("summon_hotkey", "ctrl+tab"),
        ("summon_hotkey", "ctrl+escape"),
        ("summon_hotkey", "alt+f21"),
        ("summon_hotkey", "cmd+,"),
        ("summon_hotkey", "shift+left"),
        ("search.files", "on"),
        ("opencode.ai_model", "bad"),
        ("clipboard.ignored_patterns", "(?i)^$"),
        ("extensions.disabled", "missing-prefix"),
    ] {
        assert_eq!(set(key, value)["ok"], false);
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    assert_eq!(
        h.call(&["config", "reset", "--all"])["data"]["changed_keys"],
        json!([
            "search.fallbacks",
            "summon_hotkey",
            "clipboard.max_items",
            "clipboard.ignored_apps",
            "glass.preset"
        ])
    );
}

#[test]
fn exact_keywords_preserve_templates_and_do_not_repeat_selected_fallbacks() {
    let h = Home::new();
    let snippets = h.call(&["search", ";DaTe"]);
    assert_eq!(snippets["data"][0]["key"], "snip:;date");
    assert_eq!(snippets["data"][0]["copy_text"], "{date}");
    let search = h.call(&["search", "gh   a+b世界"]);
    let hits = search["data"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["key"], "ql:gh");
    assert_eq!(
        hits[0]["url"],
        "https://github.com/search?q=a%2Bb%E4%B8%96%E7%95%8C"
    );
    assert_eq!(hits[1]["key"], "ql:g");
    assert_eq!(
        h.call(&["config", "set", "search.fallbacks", "none"])["ok"],
        true
    );
    assert_eq!(
        h.call(&["search", ";sig"])["data"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let bare = h.call(&["search", "wiki", "--limit", "1"]);
    assert_eq!(bare["data"][0]["subtitle"], "en.wikipedia.org");
    assert_eq!(
        bare["data"][0]["copy_text"],
        "https://en.wikipedia.org/w/index.php?search={query}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn offline_catalog_uses_reference_order_and_excludes_installed_apps() {
    let h = Home::new();
    let apps = h.0.join("applications");
    fs::create_dir(&apps).unwrap();
    fs::write(
        apps.join("fixture.desktop"),
        "[Desktop Entry]\nType=Application\nName=ZanzibarQuartz\nExec=true\nIcon=fixture\n",
    )
    .unwrap();
    let keys = |q| {
        h.call(&["search", q])["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["key"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        keys("ZanzibarQuartz"),
        ["dict:zanzibarquartz", "ql:g", "ql:gh"]
    );
    assert_eq!(
        keys("clip"),
        [
            "cmd:clipboard",
            "setting:clipboard_history",
            "setting:clip_in_search",
            "dict:clip",
            "ql:g",
            "ql:gh"
        ]
    );
    assert_eq!(keys("clipbord")[0], "cmd:clipboard");
    assert_eq!(keys("gh"), ["ql:gh", "cmd:window_right_half", "ql:g"]);
    for empty in [":smile:", ":80", "port 80", "PORT 443"] {
        assert!(keys(empty).is_empty());
    }
    assert_eq!(keys("window").len(), 12);
    assert_eq!(
        h.call(&["search", "window", "--limit", "2"])["data"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        h.call(&["config", "set", "labs.gif_mode", "true"])["ok"],
        true
    );
    assert_eq!(keys("gif"), ["dict:gif", "ql:g", "ql:gh"]);
}

#[test]
fn generated_answers_are_shaped_correctly_and_not_saved() {
    let h = Home::new();
    for trigger in ["pw", "PASSWORD", "genpass", "uuid", "UUID4", "guid"] {
        let response = h.call(&["search", trigger]);
        let answer = &response["data"][0];
        let text = answer["title"].as_str().unwrap();
        // These comparisons must never print the generated values, even on failure.
        assert!(answer["kind"] == "convert" && answer["copy_text"] == text);
        if matches!(trigger, "pw" | "PASSWORD" | "genpass") {
            assert!(text.len() == 20 && text.bytes().all(|b| b.is_ascii_graphic()));
        } else {
            assert!(text.len() == 36 && text.as_bytes()[14] == b'4');
        }
    }
    assert!(!h.0.join("config").exists() && !h.0.join("share").exists());
}

#[test]
fn command_discovery_is_read_only_and_denied_targets_have_no_url() {
    let h = Home::new();
    let v = h.call(&["commands", "--json"]);
    let views = v["data"]["views"].as_array().unwrap();
    let commands = v["data"]["commands"].as_array().unwrap();
    let tabs = v["data"]["settings_tabs"].as_array().unwrap();
    assert!(
        views
            .iter()
            .any(|r| r["id"] == "settings" && r["accepts_tab"] == true)
    );
    assert!(
        views
            .iter()
            .all(|r| r["id"] != "uninstall" && r["id"] != "plugin")
    );
    assert!(commands.iter().any(|r| r["policy"] == "deny"));
    for c in commands {
        assert_eq!(c["url"] == "", c["policy"] == "deny");
        assert!(matches!(
            c["policy"].as_str(),
            Some("open" | "stage" | "run" | "deny")
        ));
    }
    if cfg!(target_os = "linux") {
        assert_eq!((views.len(), commands.len(), tabs.len()), (19, 79, 9));
    }
    assert!(!h.0.join("config").exists());
}

#[test]
fn endpoint_edits_are_local_and_rejected_values_never_enter_receipts_or_storage() {
    let h = Home::new();
    assert_eq!(h.call(&["opencode-url"])["data"]["is_default"], true);
    let endpoint = "https://example.invalid/service";
    let saved = h.call(&["opencode-url", "set", endpoint]);
    assert_eq!(saved["data"]["url"], endpoint);
    let canary = format!("marker-{}", getrandom::u64().unwrap());
    for invalid in [
        format!("https://fixture:{canary}@example.invalid"),
        format!("https://example.invalid/?q={canary}"),
        format!("https://example.invalid/#{canary}"),
    ] {
        let response = h.call(&["opencode-url", &invalid]);
        assert!(response["ok"] == false && !response.to_string().contains(&canary));
    }
    for file in fs::read_dir(h.0.join("config")).unwrap() {
        let path = file.unwrap().path();
        if path.is_file() {
            assert!(!fs::read_to_string(path).unwrap().contains(&canary));
        }
    }
    assert_eq!(h.call(&["opencode-url", "get"])["data"]["url"], endpoint);
    assert_eq!(
        h.call(&["config", "get", "opencode.url"])["data"]["value"],
        endpoint
    );
    assert_eq!(h.call(&["opencode-url", "reset"])["data"]["configured"], "");
}

#[test]
fn import_preview_is_read_only_and_plain_control_appends_both_collections() {
    let h = Home::new();
    let source = h.0.join("example export.json");
    fs::write(
        &source,
        json!([
          {"name":"Message","keyword":";custom","content":"Hello {datetime} {cursor}"},
          {"name":"Example","link":"https://example.invalid/?q={Query}","openWith":"Browser"},
          {"name":"No action","url":"file:///unsupported"}
        ])
        .to_string(),
    )
    .unwrap();
    let path = source.to_str().unwrap();
    let preview = h.call(&["import", "--dry-run", path, "--format=json"]);
    assert_eq!(preview["data"]["dry_run"], true);
    assert_eq!(preview["data"]["imported"], 2);
    assert_eq!(preview["data"]["skipped"], 1);
    assert!(!preview.to_string().contains("Hello"));
    assert!(!h.0.join("config").exists());
    let conflicting = h.output(&["import", path, "--apply", "--dry-run"]);
    assert_eq!(conflicting.status.code(), Some(2));
    assert!(conflicting.stdout.is_empty());
    assert!(!h.0.join("config").exists());
    let applied = h.call(&["import", path]);
    assert_eq!(applied["data"]["dry_run"], false);
    assert_eq!(applied["data"]["imported"], 2);
    let snippets = h.call(&["snippets", "list"]);
    assert_eq!(snippets["data"].as_array().unwrap().len(), 7);
    assert_eq!(
        snippets["data"][6]["content"],
        "Hello {date} {time} {cursor}"
    );
    let links = h.call(&["quicklinks", "list"]);
    assert_eq!(links["data"][10]["keyword"], "example");
    assert_eq!(links["data"][10]["app"], "Browser");
    assert_eq!(h.call(&["import", path])["data"]["imported"], 0);
}

#[cfg(unix)]
#[test]
fn import_rejects_links_and_keeps_existing_target_bytes() {
    use std::os::unix::fs::symlink;
    let home = Home::new();
    let source = home.0.join("fixture.csv");
    let link = home.0.join("link.csv");
    let config = home.0.join("config");
    let bytes = "keyword,text\n;hello,Welcome\n";
    fs::write(&source, bytes).unwrap();
    symlink(&source, &link).unwrap();
    assert_eq!(home.call(&["import", link.to_str().unwrap()])["ok"], false);
    assert!(!config.exists());
    fs::create_dir(&config).unwrap();
    symlink(&source, config.join("snippets.tsv")).unwrap();
    assert_eq!(
        home.call(&["import", source.to_str().unwrap()])["ok"],
        false
    );
    assert_eq!(fs::read_to_string(source).unwrap(), bytes);
}

#[test]
fn control_triggers_are_stored_independently_of_automatic_expansion() {
    let h = Home::new();
    for keyword in [
        "🙂".repeat(32),
        "-note".to_owned(),
        "a\u{a0}b".to_owned(),
        "x".repeat(129),
    ] {
        let add = h.call(&["snippets", "add", &keyword, "Example", "Hello"]);
        assert_eq!(add["data"]["keyword"], keyword);
        assert_eq!(
            h.call(&["snippets", "remove", &keyword])["data"]["removed"],
            keyword
        );
    }
    let before = fs::read(h.0.join("config/snippets.tsv")).unwrap();
    for key in ["#note", "two words", "a\tb", "a\nb"] {
        assert_eq!(
            h.call(&["snippets", "add", key, "Example", "Hello"])["ok"],
            false
        );
    }
    assert_eq!(before, fs::read(h.0.join("config/snippets.tsv")).unwrap());
}

#[test]
fn unicode_keyword_lookup_uses_the_same_key_as_add_and_remove() {
    let h = Home::new();
    let url = "https://example.invalid/?q={query}";
    assert_eq!(
        h.call(&["quicklinks", "add", "DÖcs", url, "--name", "Site"])["ok"],
        true
    );
    assert_eq!(h.call(&["quicklinks", "add", "döcs", url])["ok"], false);
    assert_eq!(
        h.call(&["search", "döcs test"])["data"][0]["url"],
        "https://example.invalid/?q=test"
    );
    assert_eq!(h.call(&["quicklinks", "remove", "döCS"])["ok"], true);
    assert_eq!(h.call(&["quicklinks", "remove", "DÖcs"])["ok"], false);

    assert_eq!(
        h.call(&["snippets", "add", ";Édition", "Greeting", "Hello"])["ok"],
        true
    );
    assert_eq!(
        h.call(&["snippets", "add", ";édition", "Duplicate", "Sample"])["ok"],
        false
    );
    assert_eq!(h.call(&["snippets", "remove", ";ÉDITION"])["ok"], true);
    assert_eq!(h.call(&["snippets", "remove", ";Édition"])["ok"], false);
}

#[test]
fn plain_options_need_values_and_last_metadata_wins() {
    let h = Home::new();
    let url = "https://example.invalid/";
    for flag in ["--app", "--symbol", "--name"] {
        for value in ["", "  "] {
            let output = h.output(&["quicklinks", "add", "guide", url, flag, value]);
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert_eq!(
                String::from_utf8(output.stderr).unwrap().trim(),
                format!("silex: {flag} needs a value")
            );
        }
    }
    assert!(!h.0.join("config/quicklinks.tsv").exists());
    let saved = h.call(&[
        "quicklinks",
        "add",
        "guide",
        url,
        "--name",
        "Prior",
        "--name",
        "Last",
        "--symbol",
        "book",
        "--symbol",
        "star",
    ]);
    assert_eq!(saved["data"]["name"], "Last");
    assert_eq!(saved["data"]["symbol"], "star");
}

#[test]
fn plain_config_rejects_bad_arity_before_mutation_and_accepts_both_json_positions() {
    let home = Home::new();
    let before = home.call(&["config", "get", "accent", "--json"]);
    assert_eq!(before, home.call(&["config", "get", "--json", "accent"]));
    for args in [
        &["get"][..],
        &["get", "--all"],
        &["get", "accent", "extra"],
        &["list", "--all"],
        &["list", "accent"],
        &["set", "accent"],
        &["set", "accent", "teal", "--json"],
        &["reset"],
        &["reset", "accent", "extra"],
    ] {
        for ctl in [true, false] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_silex"));
            if ctl {
                cmd.arg("ctl");
            }
            let out = cmd
                .env("SILEX_HOME", &home.0)
                .env("HOME", &home.0)
                .current_dir(&home.0)
                .arg("config")
                .args(args)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2), "{args:?}");
            assert!(out.stdout.is_empty());
            assert!(out.stderr.starts_with(b"usage: switchblade [ctl] config "));
        }
    }
    assert_eq!(before, home.call(&["config", "get", "accent"]));
}

#[test]
fn control_help_and_usage_are_local_even_with_a_socket() {
    let h = Home::new();
    let usage = h.output(&[]);
    assert!(usage.status.success() && usage.stderr.is_empty());
    assert!(
        usage
            .stdout
            .starts_with(b"usage: silex [ctl] [--socket PATH]")
    );
    for args in [
        &["help"][..],
        &["-h"],
        &["--help"],
        &["--socket", "absent", "help"],
    ] {
        let out = h.output(args);
        assert!(out.status.success());
        assert_eq!(out.stdout, usage.stdout);
    }
    for op in ["config", "import", "opencode-url"] {
        for flag in ["help", "-h", "--help"] {
            let out = h.output(&[op, flag]);
            assert!(out.status.success() && out.stderr.is_empty());
            assert!(out.stdout.starts_with(b"usage: silex "));
            assert!(String::from_utf8(out.stdout).unwrap().contains(op));
        }
    }
    for args in [
        &["snippets", "--help"][..],
        &["quicklinks", "help"],
        &["import"],
        &["--demo", "inspect", "--mode"],
        &["--demo", "mode", "--reveal"],
        &["--demo", "quicklinks", "save-tab", "--keyword"],
        &[
            "--demo",
            "quicklinks",
            "save-tab",
            "--name",
            "x",
            "--name",
            "y",
        ],
        &["--demo", "logs", "--limit", "-1"],
        &["--demo", "logs", "--clear", "--clear"],
        &["--demo", "active-tab", "unexpected"],
        &["--demo", "open"],
    ] {
        let out = h.output(args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(&h.0).unwrap().count(), 0);
}

#[test]
fn command_aliases_reuse_demo_and_keep_profile_read_only() {
    let h = Home::new();
    let active = h.call(&["--demo", "active-tab"]);
    assert_eq!(active["data"]["found"], true);
    assert_eq!(active["data"]["browser"], "Brave Browser");
    assert_eq!(
        h.call(&[
            "--demo",
            "quicklinks",
            "save-tab",
            "--keyword",
            "k",
            "--name",
            "Synthetic"
        ])["error"],
        "profile writes disabled in demo"
    );
    assert_eq!(
        h.call(&["--demo", "logs", "--clear", "--limit", "2"])["data"]["lines"],
        json!([])
    );
    assert_eq!(
        h.call(&["--demo", "inspect", "--mode", "emoji"])["data"]["mode"],
        "emoji"
    );
    assert_eq!(
        h.call(&["--demo", "mode", "emoji", "--reveal"])["data"]["mode"],
        "emoji"
    );
    assert_eq!(
        h.call(&["--demo", "toast", "one", "two", "--reveal"])["data"]["shown"],
        true
    );
    assert_eq!(
        h.call(&["--demo", "run", "Calculator", "--reveal"])["data"]["mode"],
        "calculator"
    );
    assert_eq!(
        h.call(&["--demo", "open", "silex://mode/emoji"])["ok"],
        true
    );
    assert_eq!(fs::read_dir(&h.0).unwrap().count(), 0);
}

#[test]
fn invalid_control_syntax_exits_before_transport_and_omits_input_values() {
    let h = Home::new();
    let marker = format!("fixture-{}", getrandom::u64().unwrap());
    let url = "https://example.invalid/";
    for args in [
        &["import", "--format"][..],
        &["import", "--format="],
        &["import", "sample", "--format", &marker],
        &["import", "sample", &marker],
        &["import", "--dry-run"],
        &["quicklinks", "add", "guide", url, "--name", "--symbol"],
        &["quicklinks", "add", "guide", url, &marker],
        &["quicklinks", "add", "guide", url, "--app"],
        &["quicklinks", "remove"],
        &["snippets", "add", &marker],
        &["snippets", "remove"],
        &["--socket", "absent", "import", "--format="],
        &[
            "--socket",
            "absent",
            "quicklinks",
            "add",
            "guide",
            url,
            "--app",
        ],
    ] {
        let output = h.output(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(&marker));
    }
    assert!(!h.0.join("config").exists());
    let missing = h.output(&["import", "missing.csv", "--dry-run"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&missing.stdout).unwrap()["ok"],
        false
    );
}

#[test]
fn link_control_returns_only_the_navigation_receipt_and_requires_one_url() {
    let home = Home::new();
    for (verb, target, mode) in [
        ("open", "silex://search?q=20%25%20off%20150", "root"),
        ("open-url", "switchblade://mode/emoji/", "emoji"),
        ("open", "switchblade://command/calc_history", "calc-history"),
        ("open", "silex://command/create_snippet", "snippets"),
        ("open_url", "silex://mode/settings?tab=hotkeys", "settings"),
    ] {
        let reply = home.call(&["--demo", verb, target]);
        assert_eq!(
            reply["data"],
            json!({"outcome":"opened", "mode":mode, "visible":true})
        );
    }
    for args in [
        &["--demo", "open_url"][..],
        &["--demo", "open-url", "silex://search", "silex://mode/emoji"],
        &["--demo", "open_url", "silex://command/restart"],
        &["--demo", "run-link", "silex://command/media_next"],
        &["--demo", "open_url", "silex://command/paste_deck"],
        &["--demo", "open_url", "silex://command/clipboard"],
        &["--demo", "open_url", "silex://mode/clipboard"],
    ] {
        assert_eq!(home.call(args)["ok"], false);
    }
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}
