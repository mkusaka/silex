# Latency measurements

Run the ignored release test explicitly on an idle machine.

```sh
cargo test --release --no-default-features --test latency -- --ignored --nocapture
```

Set SILEX_BENCH_LARGE=1 to include one million items. The default run builds synthetic application and file indexes with 10,000 and 100,000 entries. Each sample requests ten results. The benchmark rotates through eight terms covering short prefixes, a full token, an abbreviation, a multi-term query, a Unicode query and a miss. Sixteen warm-ups precede 256 timed samples. Percentiles are nearest ranks. The returned count is consumed inside the timed region, including the cost of dropping results. Construction, process launch, UI and I/O are excluded.

Measurements on a shared host include scheduler delay. Run with the same workload, machine and compiler settings before comparing commits. Keep full user catalogs and personal paths out of saved reports.

## Linux x86-64 sample

This was a release-mode Ohm build with mold using the same search sources and latency harness in an isolated package. A full release build was killed while compiling a WebAssembly dependency under concurrent load. The benchmark ran alongside other work. Each row returned 2,240 results over 256 timed requests.

| Workload | Items | p50 (ms) | p95 (ms) | p99 (ms) |
|---|---:|---:|---:|---:|
| Applications | 10,000 | 0.394 | 2.403 | 12.050 |
| Files | 10,000 | 0.357 | 5.714 | 12.500 |
| Applications | 100,000 | 5.891 | 32.684 | 61.242 |
| Files | 100,000 | 9.392 | 56.716 | 539.720 |

The p99 targets of 1 ms at 10,000 entries and 5 ms at 100,000 were missed in this run. No million-entry claim is made. A comparable idle-host rerun and a benchmark against the upstream release remain necessary before drawing performance conclusions.

## Search optimization experiment

The next run used the same isolated Ohm release package and unchanged latency harness. The baseline executable was retained before rebuilding. Each pair ran the baseline and optimized executable sequentially. Results below are the median of three per-run percentiles in milliseconds. Every run used the same eight-term sequence. The host remained shared.

- Lookup inspects valid word boundaries before a single interior substring search. All boundary bonuses are positive and interior penalties are monotone in position. Full scans of overlapping occurrences were checked on 49,152 input pairs.
- Fuzzy search detects a unique alignment by comparing the earliest valid anchored subsequence with the rightmost subsequence. Agreement permits direct scoring. Ambiguity runs the original dynamic program.
- A 64-bit byte-pair mask per file rules out impossible contiguous matches. Collisions still require exact comparison. This filter only applies to the contiguous pass, leaving fuzzy candidates available.
- A profile with no usage history returns zero boosts immediately.

| Workload | Items | p50 before | p50 after | p95 before | p95 after | p99 before | p99 after |
|---|---:|---:|---:|---:|---:|---:|---:|
| Apps | 10,000 | 0.438 | 0.155 | 8.451 | 2.865 | 17.916 | 4.307 |
| Files | 10,000 | 0.295 | 0.081 | 2.441 | 1.763 | 5.168 | 4.244 |
| Apps | 100,000 | 8.245 | 5.590 | 47.416 | 34.211 | 413.709 | 57.137 |
| Files | 100,000 | 7.214 | 3.073 | 52.643 | 21.841 | 218.826 | 162.450 |

All 24 measured workloads had the same return-count checksum of 2,240. Search tests separately compare result ordering against fixture expectations. The median p50 fell for both workloads at both sizes. The p99 targets remain unmet and tail timings varied widely between runs. Retest on dedicated hardware before relying on the magnitude of any speedup.
