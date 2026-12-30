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

## Fresh CLI processes

On Linux, compare two existing executables from the repository root.
Use release builds for performance decisions.

```sh
python3 tools/compare_latency.py "$SILEX_REFERENCE" target/release/silex --samples 100 --warmups 2
```

Each invocation gets a fresh temporary directory, an empty profile, and
eight synthetic XDG application entries. The command is
`ctl search "20% off 150"`. Both processes must report a successful
calculator row with title and copy text equal to `120`. Any failed run
aborts the comparison. The upstream executable tried to start a GUI when
`--demo` preceded `ctl`, so isolation uses temporary homes for both binaries.

Elapsed wall time includes spawning the process, initialization, query
execution, output capture and exit. Fixture creation, JSON validation and
cleanup are outside the timer. Each pair runs sequentially, reversing order
every pair. Warm-ups are discarded. Every measured process starts fresh
but the OS page cache may be warm. The median averages the middle two
samples for even counts. The p95 and p99 use nearest ranks.

### Shared Linux x86-64 host

The reference was the pinned Switchblade 0.1.3 Linux release. The candidate
was a local Silex 0.1.0 headless debug build. A first attempt at 20 measured
pairs aborted when one reference process exceeded 30 seconds. No values
from that attempt are included. The reruns used a 90-second timeout.

