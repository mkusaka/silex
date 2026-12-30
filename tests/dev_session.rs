//! Separate processes share only the selected demo session.
use std::{fs, process::Command};
#[test]
fn named_session_cli() {
    let home = std::env::temp_dir().join(format!("silex-dev-cli-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &home)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(
        !run(&["--dev-session", "example", "inspect"])
            .status
            .success()
    );
    assert!(
        !run(&["--demo", "--dev-session", "../other", "inspect"])
            .status
            .success()
    );
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    let set = run(&[
        "--synthetic-catalog",
        "--dev-session",
        "example",
        "set",
        "root",
        "Café",
        "4",
        "15",
    ]);
    assert!(set.status.success());
    assert!(!String::from_utf8_lossy(&set.stdout).contains("Café"));
    let inspect = run(&["--demo", "dev-session", "example", "inspect"]);
    assert_eq!(set.stdout, inspect.stdout);
    let state: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(state["query_cursor"], 3);
    assert_eq!(state["query_bytes"], 5);
    assert!(
        run(&["--demo", "dev-session", "example", "clear"])
            .status
            .success()
    );
    assert_eq!(fs::read_dir(home.join("dev-sessions")).unwrap().count(), 0);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn demo_and_synthetic_profiles_have_distinct_starting_pins() {
    let home = std::env::temp_dir().join(format!("silex-demo-pins-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let pins = |flags: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &home)
            .args(flags)
            .args(["ctl", "inspect"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rows = reply["data"]["rows"].as_array().unwrap();
        [0, 1].map(|index| rows[index]["title"].as_str().unwrap().to_owned())
    };
    let platform = if cfg!(windows) {
        ["Microsoft Edge", "Windows Terminal"]
    } else {
        ["Safari", "Ghostty"]
    };
    assert_eq!(pins(&["--demo"]), platform);
    assert_eq!(
        pins(&["--demo", "--synthetic-catalog"]),
        ["Notes", "Terminal"]
    );
    assert_eq!(
        pins(&["--synthetic-catalog", "--demo"]),
        ["Notes", "Terminal"]
    );
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    fs::remove_dir(&home).unwrap();
}

#[test]
fn demo_aliases_resolve_shared_fixtures_without_entering_offline_search() {
    let home = std::env::temp_dir().join(format!("silex-demo-alias-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let search = |flags: &[&str], query: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &home)
            .args(flags)
            .args(["ctl", "search", query])
            .output()
            .unwrap();
        assert!(output.status.success());
        let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        response["data"].as_array().unwrap().clone()
    };
    for (alias, title, kind) in [
        ("bye", "Email Sign-off", "snippet"),
        ("myip", "Copy Local IP", "script"),
    ] {
        let demo = search(&["--demo"], alias);
        assert_eq!(demo[0]["title"], title);
        assert_eq!(demo[0]["kind"], kind);
        let fixture = search(&["--demo", "--synthetic-catalog"], title);
        assert!(fixture.iter().any(|row| row["title"] == title));
        let offline = search(&[], alias);
        assert!(!offline.iter().any(|row| row["title"] == title));
    }
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    fs::remove_dir(&home).unwrap();
}
