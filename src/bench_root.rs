//! Reproducible synthetic root workloads. No local profile or filesystem scan.
use serde_json::{Value, json};
use silex::{Launcher, answers, emoji};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

pub(crate) fn files(i: usize) -> String {
    let variants = [
        ("item", ".txt"),
        ("main", ".blood"),
        ("switchblade", ".blood"),
        ("smoke_mac", ".m"),
        ("safari_notes", ".md"),
        ("ocr_capture", ".png"),
        ("opencode_session", ".ts"),
        ("settings_theme", ".blood"),
    ];
    let (name, ext) = variants[i % 8];
    format!("fixture/{name}_{}{ext}", i / 8)
}
pub(crate) fn median(mut times: Vec<Duration>) -> u64 {
    times.sort_unstable();
    times
        .get(times.len() / 2)
        .copied()
        .unwrap_or_default()
        .as_micros() as u64
}

const QUERIES: [&str; 14] = [
    "",
    "a",
    "run",
    "rune",
    "ocr",
    "saf",
    "safr",
    "opnecode",
    "set",
    "pref",
    "smac",
    "main.blood",
    "switchblade main",
    "zzzzzz",
];

fn query(app: &Launcher, q: &str, rounds: usize, verbose: bool) -> u64 {
    let mut top = None;
    let mut samples = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let start = Instant::now();
        let rows = black_box(app.search(black_box(q), 50));
        samples.push(start.elapsed());
        top = rows.into_iter().next();
    }
    let us = median(samples);
    if verbose {
        let name = top.as_ref().map_or("<none>", |r| r.title.as_str());
        println!("  {q:<18} p50={us:>8} us  #1={name}");
    }
    us
}
fn summon(count: usize, rounds: usize, verbose: bool) -> u64 {
    let mut app = Launcher::new(Default::default(), true);
    app.seed_benchmark_files((0..count).map(|i| format!("fixture/item{i}.txt")));
    let now = chrono::Utc::now().timestamp();
    for i in 0..count.min(1000) {
        let id = format!("file:fixture/item{i}.txt");
        app.profile.record(&id, "", now);
        if i < 16 {
            app.profile.pin(&id, i);
        }
    }
    if verbose {
        println!("summon fixture · 40000 files · 1000 usage entries · 16 pins · CPU rows only");
    }
    query(&app, "", rounds, verbose)
}
fn average<T>(mut f: impl FnMut() -> T) -> u64 {
    let start = Instant::now();
    for _ in 0..1000 {
        black_box(f());
    }
    (start.elapsed().as_nanos() / 1000) as u64
}

fn report(count: usize, rounds: usize, summon_us: u64, frames: [u64; 4], verbose: bool) -> Value {
    let start = Instant::now();
    let mut app = Launcher::new(Default::default(), true);
    app.seed_benchmark_files((0..count).map(files));
    if verbose {
        println!(
            "silex · {count} synthetic files · catalog built in {} ms · {rounds} samples per query",
            start.elapsed().as_millis()
        );
    }
    let samples = QUERIES.map(|q| query(&app, q, rounds, verbose));
    let [idle, arrow, highlight, present] = frames;
    json!({
        "schema":"switchblade.bench.v1",
        "version":env!("CARGO_PKG_VERSION"),
        "channel":if cfg!(debug_assertions){"debug"}else{"release"},
        "platform":std::env::consts::OS,
        "metrics":{
            "summon_p50_us":summon_us,
            "root_14q_sum_us":samples.iter().sum::<u64>(),
            "root_empty_us":samples[0],"root_run_us":samples[2],"root_safr_us":samples[6],"root_smac_us":samples[10],
            "calc_ns":average(||answers::answer(black_box("(24 * 60) + 3.5 ^ 2"))),
            "convert_ns":average(||answers::answer(black_box("72 f to c"))),
            "emoji_ns":average(||emoji::search(black_box("fire"),32)),
            "root_encode_ns":idle,"arrow_step_ns":arrow,"hl_encode_ns":highlight,"present_100x_us":present
        }
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let has = |key: &str| args.iter().any(|arg| arg == key);
    let json = has("--bench-json");
    if json || has("--bench") {
        #[cfg(feature = "desktop")]
        let frames = crate::desktop::bench::root_frames()?;
        #[cfg(not(feature = "desktop"))]
        let frames = [0; 4];
        let summon_us = if json { summon(40000, 31, false) } else { 0 };
        let data = report(40000, 15, summon_us, frames, !json);
        if json {
            println!("{data}");
            return Ok(());
        }
        for (name, value) in data["metrics"].as_object().unwrap() {
            if name != "summon_p50_us" {
                println!("  {name:<20} {value}");
            }
        }
    }
    if has("--bench-summon") {
        summon(40000, 31, true);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_report_matches_benchmark_schema() {
        let data = report(24, 1, summon(24, 1, false), [1, 2, 3, 4], false);
        assert_eq!(data["schema"], "switchblade.bench.v1");
        let metrics = &data["metrics"];
        assert_eq!(metrics.as_object().unwrap().len(), 13);
        assert_eq!(metrics["present_100x_us"], 4);
        assert!(metrics["root_14q_sum_us"].as_u64() >= metrics["root_safr_us"].as_u64());
        assert!(answers::answer("(24 * 60) + 3.5 ^ 2").is_some());
        assert!(answers::answer("72 f to c").is_some());
    }
}
