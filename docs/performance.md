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
