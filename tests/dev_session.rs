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
