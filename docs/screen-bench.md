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
