# Verification record

The headless suite exercises launcher state, clipboard round trips, command packs,
answer fixtures, profile edits, imports and system snapshots. The binary tests
drive egui with synthetic input and exercise the actual executable with isolated
profiles. Unix socket lifecycle tests run explicitly on supported CI hosts.

## Ranking

Run `python3 proofs/rank.py` with z3-solver 5.5.0.0. The script rejects changes
to the Rust packing expression until its translation has been reviewed.
For arbitrary inputs with Rust's original bit widths, three queries returned
unsatisfiable for the negation of these properties:

1. All five normalized fields can be extracted unchanged.
2. Unsigned key comparison agrees with lexicographic field ordering.
3. Keys coincide exactly when normalized tuples agree.

The model includes masking and saturation. Distinct raw inputs may normalize
to the same tuple. The checks cover this hand-translated expression only.
The executable search tests also enumerate small domains, compare optimized
and direct paths, and check transitivity on generated triples.

## Live comparisons

Use the pinned release and a disposable profile. On Linux the following
commands compare structured output and ordering, then run guest fixtures
compiled from the corresponding source tag.

```sh
cargo build --locked --no-default-features
python3 tools/differential.py "$SILEX_REFERENCE" target/debug/silex
python3 tools/profile_differential.py "$SILEX_REFERENCE" target/debug/silex
cargo test --locked --no-default-features live_upstream_application_order -- --ignored
cargo test --locked --no-default-features --test catalog -- --ignored
cargo test --locked --no-default-features --lib plugin::tests::upstream_samples -- --ignored
```

Set `SILEX_REFERENCE` to the binary and `SILEX_PLUGIN_FIXTURES` to the upstream
plugins directory. The expanded CLI comparison matched 750 ordered result lists containing 2,346 rows. The same snapshot matched all 24 MCP tool input
schemas, 27 CLI collection operations, 12 MCP collection operations and
223 typed configuration steps across 43 settings. Migration and rollback
exercised 36 synthetic profiles, with 1,548 matching setting values. The
ranking checks matched five queries against seven synthetic applications and 104 queries against 260 Linux desktop entries.
The guest suite treats permission-denied states as offline outcomes, so
it does not establish parity of the network-backed features.

## Desktop regression checks

Run these from the repository root after building the default binary.

```sh
python3 tools/visual_smoke.py --binary target/debug/silex
python3 tools/coverage.py --check
python3 tools/suites.py --check
python3 proofs/geometry.py
python3 proofs/retention.py
python3 tools/mutation.py
```

Software Vulkan rendered 54 distinct images at 1500 by 920. The suite
includes 36 baseline views and 18 launch flag variants. An initial run
caught the QR fixture silently rendering the idle camera. Applying the
parsed options to the in-memory profile before the first frame fixed it.
The isolated MCP harness invoked all 24 tools in five sessions. The
platform matrix test checked the review gate for every one of the 65
registered native, window and media actions without running them.
The checker rejects invalid PNG structure, missing data, implausibly
flat outputs and unintended identical screens. It checks that the demo
did not create a profile. These are structural checks. They cannot determine
whether text is legible or the design matches the upstream renderer.

The [command matrix](coverage.md) measures registration. The [suite
inventory](suites.md) maps test topics. See [retention](retention.md) and
[mutation results](mutation.md) for the bounds of the additional checks.

## Two-way extension checks

