//! Opt-in wall-clock measurements. No thresholds on shared runners.
use silex::search::{Catalog, FileIndex, Index, Item, Profile};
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
            let catalog = Catalog::from(index);
            let start = Instant::now();
            let first = catalog.search(black_box("e"), &p, 0, 10);
            let cold = start.elapsed();
            assert_eq!(first.len(), 10);
            println!(
                "launcher_apps N={n} first_query={:.1}us",
                cold.as_secs_f64() * 1e6
            );
            measure("launcher_apps", n, |q| catalog.search(q, &p, 0, 10).len());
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

#[test]
#[ignore = "compare default and fully ranked first pages on an idle machine"]
fn first_page() {
    let profile = Profile::default();
    let mut full = profile.clone();
    full.pin("app:absent", 0);
    for size in [10_000, 100_000] {
        let index = Index(
            (0..size)
                .map(|i| Item::new(format!("app:{i}"), "Sample"))
                .collect(),
        );
        for (label, p) in [("full", &full), ("default", &profile)] {
            let mut times = Vec::new();
            for n in 0..272 {
                let start = Instant::now();
                let result = black_box(&index).search(black_box(""), black_box(p), 0, 10);
                let elapsed = start.elapsed();
                assert!(result.into_iter().eq(0..10));
                if n >= 16 {
                    times.push(elapsed.as_nanos());
                }
            }
            times.sort_unstable();
            println!(
                "{label} N={size} p50={}ns p95={}ns p99={}ns",
                times[127], times[243], times[253]
            );
        }
    }
}

#[test]
#[ignore = "run in release mode with process resource accounting"]
fn dense_page() {
    let index = Index(
        (0..100_000)
            .map(|i| Item::new(format!("app:{i}"), "Document Viewer"))
            .collect(),
    );
    let profile = Profile::default();
    let expected: Vec<_> = (0..10).collect();
    let start = Instant::now();
    for _ in 0..64 {
        let rows = index.search(black_box("document"), &profile, 0, 10);
        assert_eq!(rows, expected);
    }
    println!("dense 64 first pages in {:?}", start.elapsed());
}
