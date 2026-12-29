//! Run the CLI against a synthetic curl executable. PATH has no other entries.
#![cfg(unix)]

use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const CURL: &str = r#"#!/bin/sh
set -eu
printf 'call\n' >> "$SILEX_HOME/calls"
test "$1" = --disable
case "$*" in *'--proto =https --max-redirs 0'*) ;; *) exit 1 ;; esac
for url in "$@"; do :; done
if test -f "$SILEX_HOME/fail"; then
    printf 'private-diagnostic' >&2
    printf 'private-response\n302'
    exit 0
fi
case "$url" in
    'https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=ja&dt=t')
        case "$*" in *Hello*) exit 1 ;; esac
        case "$*" in *'--get --data-urlencode q@-'*) ;; *) exit 1 ;; esac
        IFS= read -r line
        test "$line" = 'Hello & café'
        printf '%s\n200' '[[["こんにちは","Hello"],["！","!"]],null,"en"]'
        ;;
    'https://geocoding-api.open-meteo.com/v1/search?name=Austin%20%26%20rain&count=1&language=en&format=json')
        printf '%s\n200' '{"results":[{"name":"Austin","admin1":"Texas","latitude":30.2672,"longitude":-97.7431}]}'
        ;;
    'https://api.open-meteo.com/v1/forecast?latitude=30.2672&longitude=-97.7431&'*'&temperature_unit=fahrenheit&wind_speed_unit=mph&'*)
        printf '%s\n200' '{
            "current":{"time":"2026-12-20T14:15","temperature_2m":74.2,"weather_code":1},
            "hourly":{"time":["2026-12-20T13:00","2026-12-20T14:00"],"temperature_2m":[70,74],"weather_code":[0,1]},
            "daily":{"time":["2026-12-20"],"temperature_2m_max":[78],"temperature_2m_min":[56],"weather_code":[0]}
        }'
        ;;
    'https://open.er-api.com/v6/latest/USD')
        printf '{"result":"success","base_code":"USD","time_last_update_unix":%s,"rates":{"USD":1,"EUR":0.8,"JPY":160}}\n200' "$FIXTURE_TIME"
        ;;
    *) exit 1 ;;
esac
"#;

struct Provider(PathBuf);

impl Provider {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("silex-provider-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let script = root.join("curl");
        fs::write(&script, CURL).unwrap();
        fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }

    fn invoke(&self, args: &[&str], input: &str) -> Output {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut child = Command::new(env!("CARGO_BIN_EXE_silex"))
            .args(args)
            .env("PATH", &self.0)
            .env("SILEX_HOME", &self.0)
            .env("FIXTURE_TIME", now.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn run(&self, args: &[&str], input: &str) -> Value {
        let out = self.invoke(args, input);
        assert!(out.status.success(), "command failed: {}", args[0]);
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn calls(&self) -> usize {
        fs::read_to_string(self.0.join("calls"))
            .unwrap_or_default()
            .lines()
            .count()
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn translation_uses_stdin_and_requires_explicit_opt_in() {
    let provider = Provider::new("translate");
    let codes = provider.run(&["translate", "languages"], "");
    assert_eq!(codes["source"].as_array().unwrap().len(), 25);
    assert_eq!(codes["target"].as_array().unwrap().len(), 24);
    for args in [
        &["--demo", "translate", "google", "auto", "ja"][..],
        &["translate", "google", "auto", "auto"],
        &["translate", "auto", "ja"],
        &["--demo", "rates", "refresh"],
        &["--demo", "weather", "Austin & rain", "--fahrenheit"],
    ] {
        assert!(!provider.invoke(args, "").status.success());
    }
    assert_eq!(provider.calls(), 0);
    let result = provider.run(&["translate", "google", "auto", "ja"], "Hello & café\n");
    assert_eq!(result["detected"], "en");
    assert_eq!(result["translation"], "こんにちは！");
    assert_eq!(provider.calls(), 1);
}

#[test]
fn weather_encodes_city_and_requests_selected_units() {
    let provider = Provider::new("weather");
    let result = provider.run(&["weather", "Austin & rain", "--fahrenheit"], "");
    assert_eq!(result["location"], "Austin, Texas");
    assert_eq!(result["temperature_unit"], "°F");
    assert_eq!(result["wind_unit"], "mph");
    assert_eq!(result["current"]["temperature"], 74.2);
    assert_eq!(result["hourly"][0]["time"], "2026-12-20T14:00");
    assert_eq!(result["daily"][0]["min"], 56.0);
    assert_eq!(provider.calls(), 2);
}

#[test]
fn failed_refresh_redacts_diagnostics_and_preserves_rates() {
    let provider = Provider::new("rates");
    let refresh = ["rates", "refresh"];
    let result = provider.run(&refresh, "");
    assert_eq!(result["count"], 3);
    let file = provider.0.join("cache/fiat.json");
    let initial = fs::read(&file).unwrap();
    fs::write(provider.0.join("fail"), "").unwrap();
    let failed = provider.invoke(&refresh, "");
    assert!(!failed.status.success());
    for bytes in [failed.stdout, failed.stderr] {
        assert!(!String::from_utf8_lossy(&bytes).contains("private-"));
    }
    assert_eq!(fs::read(file).unwrap(), initial);
    let conversion = provider.run(&["rates", "convert", "10", "EUR", "JPY"], "");
    assert_eq!(conversion["copy_text"], "2000");
    assert_eq!(provider.calls(), 2);
}
