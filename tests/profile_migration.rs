//! A real command-line migration against generated data only.
use std::{fs, process::Command};

#[test]
fn migrate_and_restore_across_cli_launches() {
    let root =
        std::env::temp_dir().join(format!("silex-profile-cli-{}", getrandom::u64().unwrap()));
    let source = root.join("export");
    let dest = root.join("destination");
    fs::create_dir_all(source.join("config")).unwrap();
    fs::write(
        source.join("config/overrides.tsv"),
        "# switchblade-overrides v2\nP\tcommand:clipboard\t0\nC\t3\n",
    )
    .unwrap();
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &dest)
            .args(args)
            .output()
            .unwrap()
    };
    let input = source.to_str().unwrap();
    assert!(
        !invoke(&["--demo", "migrate-profile", input, "--apply"])
            .status
            .success()
    );
    let preview = invoke(&["migrate-profile", input]);
    assert!(preview.status.success());
    assert!(!dest.exists());
    assert!(!String::from_utf8_lossy(&preview.stdout).contains(input));
    assert!(
        invoke(&["migrate-profile", input, "--apply"])
            .status
            .success()
    );
    let read = invoke(&["settings", "show"]);
    let value: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(value["pins"][0], "command:clipboard");
    let config = invoke(&["config", "get", "accent"]);
    assert!(String::from_utf8_lossy(&config.stdout).contains("teal"));
    assert!(invoke(&["migrate-profile", "--rollback"]).status.success());
    assert!(!dest.join("config/overrides.tsv").exists());
    assert!(source.join("config/overrides.tsv").exists());
    fs::remove_dir_all(root).unwrap();
}
