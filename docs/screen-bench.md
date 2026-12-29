# Launcher benchmarks

Use a release build and record the build revision, host platform, graphics backend and power mode alongside measurements. Run the same binary several times on an idle machine. These commands use in-memory demo launchers. No existing launcher profile, clipboard, file catalog, camera, audio or Bluetooth device is required.

| Command | Workload |
| --- | --- |
| `silex --bench` | Fourteen root queries, offline answers and the root frame pipeline in a readable report |
| `silex --bench-summon` | Empty search on 40,000 synthetic files with 1,000 usage entries and 16 pins |
| `silex --bench-json` | Combined synthetic report using `switchblade.bench.v1` |
| `silex --bench-screens` | Interactive workloads across 29 isolated demo views |
| `silex --bench-screens-json` | The same view results using `switchblade.screens.v1` |

## Root

The root fixture cycles through eight filenames and extensions. Each query contributes its median of 15 runs to the 14-query sum. Summon uses 31 runs and times only CPU row generation. The readable benchmark uses the synthetic catalog too, which keeps real filenames out of shared logs. The three microbenchmarks average 1,000 answer or emoji searches. On desktop builds the frame section warms up eight times, measures 500 encodes each for idle, arrow movement and a highlighted `sa` search, and takes the median of 100 offscreen submissions. Missing desktop or rendering support leaves the corresponding metrics at zero.

## Screens

Each view starts with a fresh egui context. The benchmark runs the production panel with raw keyboard and pointer events at 750 × 460 logical points and 2× output scale. The uninstall view has a dedicated preview with disabled synthetic rows. It cannot create an uninstall plan. The camera, speed test and device views use their demo paths.

* `enter_us` covers selecting the mode and refreshing its data. Overlays are initialized by the first draw.
* `cold_encode_us` covers the first CPU frame. Four warm-up frames precede the average of 120 encodes in `warm_encode_ns`.
* `filter_us` measures nine text-input frames, clearing the field between samples. Before timing, the harness advances focus to a text editor. A missing reference query or a view with no reachable text editor gives zero.
* Arrow and scroll results use 15 alternating inputs each. Weather receives horizontal arrows. Action timing includes only successful opens of the launcher action menu in 11 attempts.
* `present_offscreen_us` includes encoding, tessellation, upload, rendering and completion of the offscreen GPU submission. It takes the median of 15 frames. This excludes window creation, compositor work and physical display latency. If the capture feature or adapter is unavailable, `present_backend` is `none` and present timings are zero.
* Weather timings cover tessellation and any texture upload of the initial frame and the eighth presentation frame. Silex has no separate native weather mesh synchronization stage.
* The additional typing test measures four successive searches from `s` through `safr` over 40,000 synthetic files. The clipboard test filters 500 generated notes. Their medians use nine and eleven runs respectively.

The names, units and workloads follow Switchblade 0.1.3. The Rust implementation measures edits and input through egui frames. Compare results across equivalent Silex builds and adapters. The upstream host has different text shaping, input and presentation boundaries.

### Faster checks with a software renderer

Use `silex --bench-screens-json --bench-quick` for a smaller run. It still visits all 29 views and uses the same 40,000-file and 500-note workloads. It renders at 750 × 460 pixels, warms up twice, averages eight CPU frames and uses three samples for each interaction and presentation median. The weather synchronization sample is taken on the second presentation. This reduces the number of offscreen submissions from 464 to 116 on a renderer with a working adapter. Quick reports carry `"quick": true`. Keep quick and full results in separate time series.

Set `SILEX_BENCH_TRACE=1` to print elapsed milliseconds by view on standard error. This includes context setup and input preparation. Standard output still contains a single JSON object when using the JSON flag.

### First integrated full run

The Linux debug binary rendered all 29 distinct views with software Vulkan
at 1500 × 920. Each returned a nonzero presentation time. The median across
the per-view presentation medians was 117,849 µs. The maximum was 212,230 µs.
The median warm encoding duration across views was 3,875,125 ns and the
median cold encoding time was 129,069 µs. The 40,000-file four-query sample
took 47,349 µs. Filtering the 500-item clipboard took 441 µs. These figures
include shared-host contention during a second capture workload. They are
a functional measurement of the benchmark, not a release performance claim.

### Exercising the same fields manually

Open `silex --demo --mode weather` and type a prefix of San Francisco, Tokyo, London or Sydney. The additional cities use a fixed temperature offset from the sample day. Left and right select a forecast hour when the input is empty. In `--mode dictionary`, type `ephemeral`, `brief` or `permanent` to inspect matches against the sample entry. In `--mode translate`, try `hello`, `good morning` or `thank you`. The Spanish sample has a small phrase table and indicates when an entry is missing. These editors use local data and never submit a query to an online provider.
