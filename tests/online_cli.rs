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
test "$1" = --disable
for url in "$@"; do :; done
case "$url" in
    'https://api.fxtwitter.com/demo/status/42')
        case "$*" in *'--max-redirs 0 --proto =http,https --max-filesize 1048576'*) ;; *) exit 1 ;; esac
        ;;
    'https://video.twimg.com/'*)
        case "$*" in *'--max-redirs 0'*'--proto =https --max-filesize 67108864'*) ;; *) exit 1 ;; esac
        ;;
    *) case "$*" in *'--proto =https --max-redirs 0'*) ;; *) exit 1 ;; esac ;;
esac
host=${url#https://}
printf '%s\n' "${host%%/*}" >> "$SILEX_HOME/calls"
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
    'https://api.fxtwitter.com/demo/status/42')
        printf '%s\n200' '{"code":200,"tweet":{"media":{"all":[{"type":"photo"},{"type":"gif","url":"https://video.twimg.com/first.gif"},{"type":"video","url":"https://video.twimg.com/second.gif"}]}}}'
        ;;
    'https://video.twimg.com/second.gif')
        printf 'GIF89a synthetic\n200'
        ;;
    'https://api.coinbase.com/v2/exchange-rates?currency=USD')
        printf '%s\n200' '{"data":{"currency":"USD","rates":{"ETH":"0.00025"}}}'
        ;;
    'https://query1.finance.yahoo.com/v8/finance/chart/TEST?range=1d&interval=5m')
        printf '%s\n200' '{"chart":{"result":[]}}'
        ;;
    'https://query2.finance.yahoo.com/v8/finance/chart/TEST?range=1d&interval=5m')
        printf '%s\n200' '{"chart":{"result":[{"meta":{"symbol":"TEST","currency":"USD","regularMarketPrice":125.5},"indicators":{"quote":[{"close":[124,125.5]}]}}]}}'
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

    fn hosts(&self) -> String {
        fs::read_to_string(self.0.join("calls")).unwrap_or_default()
    }
    fn calls(&self) -> usize {
        self.hosts().lines().count()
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
    assert_eq!(provider.hosts(), "open.er-api.com\n");
    fs::write(provider.0.join("fail"), "").unwrap();
    let failed = provider.invoke(&refresh, "");
    assert!(!failed.status.success());
    for bytes in [failed.stdout, failed.stderr] {
        assert!(!String::from_utf8_lossy(&bytes).contains("private-"));
    }
    assert_eq!(fs::read(file).unwrap(), initial);
    // One successful primary call, followed by failures on both providers.
    let hosts = provider.hosts();
    assert_eq!(
        hosts,
        "open.er-api.com\nopen.er-api.com\napi.frankfurter.app\n"
    );
    let conversion = provider.run(&["rates", "convert", "10", "EUR", "JPY"], "");
    assert_eq!(conversion["copy_text"], "2000");
    assert_eq!(provider.hosts(), hosts);
}

#[test]
fn quote_fallback_and_crypto_conversion_use_explicit_requests() {
    let provider = Provider::new("prices");
    for args in [
        &["--demo", "rates", "quote", "TEST"][..],
        &["--demo", "rates", "crypto"],
        &["rates", "quote", "BAD/ID"],
        &["rates", "convert", "1", "ETH", "USD"],
    ] {
        assert!(!provider.invoke(args, "").status.success());
    }
    assert_eq!(provider.calls(), 0);
    let result = provider.run(&["rates", "quote", "test"], "");
    assert_eq!(result["price"], 125.5);
    assert_eq!(result["symbol"], "TEST");
    assert_eq!(
        provider.hosts(),
        "query1.finance.yahoo.com\nquery2.finance.yahoo.com\n"
    );
    let prices = provider.run(&["rates", "crypto"], "");
    assert_eq!(prices["ETH"]["price"], 4000.);
    let result = provider.run(&["rates", "convert", "2", "ETH", "USD"], "");
    assert_eq!(result["title"], "$8,000.00");
    assert_eq!(
        provider.hosts(),
        "query1.finance.yahoo.com\nquery2.finance.yahoo.com\napi.coinbase.com\n"
    );
}

#[test]
fn selected_post_media_saves_in_a_disposable_library() {
    let provider = Provider::new("gif");
    let source = "https://x.com/demo/status/42/video/2?share=test";
    assert!(
        !provider
            .invoke(&["--demo", "gif", source], "")
            .status
            .success()
    );
    assert!(
        !provider
            .invoke(&["gif", "http://example.test/item.gif"], "")
            .status
            .success()
    );
    assert_eq!(provider.calls(), 0);
    let library = provider.0.join("config/gifs");
    fs::create_dir_all(library.join("gifs")).unwrap();
    let out = provider.invoke(&["gif", source], "");
    assert!(out.status.success());
    let file = library.join("gifs/42.gif");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        file.to_string_lossy()
    );
    assert_eq!(fs::read(file).unwrap(), b"GIF89a synthetic");
    let index = fs::read_to_string(library.join("gifs.tsv")).unwrap();
    assert!(index.ends_with("https://x.com/demo/status/42/video/2\n"));
    assert_eq!(provider.hosts(), "api.fxtwitter.com\nvideo.twimg.com\n");
}

#[test]
fn configured_currency_uses_cached_rates_without_network_access() {
    let p = Provider::new("preferred-currency");
    let root = p.0.join("cache");
    fs::create_dir_all(&root).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let record = serde_json::json!({
        "result":"success","base_code":"USD","time_last_update_unix":now,"fetched":now,
        "rates":{"USD":1,"EUR":0.5,"JPY":150,"ALL":100,"DZD":130,"TRY":30,"CUP":24}
    });
    fs::write(root.join("fiat.json"), record.to_string()).unwrap();
    let choose = |s: &str| {
        let result = p.run(
            &[
                "ctl",
                "config.set-json",
                "default_currency",
                &serde_json::json!(s).to_string(),
            ],
            "",
        );
        assert_eq!(result["data"]["value"], s);
    };
    let search = |q: &str| p.run(&["ctl", "search", q], "")["data"][0].clone();
    choose("JPY");
    for (q, copy) in [
        ("10 EUR", "3000"),
        ("10EUR into", "3000"),
        ("$10", "1500"),
        ("€1 to", "300"),
        ("150 yen", "1"),
        ("10 EUR to dol", "20"),
        ("10 EUR -> USD", "20"),
        ("1 usd in DZD", "130"),
        ("100 ALL", "150"),
        ("100 all to usd", "1"),
        ("30 try to dollars", "1"),
        ("1 dollar to jpy", "150"),
    ] {
        let row = search(q);
        assert_eq!(row["copy_text"], copy, "{q}: {row}");
        assert!(row["subtitle"].as_str().unwrap().starts_with("Rate · "));
    }
    for q in ["100 all", "30 try to d", "5 cups", "10 km to mi"] {
        assert!(
            !search(q)["subtitle"]
                .as_str()
                .unwrap_or("")
                .starts_with("Rate · "),
            "{q}"
        );
    }
    choose("DZD");
    assert_eq!(search("$1")["copy_text"], "130");
    assert_eq!(p.calls(), 0);
}
