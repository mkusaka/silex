# Clipboard policy mutation check

Run `python3 tools/mutation.py` on Linux with Ohm providing both Rust commands locally. CI uses stable Cargo and rustc. Both builds link with mold. Run the main test build first to populate the local dependency cache. The clipboard harness uses an offline temporary crate with the project lockfile to resolve chrono and getrandom. The ranking harness uses rustc directly. Neither test accesses the system clipboard or a real user profile.

The clipboard harness excludes the demo card module, which depends on an unrelated link preview provider. It retains the production history, policy, query and codec implementation. The previous standalone build failed when local timestamps and isolated temporary directories added crate dependencies. Compiling the same tests with Cargo restored the baseline and the mutation controls.

The script creates temporary copies of the clipboard module. Each variant changes exactly one expression in `src/clipboard/policy.rs`. An unchanged baseline and all eight variants compile together in separate Rust modules. The test runner executes four named tests per module, 36 test cases in total. All inputs are synthetic. Compilation errors, missing cases, abnormal runner exits, baseline failures and surviving mutations fail the check.

## Measured result

The two existing history insertion tests detected **6 of 8** changes. Adding two wildcard controls in the temporary harness detected **8 of 8**. The baseline passed all four checks.

| Changed behavior | Existing test that failed | Additional controls that failed |
| --- | --- | --- |
| Invert recording flag | Both | None |
| Omit app name | Denied writes | None |
| Omit bundle name | Privacy before insertion | None |
| Check plain text in place of HTML | Privacy before insertion | None |
| Invert case-insensitive flag | Privacy before insertion | None |
| Replace the single-character wildcard | Privacy before insertion | None |
| Reverse start-anchor behavior | None | Both |
| Reverse end-anchor behavior | None | Both |

The existing tests are `privacy_precedes_insertion` and `denied_writes_leave_history_unchanged`. Their anchored example matches the full string, so relaxing either end still accepts the same match. The additional controls pair `^row` and `row$` with both `row one` and `new row`. Each checks that the specified end is fixed and the other end is free. The controls run only in this script.

This measurement covers the listed mutations and selected tests. It does not estimate detection rates for unrelated changes or other modules.

The rank suite separately compiles the current packing expression with nine
single changes to masks, saturation, shifts or tie precision. The boundary
product test detected all nine and passed against the unchanged expression.
This uses the same test source as the normal Rust integration suite.

## Audio and Bluetooth filters

Build the headless library with `cargo build --locked --no-default-features`,
then run `python3 -B tools/device_mutation.py`. If using a custom target
directory, pass its debug directory via `--target`. The script compiles the
production filters and their in-file tests against the built library.
It never contacts an audio service, changes volume or pairs a device.

The unchanged audio and Bluetooth modules passed. Six audio changes were
caught, covering direction, case folding, term conjunction, missing
transport metadata, missing subsequences and incorrect fallback precedence.
Five Bluetooth changes were caught, covering missing aliases, state or
battery values, reversed ties and inverted score ordering. A compile error,
missing test or unexpected process exit cannot count as a detected mutation.
