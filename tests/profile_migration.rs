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
        concat!(
            "# switchblade-overrides v2\nP\tcmd:clipboard\t0\nC\t3\nK\topt+shift+k\n",
            "H\tcmd:clipboard\t6\t9\tprivate-label\n",
            "A\tfind\tcmd:clipboard\nA\tFIND\tcmd:emoji\nX\tcmd:calc_history\n",
        ),
    )
    .unwrap();
    fs::write(
        source.join("config/gif.tsv"),
        "library\tprivate-fixture\nmax_kb\t3072\nmax_kb\t+128\n",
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
    assert!(!String::from_utf8_lossy(&preview.stdout).contains("private-fixture"));
    assert!(
        invoke(&["migrate-profile", input, "--apply"])
            .status
            .success()
    );
    let gif = dest.join("config/gif.tsv");
    assert_eq!(fs::read_to_string(&gif).unwrap(), "max_kb\t3072\n");
    let items = dest.join("config/item-hotkeys.json");
    assert!(!items.exists());
    let read = invoke(&["settings", "show"]);
    let value: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(value["pins"][0], "command:clipboard");
    assert_eq!(
        value["aliases"],
        serde_json::json!({"command:emoji":"find"})
    );
    assert_eq!(value["hidden"], serde_json::json!(["command:history"]));
    let config = invoke(&["config", "get", "accent"]);
    assert!(String::from_utf8_lossy(&config.stdout).contains("teal"));
    assert!(invoke(&["migrate-profile", "--rollback"]).status.success());
    assert!(!gif.exists());
    assert!(!dest.join("config/overrides.tsv").exists());
    assert!(source.join("config/overrides.tsv").exists());
    // A fresh CLI process must be able to use the migrated data offline.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::create_dir_all(source.join("share")).unwrap();
    fs::write(source.join("share/rates-cache.tsv"),format!(
        "SWITCHBLADE_RATES_V1\nFIAT_META\t{}\t{now}\t0\nF\tUSD\t1\nF\tEUR\t1.25\nC\tBTC\t41000\t{now}\n",
        now/86400
    )).unwrap();
    let preview = invoke(&["migrate-profile", input, "--history", "--hotkeys"]);
    assert!(preview.status.success());
    let report: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert_eq!(report["hotkeys"]["items"], 1);
    assert_eq!(report["hotkeys"]["summon"], true);
    assert!(!report.to_string().contains("private-label"));
    assert!(!items.exists());
    let apply = invoke(&[
        "migrate-profile",
        input,
        "--history",
        "--hotkeys",
        "--apply",
    ]);
    assert!(apply.status.success());
    let bindings: serde_json::Value = serde_json::from_slice(&fs::read(&items).unwrap()).unwrap();
    assert_eq!(bindings["command:clipboard"], "Alt+Shift+V");
    let config = invoke(&["config", "get", "summon_hotkey"]);
    assert!(String::from_utf8_lossy(&config.stdout).contains("opt+shift+k"));
    let fiat = invoke(&["rates", "convert", "10", "USD", "EUR"]);
    assert!(fiat.status.success());
    let fiat: serde_json::Value = serde_json::from_slice(&fiat.stdout).unwrap();
    assert_eq!(fiat["source"], "Imported Switchblade profile");
    assert_eq!(fiat["copy_text"], "8");
    let crypto = invoke(&["rates", "convert", "1", "BTC", "USD"]);
    assert!(crypto.status.success());
    let crypto: serde_json::Value = serde_json::from_slice(&crypto.stdout).unwrap();
    assert_eq!(crypto["copy_text"], "41000");
    assert!(invoke(&["migrate-profile", "--rollback"]).status.success());
    assert!(!items.exists());
    assert!(!dest.join("cache/fiat.json").exists());
    assert!(!dest.join("cache/crypto.json").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn every_registry_value_matches_the_v013_profile_fixture() {
    let root = std::env::temp_dir().join(format!(
        "silex-profile-fixture-{}",
        getrandom::u64().unwrap()
    ));
    let source = root.join("export");
    let dest = root.join("destination");
    fs::create_dir_all(source.join("config")).unwrap();
    fs::write(
        source.join("config/overrides.tsv"),
        include_str!("fixtures/profile/config/overrides.tsv"),
    )
    .unwrap();
    fs::write(
        source.join("config/glass.tsv"),
        include_str!("fixtures/profile/config/glass.tsv"),
    )
    .unwrap();
    let invoke = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &dest)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    let applied = invoke(&[
        "migrate-profile",
        source.to_str().unwrap(),
        "--apply",
        "--hotkeys",
    ]);
    assert_eq!(applied["settings"], 41);
    assert_eq!(applied["preserved_only"], 3);
    assert_eq!(applied["hotkeys"]["items"], 1);
    let report = invoke(&["ctl", "config", "list", "--json"]);
    let settings = report["data"].as_array().unwrap();
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/profile/expected.json")).unwrap();
    assert_eq!(settings.len(), 43);
    for row in settings {
        let key = row["key"].as_str().unwrap();
        assert_eq!(row["value"], expected[key], "{key}");
    }
    invoke(&["migrate-profile", "--rollback"]);
    assert!(!dest.join("config/control-settings.json").exists());
    fs::remove_dir_all(root).unwrap();
}
