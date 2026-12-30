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
        let root = std::env::temp_dir().join(format!("silex-list-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn run(&self, args: &[&str]) -> Output {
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
        cmd.current_dir(&self.0)
            .env("PATH", &self.0)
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

fn list(home: &Home, args: &[&str]) -> String {
    let output = home.run(args);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("example.invalid"));
    assert!(!text.contains("silex-list-"));
    text
}

fn seed(home: &Home) {
    for (path, slug) in [
        ("extensions/synthetic/switchblade.toml", "synthetic"),
        ("providers.d/provider.toml", "provider"),
    ] {
        let path = home.0.join("config").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            format!(
                r#"schema = 1
slug = "{slug}"
title = "Synthetic"
tint = "blue"
[[commands]]
name = "check"
title = "Check"
url = "https://example.invalid/"
[[commands]]
name = "next"
title = "Next"
tint = "green"
url = "https://example.invalid/next"
"#
            ),
        )
        .unwrap();
    }
}

#[test]
fn demo_uses_bundled_metadata_only_and_preserves_command_order() {
    let home = Home::new();
    seed(&home);
    let output = list(&home, &["ctl", "extensions", "list", "--demo", "--json"]);
    assert_eq!(output, list(&home, &["--demo", "ext", "list", "--json"]));
    let result: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(result["ok"], true);
    let packs = result["data"]["packs"].as_array().unwrap();
    let commands = result["data"]["commands"].as_array().unwrap();
    assert_eq!(packs.len(), if cfg!(target_os = "macos") { 6 } else { 3 });
    if !cfg!(target_os = "macos") {
        assert_eq!(commands.len(), 9);
    }
    for pack in packs {
        assert_eq!(pack["source"], "demo");
        assert_eq!(
            pack["manifest"],
            format!("bundled:{}", pack["slug"].as_str().unwrap())
        );
        assert_eq!(
            pack["commands"],
            commands
                .iter()
                .filter(|c| c["pack"] == pack["slug"])
                .count()
        );
    }
    assert_eq!(
        commands[0],
        serde_json::json!({"key":"ext:hex/toggle-dictation","pack":"hex","title":"Toggle Dictation","source":"demo","target":"argv","tint":"amber"})
    );
    assert_eq!(commands.last().unwrap()["tint"], "purple");
    let mut tsv = String::new();
    for row in commands {
        assert_eq!(row["source"], "demo");
        for key in ["key", "title", "source", "target"] {
            tsv.push_str(row[key].as_str().unwrap());
            tsv.push(if key == "target" { '\n' } else { '\t' });
        }
    }
    assert_eq!(list(&home, &["--demo", "ext"]), tsv);
    assert_eq!(list(&home, &["extensions", "list", "--demo"]), tsv);
}

#[test]
fn list_reports_sources_and_tint_overrides_without_private_targets() {
    let home = Home::new();
    seed(&home);
    let output = list(&home, &["ext", "list", "--json"]);
    let result: Value = serde_json::from_str(&output).unwrap();
    let packs = result["data"]["packs"].as_array().unwrap();
    let commands = result["data"]["commands"].as_array().unwrap();
    for (i, source) in ["user", "providers.d"].iter().enumerate() {
        assert_eq!(packs[i]["source"], *source);
        assert_eq!(packs[i]["commands"], 2);
        assert_eq!(commands[i * 2]["source"], *source);
        assert_eq!(commands[i * 2]["target"], "url");
        assert_eq!(commands[i * 2]["tint"], "blue");
        assert_eq!(commands[i * 2 + 1]["tint"], "green");
    }
    assert!(
        list(&home, &["ctl", "extensions"]).starts_with("ext:synthetic/check\tCheck\tuser\turl\n")
    );
}

#[test]
fn plugin_log_output_only_contains_recognized_metadata() {
    let home = Home::new();
    let dir = home.0.join("share");
    let path = dir.join("plugin-fixture.log");
    let args = ["ctl", "extensions", "logs", "fixture"];
    assert_eq!(list(&home, &args), "No logs for fixture\n");
    assert!(!dir.exists());
    fs::create_dir(&dir).unwrap();
    fs::write(
        &path,
        concat!(
            "7 [INFO] Silex SDK smoke completed\n",
            "8 [WARN] synthetic private text\n",
            "9 [ERROR] network timeout\n",
            "10 [DEBUG] example.invalid/fixture\n",
            "unstructured content\n",
            "11 [INFO] ready\u{1b}[2J"
        ),
    )
    .unwrap();
    let visible = list(&home, &args);
    assert_eq!(
        visible,
        concat!(
            "7 [INFO] Silex SDK smoke completed\n",
            "8 [WARN] [redacted]\n",
            "9 [ERROR] network timeout\n",
            "10 [DEBUG] [redacted]\n",
            "11 [INFO] [redacted]\n"
        )
    );
    assert_eq!(
        list(&home, &["--demo", "ext", "logs", "fixture"]),
        "No logs for fixture\n"
    );
    for bad in ["", "../fixture", "Fixture", "a.b", &"a".repeat(65)] {
        let output = home.run(&["ext", "logs", bad]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().trim(),
            "usage: silex ext logs <slug>"
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&path, dir.join("plugin-link.log")).unwrap();
        assert_eq!(list(&home, &["ext", "logs", "link"]), "No logs for link\n");
    }
}
