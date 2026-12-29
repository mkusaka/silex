# Port plan

The compatibility target is the v0.1.3 desktop release, commit
`879c5aacf2e1ba1237c913aee35e36ca29a96b40`. A phase needs evidence for
every exit criterion. A compiled binary, a passing subset or a host API
without the corresponding user flow does not close a phase.

| Phase | Exit criterion | Evidence or remaining work |
|---|---|---|
| P0 | Map reference surface and OS gates | Extracted 111 commands, 24 MCP operations and 188 source test files. Map native tests and command handlers next. |
| P1 | Build and test on three systems | CI matrix configured. Verify all three jobs per revision. |
| P2 | Replay the reference and compare outputs | Offline control rows available. Daemon and visual comparisons outstanding. |
| P3 | Deterministic state and replaceable services | Shared launcher state and isolated demo. Finish service abstraction. |
| P4 | Native shell and GPU proof on each OS | Test adapters, focus and IME on real desktops. |
| P5 | Search ordering matches fixed catalogs | Field scoring, aliases, file roots and usage. Full ranked corpus comparison pending. |
| P6 | Quick answers including error behavior | Arithmetic, color, units and time. Expand differential coverage. |
| P7 | Reproduce UI primitives and motion | egui and wgpu prototype. Layout, typography and seven motion scenarios need comparison. |
| P8 | Summon, select, act, restore focus | Keyboard panel and actions. Global hotkeys and focus restoration outstanding. |
| P9 | Settings and reversible migrations | Usage and overrides. Require settings UI and lossless migration tests. |
| P10 | Clipboard and Paste Deck | Text history CLI. Native monitoring, rich formats, OCR and paste-back outstanding. |
| P11 | Productivity and imports | Snippet and Quicklink readers. Finish templates, timers, emoji catalog and imports. |
| P12 | Window and desktop control | Implement platform-specific window layouts, tabs and menus. |
| P13 | System utilities | Monitor, devices, storage and uninstall with confirmation. |
| P14 | Online features | Verify service-specific permission, cancellation and offline behavior. |
| P15 | Command packs | Local manifests and URL actions. Complete remaining actions and registry. |
| P16 | WASM host | Run four unchanged guests with the documented limits and grants. |
| P17 | Rust SDK | Load a Rust guest in both launchers. |
| P18 | Automation | Control CLI, MCP subset and Unix transport. Complete protocol and platform coverage. |
| P19 | OS parity | Track each command against the platform matrix. |
| P20 | Independent Rust build | Rust application builds without Blood. Recheck after parity. |
| P21 | Differential suite | Reject unexplained differences across the complete inventory. |
| P22 | Property tests | Generate and shrink state transitions, history and parser inputs. |
| P23 | Fuzzing | Exercise external input formats under bounded resources. |
| P24 | Mutation tests | Establish baseline and eliminate surviving critical mutants. |
| P25 | Formal checks | Prove ordering, bounds, privacy and permission invariants within documented models. |
| P26 | Privacy review | Verify OS protection, logs, grants and update trust. |
| P27 | Comparative profiling | Compare cold start, idle resources and tail latency on the same hardware. |
| P28 | Optimize search | Measure indexing, top-k and incremental search against the oracle. |
| P29 | Optimize rendering | Measure invalidation, frame pacing and GPU upload volume. |
| P30 | Optimize runtime | Measure cancellation, allocation, worker wakeups and I/O. |
| P31 | Optimize footprint | Track release size and resident memory across systems. |
| P32 | Package | Smoke test native installers and archives. |
| P33 | Updates | Test signed updates, interruption and recovery. |
| P34 | Documentation | Validate migration, SDK and support procedures. |
| P35 | Release | Require passed compatibility gates, real-device checks and signed artifacts. |

## Decisions

Keep the Rust application free of unsafe blocks. Separate catalog construction
from scoring so tests can use an in-memory demo without scanning a user's home.
Never run a manifest when inspecting it. Keep clipboard capture opt-in.
Use a separate profile by default. Use only disposable copies for migration tests.

The first renderer uses egui on wgpu. This lets the same panel run in a
display-free input test before committing to a custom GPU pipeline. Explicit
wgpu backend features are needed when eframe defaults are disabled. Measure
cold startup and frame time before keeping this backend permanently.

On the Linux development host, the release binary matched the upstream asset
SHA-256. The initial GPU probe failed. Mesa software Vulkan resolved adapter
selection, but the environment rejects Unix socket creation. Use offline
control for differential cases and run socket lifecycle testing on CI.
