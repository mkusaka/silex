# Port plan

The compatibility target is the v0.1.3 desktop release, commit
`879c5aacf2e1ba1237c913aee35e36ca29a96b40`. A phase needs evidence for
every exit criterion. A compiled binary, a passing subset or a host API
without the corresponding user flow does not close a phase.

| Phase | Exit criterion | Evidence or remaining work |
|---|---|---|
| P0 | Map reference surface and OS gates | Extracted 111 commands, 24 MCP operations and 188 source test files. All 111 actions activated and drawn in an isolated demo, including disabled side effects. Native outcomes require separate tests. |
| P1 | Build and test on three systems | [Linux, macOS and Windows passed](https://github.com/mkusaka/silex/actions/runs/52705141225). Recheck the current revision. |
| P2 | Replay the reference and compare outputs | 750 full CLI result lists (2,346 rows) and nine offline ranking cases with saved profiles, five synthetic app queries, all 24 MCP input schemas and 223 configuration steps matched. The collection harness also compares 27 CLI and 12 MCP operations. 33 directly rendered scenes exhibit differences. The [collection trace suite](collection-state.md) compares 624 MCP replies over 192 state transitions. See visual.md. |
| P3 | Deterministic state and replaceable services | Shared launcher state and isolated demo. Finish service abstraction. |
| P4 | Native shell and GPU proof on each OS | The desktop and demo PNG use wgpu. Offscreen regression checks use Linux Mesa. The optional WGSL overlay does not execute Metal includes. Native focus and IME checks remain. |
| P5 | Search ordering matches fixed catalogs | All 104 generated queries on 260 isolated Linux desktop entries matched the reference order after correcting scan-order ties. Other platforms remain. |
| P6 | Quick answers including error behavior | The [answer module](answers.md) matched 231 arithmetic and 180 date queries after corrections. Confirm ordered fallbacks with the integrated executable. |
| P7 | Reproduce UI primitives and motion | Offscreen 1500 by 920 renders revealed missing glyphs. The lens and return icon now use geometry. All [49 card fixtures](fixture-matrix.md) are distinct. [Seven motion scenarios](motion.md) run with timing differences. |
| P8 | Summon, select, act, restore focus | Global shortcut and keyboard actions implemented. [X11 focus restoration and layout](https://github.com/mkusaka/silex/actions/runs/52733564654/job/163208899770) passed under Xvfb. Verify focus restoration and IME handling on native desktops. The Hyperkey planner does not activate a system remap. |
| P9 | Settings and reversible migrations | Preferences UI, usage, shortcut, pins and overrides covered by synthetic UI tests. Allowlisted profile migration with optional histories, rollback and finalize exercised on disposable fixtures. All 1,548 setting values across 36 synthetic profiles matched the reference. Check remaining formats. |
| P10 | Clipboard and Paste Deck | Text history, retention, transforms and Paste Deck implemented. Session queues survive view changes and support synthetic image cards. Opt-in monitoring on macOS, Windows and X11. Delayed paste on macOS and Windows. Opt-in rich text, PNG handling and OCR tested with synthetic inputs. Native verification remains. |
| P11 | Productivity and imports | Editors, templates, timers, emoji, agenda, contacts, arithmetic history and import review available. [294 import and editing steps](https://github.com/mkusaka/silex/actions/runs/52733564654/job/163208899770) matched at `5852db6b`. The same Linux job passed its mutation checks. Native agenda and contact imports require explicit requests. Live account checks remain. |
| P12 | Window and desktop control | 29 desktop window commands and six media actions wired to platform adapters. Browser tabs, menus and focus transfer implemented. Real sessions outstanding. |
| P13 | System utilities | Process list, monitor and storage available. Device selectors and a reviewed macOS uninstall flow are wired. Camera decoding covers nine synthetic barcode formats. Hardware tests remain. |
| P14 | Online features | Weather, rates and explicit translation covered by offline tests. AI, GIF and dictionary panels support cancellation. Verify live providers separately. |
| P15 | Command packs | Bundled packs, local and app manifests, reviewed actions and registry. Verify third-party integrations. |
| P16 | WASM host | [Four unchanged guests](https://github.com/mkusaka/silex/actions/runs/52754661732) exercised across seven triggers. The CLI stays offline. The desktop can approve individual HTTPS GET requests, website opens and clipboard transfers. The host now accounts for a 4 MiB response body separately from framing. Streamed GET responses use a bounded channel. Live delivery remains to be checked. Secret injection and unrestricted file access are unavailable. |
| P17 | Rust SDK | Rust guest executed in both hosts. [SDK](plugin-sdk.md) examples cover HTTP response chunks, storage grants and interactive views. The reference SDK workflow confirmed the guest completion log under Xvfb. |
| P18 | Automation | All 24 MCP names, desktop event loop, standard I/O and Unix transport. All 24 input schemas match the pinned executable. Windows AF_UNIX lifecycle passed on an earlier revision. Recheck JSON control, MCP frames and socket shutdown on the same executable. Platform effects require verification. |
| P19 | OS parity | Check the [113 command IDs](platforms.md) across 299 platform entries. Native execution remains separate. |
| P20 | Independent Rust build | Rust application builds without Blood. Recheck after parity. |
| P21 | Differential suite | At `5852db6b` Linux matched all 750 ordered search lists (2,346 rows), 18 application explanations, nine saved-profile cases and all 24 MCP input schemas. Review [remaining visual differences](visual.md) and repeat for later revisions. |
| P22 | Property tests | Generated ranking, history and migration cases. [64 stateful traces with shrinking](profile-properties.md) cover 8,256 transitions. |
| P23 | Fuzzing | [Five targets](https://github.com/mkusaka/silex/actions/runs/52705141242) completed 6,184,007 iterations across history, answers, links, inspector and devices. Regressions cover escaped metadata and loss of precision in JSON decimals. Repeat campaigns after each correction. |
| P24 | Mutation tests | Eight clipboard mutations including anchor controls, nine rank, eleven device filter and seven Hyperkey mapping mutations detected. Broader campaign outstanding. |
| P25 | Formal checks | Nine ranking and five pin movement properties, integer grid partitions and bounded history retention checked in Z3. Seven Hyperkey mapping checks cover row filtering. Seven update transition checks cover receipt association and monotonic release numbers. Other invariants remain unproved. |
| P26 | Privacy review | Verify OS protection, logs, grants and update trust. |
| P27 | Comparative profiling | Compare cold start, idle resources and tail latency on the same hardware. |
| P28 | Optimize search | Candidate storage is bounded by page size. A dense 100,000-row query reduced peak process memory and user CPU time. Tail targets missed. See performance.md. |
| P29 | Optimize rendering | Texture volume and repaint requests measured. All 29 views presented offscreen. Native frame pacing remains. |
| P30 | Optimize runtime | Measure cancellation, allocation, worker wakeups and I/O. |
| P31 | Optimize footprint | Size and fresh CLI peak RSS captured during package smoke. Isolated worker sampling tested. Linux desktop idle measured under Xvfb. See [performance](performance.md). |
| P32 | Package | [Unsigned previews](https://github.com/mkusaka/silex/actions/runs/52707178327) passed on all three systems. Relocated Linux installation, reinstall and profile reset exercised. CI also exercises a mounted macOS disk image, a Windows Inno Setup installer and a private Debian extraction. RPM and AppImage payload checks and isolated launches passed locally. Verify on real systems before signing. |
| P33 | Updates | Pinned OpenSSH signatures, staged rollback and interruption recovery implemented. The isolated CLI rehearsal uses temporary signing keys and checks install, upgrade, rollback and removal. OS installation and publisher signing remain. |
| P34 | Documentation | Per-feature guides and verification instructions available. Test procedures with clean installations. |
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

### Geometry model

The geometry check models the integer span function on each axis, with
one to three cells and a gap of up to 64 points. It requires at least one
available point per cell after subtracting margins and gutters. On the
supported coordinates and sizes all intermediate values are well within
signed 64-bit range. Division uses nonnegative numerators. The model checks
outer edges, balanced cell sizes and every contiguous grouping. It excludes
undersized frames, application minimum sizes, display scaling and native
window-manager behavior.
