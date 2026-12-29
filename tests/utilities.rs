//! Exercise utility commands across process boundaries with isolated local data.
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Profile(PathBuf);

impl Profile {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("silex-cli-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn invoke(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_silex"))
            .env("SILEX_HOME", &self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) -> Value {
        let result = self.invoke(args);
        assert!(result.status.success(), "command failed: {}", args[0]);
        serde_json::from_slice(&result.stdout).unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn window_plans_are_display_independent() {
    let profile = Profile::new("frames");
    let commands = profile.run(&["windows", "list"]);
    assert!(commands.as_array().unwrap().contains(&json!("left-half")));
    let frame = profile.run(&[
        "windows",
        "plan",
        "window_left_half",
        "0",
        "25",
        "1440",
        "805",
        "180",
        "110",
        "960",
        "640",
        "--gap",
        "12",
    ]);
    assert_eq!(frame, json!({"x":12,"y":37,"width":702,"height":781}));
}

#[test]
fn offline_currency_snapshot_is_shared_and_expires() {
    let profile = Profile::new("rates");
    let cache = profile.0.join("cache");
    fs::create_dir(&cache).unwrap();
    let file = cache.join("fiat.json");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut data = json!({"result":"success","base_code":"USD","time_last_update_unix":now,
        "fetched":now,"rates":{"USD":1,"EUR":0.8,"JPY":160.0}});
    fs::write(&file, data.to_string()).unwrap();
    let args = ["rates", "convert", "100", "USD", "JPY"];
    let result = profile.run(&args);
    assert_eq!(result["title"], "¥16,000");
    assert_eq!(result["copy_text"], "16000");
    let row = profile.run(&["ctl", "search", "100 USD to EUR"]);
    assert_eq!(row["data"][0]["title"], "€80.00");
    assert_eq!(row["data"][0]["copy_text"], "80");
    data["fetched"] = json!(now - 86_400);
    fs::write(&file, data.to_string()).unwrap();
    assert!(!profile.invoke(&args).status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), data.to_string());
}

#[test]
fn weather_rejects_missing_location() {
    let profile = Profile::new("weather");
    assert!(!profile.invoke(&["weather"]).status.success());
}

#[test]
fn timer_edits_survive_restarts() {
    let profile = Profile::new("timer");
    let started = profile.run(&["timers", "start", "25m", "tea"]);
    assert_eq!(started["id"], 1);
    assert_eq!(started["total_s"], 1500);
    let paused = profile.run(&["timers", "pause", "1"]);
    assert_eq!(paused["state"], "paused");
    let extended = profile.run(&["timers", "add", "1", "60"]);
    assert_eq!(extended["left_s"], paused["left_s"].as_i64().unwrap() + 60);
    assert_eq!(profile.run(&["timers", "list"])[0], extended);
    assert_eq!(profile.run(&["timers", "resume", "1"])["state"], "running");
    assert_eq!(profile.run(&["timers", "reset", "1"])["total_s"], 1560);
    profile.run(&["timers", "remove", "1"]);
    assert_eq!(profile.run(&["timers", "list"]), json!([]));
}

#[test]
fn explicit_storage_scan_preserves_contents() {
    let profile = Profile::new("disk");
    let folder = profile.0.join("sample");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("data");
    fs::write(&file, b"sample").unwrap();
    let result = profile.run(&["storage", folder.to_str().unwrap()]);
    assert_eq!(result["logical_bytes"], 6);
    assert_eq!(result["partial"], false);
    assert_eq!(result["rows"][0]["name"], "data");
    assert_eq!(fs::read(&file).unwrap(), b"sample");
}

#[test]
fn agenda_demo_ignores_profile_exports() {
    let profile = Profile::new("agenda");
    let config = profile.0.join("config");
    fs::create_dir(&config).unwrap();
    fs::write(
        config.join("contacts.vcf"),
        "BEGIN:VCARD\nFN:Local Example\nEND:VCARD\n",
    )
    .unwrap();
    fs::write(
        config.join("calendar.ics"),
        "BEGIN:VCALENDAR\nEND:VCALENDAR\n",
    )
    .unwrap();
    assert_eq!(
        profile.run(&["contacts"])["contacts"][0]["name"],
        "Local Example"
    );
    assert_eq!(profile.run(&["schedule"])["events"], json!([]));
    let demo = profile.run(&["--demo", "contacts"]);
    assert_eq!(demo["contacts"][0]["name"], "Alex Example");
    let schedule = profile.run(&["--demo", "schedule"]);
    assert_eq!(schedule["events"][1]["meeting"]["provider"], "Google Meet");
}

#[cfg(target_os = "linux")]
#[test]
fn process_snapshot_is_bounded_and_sorted() {
    if !std::path::Path::new("/proc/meminfo").is_file() {
        return;
    }
    let profile = Profile::new("monitor");
    let data = profile.run(&["monitor"]);
    assert!(data["memory_total_bytes"].as_u64().unwrap() > 0);
    let rows = data["processes"].as_array().unwrap();
    assert!(rows.len() <= 64);
    assert!(rows.windows(2).all(|pair| {
        pair[0]["rss_bytes"].as_u64().unwrap() >= pair[1]["rss_bytes"].as_u64().unwrap()
    }));
}
