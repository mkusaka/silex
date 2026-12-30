//! Extension control contracts with a fresh profile per test.
#[path = "../src/plugin/test_guest.rs"]
mod test_guest;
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

#[test]
fn validation_reports_line_numbers_without_loading_a_module_or_disclosing_targets() {
    let home = Home::new();
    let file = home.0.join("switchblade.toml");
    let base = r#"schema = 1
slug = "fixture"
title = "Synthetic"
icon = "waveform"
[[commands]]
name = "check"
title = "Check"
url = "https://example.invalid/"
"#;
    fs::write(&file, base).unwrap();
    assert_eq!(
        list(&home, &["ext", "validate", "."]),
        "OK: fixture (1 commands)\n"
    );
    let args = [
        "ctl",
        "extensions",
        "validate",
        "--json",
        file.to_str().unwrap(),
    ];
    let data: Value = serde_json::from_str(&list(&home, &args)).unwrap();
    assert_eq!(
        data,
        serde_json::json!({"ok":true,"slug":"fixture","commands":1,"warnings":[],"path":"switchblade.toml"})
    );
    let warn =
        base.replace("waveform", "unknown.fixture") + "icon = \"private/folder/fixture.png\"\n";
    fs::write(&file, &warn).unwrap();
    let text = list(&home, &args);
    assert!(!text.contains("private/"));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["warnings"][0]["line"], 4);
    assert_eq!(data["warnings"][1]["line"], 9);
    assert_eq!(data["warnings"][1]["severity"], "warning");
    fs::write(&file, format!("{warn}future_field = \"internal\"\n")).unwrap();
    let out = home.run(&args);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty());
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["diagnostics"][2]["line"], 10);
    assert_eq!(result["diagnostics"][2]["code"], "ext.manifest.unknown_key");
    assert!(!result.to_string().contains("internal"));
    let module = base
        .split("url =")
        .next()
        .unwrap()
        .replace("schema = 1", "schema = 2\nabi = 1\nwasm = \"plugin.wasm\"");
    fs::write(&file, module).unwrap();
    assert_eq!(
        list(&home, &["--demo", "ext", "validate", "."]),
        "OK: fixture (1 commands)\n"
    );
    assert_eq!(home.run(&["ext", "validate"]).status.code(), Some(2));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn validation_rejects_symlinks_and_world_writable_files() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let home = Home::new();
    let path = home.0.join("fixture.toml");
    fs::write(&path, "schema=1\n").unwrap();
    symlink(&path, home.0.join("switchblade.toml")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    for file in ["fixture.toml", "switchblade.toml", "."] {
        let out = home.run(&["ext", "validate", file, "--json"]);
        assert_eq!(out.status.code(), Some(1));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["diagnostics"][0]["code"], "ext.trust.unreadable");
    }
}

#[test]
fn schema_specific_diagnostics_report_nested_field_lines() {
    let home = Home::new();
    let path = home.0.join("switchblade.toml");
    let syntax = r#"schema=1
slug="sample"
[[commands]]
name="check"
title="Check"
url="https://example.invalid/"
"#;
    let guest = r#"schema=2
abi=1
wasm="plugin.wasm"
slug="sample"
[[commands]]
name="check"
title="Check"
"#;
    for (base, tail, line, code) in [
        (syntax, "[capabilities]\nnotify=true", 8, "unknown_key"),
        (
            syntax,
            "[[commands.arguments]]\nname='term'\nrequired='true'",
            9,
            "type_mismatch",
        ),
        (guest, "[budget]\nmemory_mb=128", 9, "invalid_budget"),
        (
            guest,
            "[capabilities]\nhttp='example.invalid'",
            9,
            "type_mismatch",
        ),
        (
            guest,
            "[[widgets]]\nname='clock'\nrefresh_s=10",
            8,
            "invalid_widget_refresh",
        ),
    ] {
        fs::write(&path, format!("{base}{tail}\n")).unwrap();
        let out = home.run(&["extensions", "validate", "switchblade.toml", "--json"]);
        assert_eq!(out.status.code(), Some(1));
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["diagnostics"][0]["line"], line);
        assert_eq!(
            result["diagnostics"][0]["code"],
            format!("ext.manifest.{code}")
        );
    }
    fs::write(
        &path,
        format!("{guest}[budget]\nmemory_mb=16\n[capabilities]\nnotify=true\n"),
    )
    .unwrap();
    assert_eq!(
        list(&home, &["ext", "validate", "."]),
        "OK: sample (1 commands)\n"
    );
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
}

const LOCAL: &str = r#"schema=1
slug="fixture"
title="Synthetic"
[[commands]]
name="go"
title="Check"
url="https://example.invalid/fixture"
"#;

