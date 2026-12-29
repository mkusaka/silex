//! Opt-in wall-clock measurements. No thresholds on shared runners.
use silex::search::{FileIndex, Index, Item, Profile};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

fn measure(label: &str, size: usize, mut query: impl FnMut(&str) -> usize) {
    const TERMS: [&str; 8] = [
        "e", "ed", "editor", "edtr", "editor 9", "project", "東京", "absent",
    ];
    let mut samples = Vec::with_capacity(256);
    let mut checksum = 0;
    for n in 0..272 {
        let term = black_box(TERMS[n % TERMS.len()]);
        let start = Instant::now();
        let count = black_box(query(term));
        let elapsed = start.elapsed();
        if n >= 16 {
            samples.push(elapsed);
            checksum += count
        }
    }
    assert!(checksum > 0);
    samples.sort_unstable();
    let micros = |d: Duration| d.as_secs_f64() * 1e6;
    println!(
        "{label} N={size} p50={:.1}us p95={:.1}us p99={:.1}us max={:.1}us checksum={checksum}",
        micros(samples[127]),
        micros(samples[243]),
        micros(samples[253]),
        micros(samples[255])
    );
}

#[test]
#[ignore = "run explicitly in release mode on an idle machine"]
fn latency() {
    let p = Profile::default();
    for n in [10_000, 100_000, 1_000_000] {
        if n == 1_000_000 && std::env::var_os("SILEX_BENCH_LARGE").is_none() {
            continue;
        }
        let title = |i: usize| match i % 8 {
            0 => format!("Editor {i}"),
            1 => format!("東京 {i}"),
            2 => format!("Project {i}"),
            _ => format!("Document {i}"),
        };
        {
            let index = Index(
                (0..n)
                    .map(|i| Item::new(format!("app:{i}"), &title(i)))
                    .collect(),
            );
            measure("apps", n, |q| index.search(q, &p, 0, 10).len());
        }
        {
            let mut files = FileIndex::default();
            for i in 0..n {
                files.insert(&format!("work/{}/{}.txt", i % 53, title(i)), 2);
            }
            measure("files", n, |q| files.search(q, true, 0, 10, &p).paths.len());
        }
    }
}