| Binary | Warm-ups | Samples | Median (ms) | p95 (ms) | p99 (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Switchblade release | 1 | 6 | 267.765 | 753.823 | 753.823 |
| Silex debug | 1 | 6 | 318.671 | 577.564 | 577.564 |
| Switchblade release | 2 | 20 | 11.483 | 161.999 | 366.444 |
| Silex debug | 2 | 20 | 16.437 | 101.550 | 143.104 |

Both small runs returned the expected answer on every invocation. At six
samples the p95 and p99 both equal the maximum. At twenty samples the p95
is the second-slowest observation and the p99 is still the maximum.
Concurrent work and scheduler delay varied substantially between runs.
The build profiles also differ. These samples exercise the harness and
cannot establish a performance advantage or reliable tail latency.

A separate application-name probe found the synthetic application in the
Silex CLI results, while the reference CLI returned dictionary and search
suggestions. Identical fixture inputs therefore do not establish identical
catalog loading. This measurement is limited to a single calculator query.
It does not measure indexed application search or time to an interactive UI.


## Fresh demo process footprint

Use a trusted native build on Linux, macOS or Windows with CPython 3.11 or
later. The default binary is the release executable for the current OS.
The probe also runs on the installed payload during native archive checks.

```sh
python3 tools/footprint.py --samples 30
python3 tools/footprint.py --binary target/debug/silex --samples 10
```

Each sample starts a new process in an empty temporary home with a synthetic
catalog. The timer includes process launch, `--demo ctl search "20% off 150"`,
output capture and exit. Every response must contain a calculator result of
`120`, and the demo home must remain empty. The first sample is included in
the median and nearest-rank p95. No warm-up or OS page cache flush occurs.
A fresh process measures a different workload from an interactive GUI startup
or an indexed live-profile search.

A separate validated invocation measures process memory. The JSON report
uses bytes for binary size and peak resident memory. Linux GNU time reports
KiB, which the probe multiplies by 1,024. macOS time reports bytes. Windows
uses the peak working set from the CPython child handle. On Linux without
GNU time, the probe uses `wait4` and includes a separate `/bin/true` baseline
because the child may inherit a Python-sized peak at process creation.
Avoid comparing readings near this floor. Never subtract the baseline from
the reported peak. Compare like build profiles and memory sources on the same
host. The three timing samples in archive checks exercise the probe and are
too few for tail-latency decisions.

One shared Linux x86-64 run used a local Ohm desktop debug executable of
108,549,960 bytes. Ten fresh demo requests took 204.315 ms on the first
invocation, 51.052 ms at the median and 228.980 ms at p95. The separate
`wait4` reading was 17,244,160 bytes with a 12,845,056-byte baseline.
This records a working measurement path under concurrent load. Release
budgets still require native release builds on idle hardware.

## Opening an unused catalog

The first_page benchmark in tests/latency.rs compares an empty query with
a fresh profile against the full ranking path forced by a pin outside the
catalog. Both paths must return positions 0 through 9 in order. Only the
first ten visible positions are needed when no global usage or pins exist.
Aliases do not affect an empty query. Scoped and hidden rows are filtered
before taking that prefix. Recorded use or pins still require full ranking.

A shared Linux Ohm release run with mold gave these nearest ranks over
256 timed samples per case after 16 warm-ups. Values are **nanoseconds**.

| Items | Path | p50 | p95 | p99 |
|---:|---|---:|---:|---:|
| 10,000 | Full | 135110 | 12524276 | 43632570 |
| 10,000 | Default | 211 | 231 | 250 |
| 100,000 | Full | 10469331 | 74259960 | 124299834 |
| 100,000 | Default | 161 | 201 | 260 |

These figures only measure position selection on warm data. The control
has one extra pin comparison per item, and concurrent compilation makes
tail measurements noisy. They imply no improvement for nonempty queries.
The Z3 model checks monotonicity of the saturated tie field over 64-bit
positions. The differential test checks ordinary filtering and the switch
back to full ranking after use. Neither proves the entire search pipeline.

## Offscreen preparation

Set SILEX_CAPTURE_STATS=1 when running a demo capture with
`--headless-ticks 120`. The renderer emits a JSON line on stderr. Setup
includes device creation and panel initialization. Preparation includes
layout and texture updates. Its median and p95 exclude the final pass,
which also tessellates. Only the last frame is submitted. Draw and readback
include device synchronization and CPU row unpacking, followed by separate
PNG encoding and file writing. Texture bytes count logical RGBA changes,
and immediate repaints count zero-delay viewport requests. This is a
synthetic timeline and cannot measure interactive frame rate.

A 120-tick root demo on the shared Linux development host used 262,144
logical texture bytes and requested 15 immediate repaints. Median CPU
preparation was 700 µs, p95 was 1,377 µs and final preparation took 867 µs.
Setup took 569 ms, draw plus readback 115 ms and writing a PNG 1,999 ms.
This debug build used software Vulkan. These values cannot predict native
GPU latency. Intermediate passes now skip tessellation while retaining all
texture changes, and released textures are reclaimed before the next pass.

## Idle desktop and worker sampling

On Linux, use a trusted desktop build, procfs, Xvfb, xwininfo and a working
Vulkan driver. The Ubuntu package names for the display tools and Mesa
software renderer are `xvfb`, `x11-utils` and `mesa-vulkan-drivers`.
The probe starts a new 1280 × 800 virtual display with a temporary authority
file and TCP disabled. It never attaches to the user's display. It selects
the installed Mesa software Vulkan manifest when available unless driver
selection is already explicit. Compare runs with the same renderer, build
profile and host load.

```sh
python3 -B tools/idle_smoke.py
python3 -B tools/idle.py target/release/silex --seconds 10 --settle 3
python3 -B tools/idle.py target/release/silex --mcp --seconds 10 --settle 3
```

The default workload opens the root panel in demo mode. It waits for a
mapped window, allows startup work to settle, samples the launcher process
four times per second, then checks that the window is still mapped at the
same size. The X server and sampling process are excluded. The separate
`--mcp` workload starts a demo stdio server with no X server, checks a ping
before and after sampling and verifies clean shutdown on EOF. Both use a
temporary home, suppress hotkeys, check that no launcher profile was created
and reap the processes they started. Sampling accepts 1–60 seconds and
settling accepts 0–30 seconds. The startup limits are 15 seconds for the
display and 45 seconds for the mapped window.

The `silex.idle.v1` JSON report includes the measured duration and scheduler
tick frequency. CPU time sums user and system ticks across launcher threads.
One fully busy core is 100%. Zero ticks means no change at this resolution.
RSS uses Linux VmRSS at the sample times. Its maximum can miss short peaks
and includes shared resident pages. The report counts context switches on
the main thread only. Storage byte counters come from procfs I/O accounting
and can be null if access is restricted. They exclude reads served entirely
by the page cache. These metrics do not measure compositor cost, exact wakeup
counts, GPU memory or allocator activity.

A Linux x86-64 Ohm debug run of the 111,760,448-byte build measured the
**stdio MCP worker** for 5.004 seconds after two seconds settling. Across
21 readings, median and maximum RSS were both 17,559,552 bytes. The worker
used one thread, with zero additional 100 Hz CPU ticks, main-thread context
switches and storage bytes. The local executor lacked Xvfb and disallowed
the local socket required by a virtual X server. The Linux CI measurement below covers the desktop. The standalone smoke tests
cover procfs parsing, virtual display setup, mapped-window validation,
invalid budgets and child cleanup using synthetic inputs.


### Desktop idle under Xvfb

[Linux CI on fae4d93](https://github.com/mkusaka/silex/actions/runs/52701369410/job/163101355923)
started the 750 × 460 demo root using the standard Cargo debug build and
Mesa software rendering. After two seconds of settling, 13 samples over
3.0004 seconds recorded median and peak RSS of 145,829,888 bytes, ten
threads at peak, no RSS growth and no additional storage bytes. CPU usage
remained below the 100 Hz counter resolution. The launcher main thread
recorded no additional context switches. This short run excludes the X
server and says little about idle power on a laptop or a physical GPU.

### Fresh release processes on Linux

[Package run 52702933082](https://github.com/mkusaka/silex/actions/runs/52702933082/job/163106463648)
compared Switchblade v0.1.3 and Silex `4fb1bf9` on the same Linux x86-64
runner. Each fresh process saw eight synthetic applications and evaluated
`20% off 150`. Two warm-ups preceded 100 measured processes per binary.
The RSS numbers come from a separate single invocation per binary.

| Binary | Median ms | p95 ms | p99 ms | Peak RSS KiB |
|---|---:|---:|---:|---:|
| Switchblade | 2.226 | 2.414 | 2.765 | 14,040 |
| Silex | 1.380 | 1.455 | 1.566 | 8,224 |

The comparison measures a short-lived CLI with a warm OS page cache.
It does not cover application discovery on a real profile, interactive
typing or time to the first visible window.

The idle probe also reports `first_mapped_ms` for the desktop and
`first_ping_ms` for the MCP worker. Timing starts immediately before
creating the child, after virtual display setup. The window probe polls
with xwininfo and a 10 ms pause between unsuccessful attempts. The result
includes scheduling and probe overhead and measures visibility to X11,
not the presentation time of the first GPU frame.

## Large catalog stress run

With `SILEX_BENCH_LARGE=1`, the Linux release test built with Ohm and
mold completed all nine workloads, returning checksum 2,240 each time.
This sample ran alongside compilation. Percentiles are wall-clock
milliseconds, including scheduler delays.

| Rows | Search | p50 | p95 | p99 |
| ---: | --- | ---: | ---: | ---: |
| 100,000 | Applications | 2.038 | 14.745 | 32.917 |
| 100,000 | Launcher catalog | 1.097 | 3.934 | 23.823 |
| 100,000 | Files | 1.266 | 17.408 | 132.114 |
| 1,000,000 | Applications | 37.762 | 158.770 | 487.159 |
| 1,000,000 | Launcher catalog | 19.716 | 110.486 | 286.665 |
| 1,000,000 | Files | 30.881 | 155.306 | 436.348 |

The first launcher query including filter construction took 2.742 ms
and 67.688 ms respectively. In a preceding run without the million-row
workload the 100,000-row launcher p50 was 0.993 ms and p99 was 9.747 ms.
Both runs missed the 5 ms tail target. The checksum checks the number
of returned results. Separate ordered-list tests cover ranking.

### Bounded search pages

The original implementation held every matching rank and index until the
final selection. The new heap retains at most the requested result count.
Its largest tuple is the worst current row, including the original position
for saturated ties. A separate total drives the fallback file search.
A synthetic comparison with 1,234 catalog entries, 331 queries, four
limits, two profiles and three search modes produced 7,944 identical output
lines. The unit suite compares prefixes of a full sort through 70,000 rows.

Run the ignored release test `dense_page` separately to measure 64 requests
for ten results when all 100,000 titles match. In two Linux pairs with the
second order reversed, process user CPU time and peak RSS were:

| Implementation | First run | Second run |
|---|---:|---:|
| Full vector | 0.887 s / 22,168 KiB | 0.820 s / 22,032 KiB |
| Bounded heap | 0.490 s / 20,500 KiB | 0.389 s / 20,620 KiB |

This uses the isolated optimized search package with Ohm and mold and
includes initialization. On the mixed 10k and 100k workload the two baseline
runs used 3.856 and 3.950 user CPU seconds, compared with 2.409 and 2.654
for the new implementation. The 100k launcher medians spanned 1.44–1.46 ms
before and 1.16–1.48 ms after. Shared-host tail timings varied widely with
concurrent builds. We kept the change for the candidate memory bound and
dense workload results. The 5 ms p99 target remains open.

### Metadata-aware rejection masks

The previous catalog snapshot used two all-ones masks for any entry with
a keyword or alternative title. Such entries always reached scoring.
The new snapshot ORs the field masks and byte-pair masks during construction.
An accepted field contributes all its required bits to the union. Combining
unrelated fields can admit extra candidates, so ranking still verifies each
term against an individual field. File paths keep their separate fallback
and a matching alias prefix still disables the cached filter.

The regression case builds 2,100 metadata-bearing entries. It compares
cached pages against the uncached index across 17 queries including mixed
fields, non-ASCII tokens, transpositions and alias prefixes. Every snapshot
entry now lacks the bit for the absent character z. This is a candidate
rejection check. It does not establish the latency target.
