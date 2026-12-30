# Parser property checks

The isolated fuzz workspace depends on the headless Silex library. Its default features enable five cargo-fuzz binaries. A separate deterministic test invokes the same checks over synthetic examples, every prefix and one per-byte transformation. The deterministic test runs without the native libFuzzer runtime.

| Target | Checks |
| --- | --- |
| inspector | JSON structure preservation, Base64 and URL round trips, copy-only results |
| devices | Device key validation, provider isolation, desired Bluetooth state and no name fallback for unknown audio IDs |
| history | Stable clipboard TSV re-encoding, equality after the first decode, rejection of concealed input, deduplication of accepted text |
| answers | Length and blank-input handling, calculator display and copy consistency, generated small integer arithmetic |
| links | Accepted mode routing, decoded length and character limits, agreement between the two navigation schemes |

Use only synthetic data. The seed directories contain no local history or imported profiles. The targets never open external links, launch applications or read the clipboard.

## Deterministic CI smoke

Run from the repository root. Use Ohm locally and upstream Cargo in CI.

```sh
cargo test --locked --manifest-path fuzz/Cargo.toml --no-default-features --lib
```

## Bounded coverage-guided run

Use a Linux CI job with mold, a C++ compiler, Rust nightly and cargo-fuzz. The generated corpus and artifacts stay outside version control.

```sh
rustup toolchain install nightly --profile minimal
cargo install --locked cargo-fuzz
for target in history answers links inspector devices; do
  mkdir -p "fuzz/corpus/$target"
  cp "fuzz/seeds/$target/"* "fuzz/corpus/$target/"
  cargo +nightly fuzz run "$target" -- -max_total_time=30 -max_len=16384
done
```

For a failing synthetic case, run `cargo +nightly fuzz run history PATH_TO_CASE`, substituting the matching target. Reduce to a minimal semantic regression and add it to the corresponding unit suite. A passing deterministic run does not establish coverage-guided execution.

### History round-trip regression

The first extended history campaign found a source label containing carriage
returns that fit within the decoded 256-byte budget but grew past it after
escaping. A second decode discarded that field. The parser and recording
path now limit decoded labels and the link metadata path applies the same
rule. Embedded image references pass through the ordinary unescape routine.
The exact CI reproducer and 259 local cases passed after the change.
The deterministic harness checks both sides of the metadata limits.