The [reference SDK run](https://github.com/mkusaka/silex/actions/runs/52577157412)
built a Rust guest, installed it into the pinned upstream program, launched
that program in a virtual X display and required a completion message from
the guest. The [reference plugin run](https://github.com/mkusaka/silex/actions/runs/52577157457)
checked upstream guests in Silex. These tests exercise distinct directions
of interoperation. They do not cover all host capabilities or every event.

## Demo navigation

```sh
silex --demo --headless-render frame.png --headless-query '20% off 150'
silex --demo --headless-render choices.png --headless-downs 2 --headless-actions
silex --demo --headless-mode camera --headless-render camera.png
silex --demo --dev-session example set root Notes 5 0
silex --demo --dev-session example inspect
```

Use an isolated writable profile for named development sessions. Standard
demo runs use an in-memory catalog. The headless renderer supports selection,
pinning and bounded ticks. It does not implement all upstream card fixtures.
See [visual comparison](visual.md) for measured differences.

## Pin movement

Run `python3 proofs/pins.py`. For any nonempty list of unique keys and
valid source and destination positions, Z3 checked that a move puts the
source at the destination, stays in range, preserves distinct positions
and the relative order of all survivors, and has an inverse that restores
every original position. The proof uses mathematical integers for positions
and checks Rust source fragments for drift. It assumes a single removal
and insertion. It does not prove filesystem atomicity. The integration
test in `tests/pin_drag.rs` separately checks successful persisted moves,
unknown keys and an injected write failure.

## Parser campaigns

The [extended run](https://github.com/mkusaka/silex/actions/runs/52590929190)
on revision `4223466` completed these 61-second libFuzzer runs.

| Target | Executions |
|---|---:|
| History | 571,635 |
| Answers | 834,440 |
| Links | 974,818 |
| Inspector | 1,485,175 |

Previous runs exposed escaped history metadata exceeding the decoded
field budget and a one-ULP JSON number change after formatting. Repeat
the seed tests with the fuzz manifest. The inspector case uses 109
integer digits and 77 fractional digits. The JSON parser now enables
the float round-trip feature. A time-limited campaign covers only
the generated inputs.

## Update replay and receipt association

Run `python3 proofs/updates.py` with the same Z3 package as the ranking
proof. Each case first checks that its premises have a witness. Starting
from an empty profile, the inductive step considers any valid committed
state in one channel and target. A signed manifest can advance the maximum
sequence. A direct stage, rollback, recovery or rejected operation preserves
it. Consequently an earlier sequence cannot become eligible again after
any finite combination of these transitions. A required release can bypass
a rollout limit while the sequence check still applies.

The model treats receipts as opaque identifiers with fixed artifact and
sequence fields for the chosen stream. Both slots must retain matching
receipts when present. Direct staging clears the new candidate's receipt.
As negative controls, changing restoration to keep the discarded candidate's
receipt or to reset the maximum to the backup sequence each failed the
inductive step.

Source checks cover selected Rust expressions and call sites. They require
review when those fragments change. This proves properties of the model.
It assumes valid input checks, exclusive access, atomic state publication
and faithful persistence. It excludes arbitrary edits or deletion of a
profile, alternate streams, signature algorithms, archive contents and
installation. The Rust test `signed_profile_rechecks_artifact_and_backup`
exercises actual signed and direct rotations, damaged metadata and recovery.
On Linux, `python3 tools/update_smoke.py --binary SILEX_BINARY` also exercises
two signed stages and restoration across processes in a disposable profile.

### Linux integration run

The build for `f25a770d` passed 600 tests across all targets with Ohm and
mold. The differential runner additionally matched nine read-only searches
on saved profiles and 18 ordered application lists with 114 ranking receipts.
For randomly generated answers, the comparison validates format and equality
between the displayed and copied values before replacing both with a marker.
Neither the generated text nor a profile is saved in test reports.

The same binary passed the five-session MCP rehearsal, signed update and
rollback rehearsal, command inventory and all 24 migration fixtures. These
results exclude tests explicitly marked ignored. The socket test runs in
Linux CI. The signed update test uses an ephemeral key.

### Hyperkey planning

Run `python3 proofs/hyperkey.py` with the same Z3 installation. The model
uses arbitrary 64-bit source and destination usages and one of the three
physical selections. It checks that verified rows survive recovery, legacy
recovery preserves foreign sources and ordinary destinations, and the
application filter removes only the selected source before appending its
replacement. Repeating the transformation preserves the same original
rows and replaces the previous append. The source check guards the
translated filter and append expressions. Input parsing, encoding, error
handling, row order and OS behavior are outside the solver model.
Seven targeted mutations of the Rust implementation were detected by
`tools/device_mutation.py`, including reordering and loss of undo data.

### Bounded candidate selection

The rank script checks four additional properties for a full result page.
Given the worst retained tuple and an arbitrary earlier rejection, it
checks both outcomes of comparing a new arrival with that worst tuple.
It covers equal packed ranks with different unsigned source positions.
The model assumes Rust's heap maintains its maximum and that the partial
page stores every arrival. It does not verify allocator behavior, the heap
implementation or the quality of a score. Generated tests compare sorted
prefixes against a full vector sort, including empty pages and repeated
keys.

### Configuration error paths

The Linux differential suite runs 223 configuration requests. It compares
exit status and parsed JSON for each request and reads back the profile
after rejected edits. The first expansion found 38 differences in 164 new
cases, including enum choices, shortcut errors and the order of array
validation. A local harness combining the control parser and settings
registry matched all 223 requests against v0.1.3. The harness bypasses
top-level argument handling. The workflow reruns these cases against the
built launcher. All profiles use disposable directories and synthetic values.

### Integrated Linux replay at 432d6946

The desktop build used the Ohm compiler with warnings denied and mold.
The library passed 418 ordinary tests. Separate invocations of the ignored
tests passed the pinned launcher ranking comparison, the synthetic FFmpeg
clip, and all four original Wasm guests. The X11 round trip still requires
an isolated display. This run does not exercise a signed package.

The complete executable passed 294 import steps against v0.1.3. The 80
format and limit probes also check that source bytes and collections stay
unchanged. Accepted operations covered 155 steps, rejection 34, subsequent
CLI and MCP edits 13, and Unicode keyword handling 12.

The earlier 2ae8b601 executable produced 54 distinct overview captures and
49 distinct card scenes. The card run had no baseline duplicates or
capture errors. These probes detect empty screens and accidental reuse
of views. They do not imply that Silex pixels match Switchblade pixels.
Repeat them after changes to typography, the launcher catalog or rendering.

### Linux runner replay at 5852db6b

The [Linux job](https://github.com/mkusaka/silex/actions/runs/52733564654/job/163208899770)
passed the default desktop suite (420 library tests and 370 binary tests),
the CLI-only configuration and separate integration suites. The runner
also exercised the Unix daemon lifecycle and both X11 round trips. The
reference comparisons covered 750 ordered result lists, 114 receipts
across 18 explanations, nine saved-profile cases, 24 tool input schemas,
223 settings operations, 36 profile migrations and the 294 import steps
above. The mutation and packaging steps completed in the same job.

This result is specific to the Linux job. Windows on this revision
passed the native shortcut conflict regression but failed on the checkout
line endings of the glass preset fixture. The LF attribute at `2cb00e8a`
preserves the source bytes under Git's automatic CRLF conversion. Further
desktop, CLI and accessibility changes need a new integrated run.

### Extended comparisons

These measurements come from different builds. They cannot be combined
into a release pass for the current branch.

| Scope | Observation | Remaining check |
|---|---|---|
| CLI without desktop at `7d7cf74` | 895 ordered result lists and 2,513 rows matched the pinned host. All 223 configuration steps and 24 MCP input schemas matched. | Repeat with the new arithmetic and calendar queries and raw control and MCP drivers. |
| Seven CLI integration binaries | After correcting the missing `--app` value assertion, 49 tests passed. Both executables returned status 2, an empty stdout and a diagnostic on stderr. | The ignored daemon lifecycle requires a host with local sockets. |
| Answer module | 231 arithmetic and 180 calendar cases matched. The separate 24 calendar cases passed too. | Verify list order and fallback behavior through the full CLI. |
| Reference rendering | 33 distinct frames passed the updated capture conditions. | Compare the current Silex renderer with the same event timings. |
| Guest transport | The isolated codec preserved a 4 MiB response and rejected one additional byte. | Exercise the complete guest and host paths together. |

The Rust CLI library, executable and binary test source at `ffa2509d`
passed an Ohm metadata check with warnings denied. This check does not
link the executable or exercise the desktop, guest network or native APIs.

### Follow-up platform and guest checks

| Revision | Evidence | Scope |
|---|---|---|
| `5852db6b` | [macOS](https://github.com/mkusaka/silex/actions/runs/52733564654/job/163208900057) passed 407 library and 368 binary tests in the default configuration, plus integrations, the CLI build and the separate socket check. | No physical device input. |
| `c35e3e10` | [Windows](https://github.com/mkusaka/silex/actions/runs/52747669635/job/163256406464) passed 419 library and 430 binary tests, the 14 CLI control cases, the other integration suites and the CLI-only build. | Includes the missing Quicklink app argument regression. |
| `3fae9a34` | [Reference plugins](https://github.com/mkusaka/silex/actions/runs/52754661732/job/163280052117) passed the host integration test with four unchanged upstream guests. | Separate from the Rust SDK examples and their desktop input checks. |

These jobs cover different revisions. None establishes a three-platform
result for a later commit. An isolated Ohm search build passed all 25
tests, including the opt-in reference run. The separate explanation
comparison checked 126 application receipts across 25 queries. The
standalone navigation tests covered primary action selection and bounded
movement without opening a desktop.

### Window, editor and guest follow-up

An earlier [macOS job](https://github.com/mkusaka/silex/actions/runs/52760250193/job/163298893852)
passed 453 library tests and 496 desktop tests. Two desktop cases failed.
The editor passed a bare newline as a text event. The multiline control
ignored it. Tab also scheduled a second focus change before the editor
could handle traversal. The layout review allowed Return to dismiss the
pending review. These results precede the fixes below.

| Scope | Result | Limit |
| --- | --- | --- |
| Template editor through `df8896d7` | All three focused tests passed in an isolated egui runner, including consecutive Tab presses and modified Return in Unicode text. | OS settings in an egui context do not exercise a hardware keyboard or native IME. |
| Paste Deck | 40 focused tests passed, including image preview, typed queues, rich clipboard transfers and cancellation. | Native adapter calls were disabled. External OCR and the separate color parser were excluded. |
| Window review at `107f6ded` | All 53 tests in the isolated window and browser runner passed, including Pair review on Return, modified Return and a later summon. | This used the layout correction and predates link-specific changes. The [older Linux job](https://github.com/mkusaka/silex/actions/runs/52761882382/job/163304432161) passed 466 library and 500 desktop tests but failed the Pair regression before the fix. |
| Rust timer guest at `bbe00aec` | 17 SDK unit tests and 30 standalone host tests passed with compiled guests and pinned upstream fixtures. | This predates the no-init adapter and subsequent suspension and paste receipt changes. |
| Desktop contacts | The original run passed 24 of 25 tests. The updated isolated agenda and contacts runner passed 29 of 29 including the cursor and search-focus regression. | The isolated runner includes the focus fix at `797e2b21` and predates deep-link filter changes. The JavaScript mock accepted one matching card and rejected duplicate and changed records. |
| Search at `5c421bb5` | All 26 standalone search tests passed, including the pinned application order, randomized file comparisons, bounded-page equivalence and UTF-8 title masks. | The small runner compiles the ranking modules without the Launcher, receipt builder or desktop. It predates the root alias editor. |
| Link filter regression checks | The updated isolated contacts and agenda tests passed 30 of 30. The separate layout and browser harness passed 50 with four filtered out. | This checks navigation and filter state without native contacts or a foreground browser. |
| [Windows archive at `d8673f4b`](https://github.com/mkusaka/silex/actions/runs/52784168847/job/163380474997) | Release build, setup and uninstall passed on Windows after the CPU icon type correction. | Other platforms and newer changes need separate verification. |
| Focus and editing | The isolated Deck and editor runner passed 67 tests, including Unicode caret restoration and deferred paste receipts. A standalone F18 test checked key ordering and modifier handling. | Ten Deck and editor cases were filtered out. No global keyboard remap was exercised. |
| SDK at `18667fd2` | 31 SDK tests and 35 host and widget checks passed. Invalid and empty requests required no entropy. | This is a protocol check with test inputs. |
| SDK at `2337d369` | 28 SDK tests passed with Clippy warnings denied. The earlier HTTP change at `96729c76` passed 33 host checks and a widget-label check, including buffered and streaming guest requests. | Mock requests and previews do not verify OS clipboard delivery or real network access. |
| Link policy at `10d8ac68` | Seven parser tests passed, including all 113 action IDs across 33 open, 31 stage, 46 run and three denied entries. | The 46 run entries require a separate local command. Parser coverage does not imply a native action succeeded. |
| [macOS regression run](https://github.com/mkusaka/silex/actions/runs/52763769627) | 454 library and 503 binary cases passed. One contact search test failed after moving down a row. | Predates the focus fix at `797e2b21`. The subsequent isolated run is listed above. Repeat the integrated workflow on the corrected revision. |
| Login helper at `dd1a3a46` | Standalone Rust protocol test passed for all three registration states, malformed responses, and stale transitions. Synthetic archive tests checked executable modes and read-only invocation. | Native compilation and the packaged status probe need macOS. Registration and removal require an interactive test account. |
| Link parsing through `72675cf1` | Five focused tests including alias and parameter checks passed with literal plus signs, valid replacement characters, strict byte bounds, invalid encodings and Settings tab routing. | Excludes OS URL handoff, live control and the first desktop frame. |
| Clipboard symbols at `f8a1dc6f` | The rich-link classifier passed in a standalone egui test with warnings denied. | A classifier does not measure rendered geometry. |
| Paired rendering | Four protocol tests passed, including exact partition of the Contacts frame at the card edges. | Region accounting does not establish visual parity. |

The desktop checks above used isolated Ohm builds linked with mold. They
supplement the integrated CI runs. They do not certify a later checkout.

### Desktop checks after the command catalog audit

| Revision | Evidence | Scope |
|---|---|---|
| [Windows test job at aa3a52fa](https://github.com/mkusaka/silex/actions/runs/52785153451/job/163383861257) | Clippy passed. The library reported 476 passed and six ignored. The binary reported 556 passed, one failed and three ignored. | The alias editor fixture pressed Enter twice without releasing it. [3d1fbe0e](https://github.com/mkusaka/silex/commit/3d1fbe0e60cf72ce0ff3701dd9e57d328ff0d812f4fdfbf7696f9927cea3e391) sends a complete keystroke. A repeat remains intentionally inert. A rerun is required. |
| e3e5e07e | Nine isolated routing tests passed, including all 28 view slugs on three platforms and aliases for restricted views. The command checker verified all 113 IDs. | Does not test OS handoff or launch a command. |
| c1cbb9ec | Sixteen isolated inspector tests passed. The Ohm Clippy driver accepted metadata builds for the library and desktop test target with warnings denied. | Metadata checks do not link or execute tests. |
| 592f6dbf | Node mocks exercised frontmost and selected application lifecycle logic. | No process was terminated. Actual Finder and AppKit behavior needs macOS. |
| b21f44e3 and a6806111 | Two focused Windows shortcut tests covered 26 examples. Three Linux entry tests exercised desktop visibility and executable selection. | Synthetic inputs only. |
| 872d84e1 | The focused panel runner passed 23 tests including removal of pending confirmations and clipboard previews after a worker failure. | The isolated harness substitutes the worker transport. |
