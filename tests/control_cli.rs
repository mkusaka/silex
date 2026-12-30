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
    fn call(&self, args: &[&str]) -> Value {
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
        let out = cmd
            .current_dir(&self.0)
            .arg("ctl")
            .args(args)
            .output()
            .unwrap();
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
    assert_eq!(
        h.call(&[
            "quicklinks",
            "add",
            "bad",
            "https://example.invalid",
            "--app"
        ])["ok"],
        false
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
        "ctrl+shift+k"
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