#[test]
fn local_lifecycle_requires_approval_and_limits_purge_to_exact_slug() {
    let home = Home::new();
    fs::write(home.0.join("switchblade.toml"), LOCAL).unwrap();
    let module = home.0.join("config/extensions/fixture/switchblade.toml");
    let declined = home.run(&["ext", "install", "."]);
    assert_eq!(declined.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&declined.stderr).contains("--yes"));
    assert!(!String::from_utf8_lossy(&declined.stdout).contains("example.invalid"));
    assert!(!home.0.join("config").exists());
    let install = ["ctl", "extensions", "install", "--yes", "switchblade.toml"];
    let summary = list(&home, &install);
    assert!(summary.contains("url: go"));
    assert!(module.is_file());
    assert!(!home.run(&install).status.success());
    for name in ["fixture", "fixture-next"] {
        for template in [
            "share/plugin-{}.kv",
            "share/plugin-{}.log",
            "share/plugin-{}.secrets",
            "data/plugin-{}.grant",
            "data/plugin-{}.kv",
            "data/root-inline-{}+check.grant",
            "data/root-widget-{}+clock.grant",
        ] {
            let file = home.0.join(template.replace("{}", name));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, []).unwrap();
        }
    }
    assert_eq!(
        list(&home, &["ext", "remove", "fixture"]),
        "Removed fixture\n"
    );
    assert!(!module.exists());
    assert!(home.0.join("share/plugin-fixture.kv").is_file());
    list(&home, &["ext", "install", ".", "-y"]);
    let purge = ["extensions", "remove", "--purge", "fixture"];
    let lock = fs::File::create(home.0.join("data/plugin-fixture.lock")).unwrap();
    lock.try_lock().unwrap();
    assert!(!home.run(&purge).status.success());
    drop(lock);
    assert!(
        !home
            .run(&["--demo", "ext", "remove", "fixture", "--purge"])
            .status
            .success()
    );
    assert!(module.exists());
    assert_eq!(
        list(&home, &purge),
        "Removed fixture (and purged plugin data)\n"
    );
    assert!(!module.exists());
    for (dir, count) in [("data", 5), ("share", 3)] {
        let files = fs::read_dir(home.0.join(dir))
            .unwrap()
            .map(|f| f.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), count);
        assert!(
            files
                .iter()
                .all(|name| name.to_string_lossy().contains("fixture-next")
                    || name == "plugin-fixture.lock")
        );
    }
    assert!(!home.run(&purge).status.success());
    assert_eq!(
        fs::read_dir(home.0.join("config/extensions-removed"))
            .unwrap()
            .count(),
        2
    );
}

#[test]
fn noninteractive_guest_review_publishes_nothing_without_approval() {
    let home = Home::new();
    list(&home, &["ext", "new", "sample"]);
    let source = home.0.join("sample");
    let manifest = fs::read(source.join("switchblade.toml")).unwrap();
    fs::write(source.join("plugin.wasm"), test_guest::GUEST_WASM).unwrap();

    // Command::output closes stdin. The permission summary means the actual
    // module passed validation and reached the approval boundary.
    let denied = home.run(&["ctl", "extensions", "install", "sample"]);
    assert_eq!(denied.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&denied.stdout).contains("Requested capabilities: notify"));
    assert!(String::from_utf8_lossy(&denied.stderr).contains("--yes"));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
    assert_eq!(fs::read(source.join("switchblade.toml")).unwrap(), manifest);
    assert_eq!(
        fs::read(source.join("plugin.wasm")).unwrap(),
        test_guest::GUEST_WASM
    );

    // A retry should publish only the reviewed package, leaving no guest state.
    list(&home, &["ext", "install", "sample", "--yes"]);
    let published = home.0.join("config/extensions/sample");
    assert_eq!(fs::read_dir(&published).unwrap().count(), 2);
    assert_eq!(
        fs::read(published.join("switchblade.toml")).unwrap(),
        manifest
    );
    assert_eq!(
        fs::read(published.join("plugin.wasm")).unwrap(),
        test_guest::GUEST_WASM
    );
    assert!(!home.0.join("data").exists());
    assert!(!home.0.join("share").exists());
}

#[test]
fn new_supports_option_order_and_no_overwrite() {
    let home = Home::new();
    list(&home, &["extensions", "new", "--dir", "samples", "example"]);
    let file = home.0.join("samples/example/switchblade.toml");
    let before = fs::read(&file).unwrap();
    assert_eq!(
        list(&home, &["ext", "validate", "samples/example"]),
        "OK: example (1 commands)\n"
    );
    assert!(
        !home
            .run(&["ext", "new", "example", "--dir", "samples"])
            .status
            .success()
    );
    assert_eq!(fs::read(file).unwrap(), before);
    for args in [
        &["ext", "new", "../sibling"][..],
        &["ext", "new", &"a".repeat(65)],
        &["extensions", "remove", "--purge"],
        &["ext", "install", "--yes"],
    ] {
        assert_eq!(home.run(args).status.code(), Some(2));
    }
    assert!(!home.0.join("config").exists());
}

#[cfg(unix)]
#[test]
fn purge_refuses_linked_data_before_archiving() {
    let home = Home::new();
    fs::write(home.0.join("switchblade.toml"), LOCAL).unwrap();
    list(&home, &["ext", "install", ".", "--yes"]);
    let share = home.0.join("share");
    fs::create_dir(&share).unwrap();
    let sibling = share.join("plugin-sibling.kv");
    fs::write(&sibling, []).unwrap();
    std::os::unix::fs::symlink(&sibling, share.join("plugin-fixture.kv")).unwrap();
    assert!(
        !home
            .run(&["ext", "remove", "fixture", "--purge"])
            .status
            .success()
    );
    assert!(sibling.exists());
    assert!(
        home.0
            .join("config/extensions/fixture/switchblade.toml")
            .exists()
    );
}
