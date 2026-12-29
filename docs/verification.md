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
cargo test --locked --no-default-features live_upstream_application_order -- --ignored
cargo test --locked --no-default-features --lib plugin::tests::upstream_samples -- --ignored
```

Set `SILEX_REFERENCE` to the binary and `SILEX_PLUGIN_FIXTURES` to the upstream
plugins directory. The CLI comparison matched all seven first rows. The
ranking check matched five queries against seven synthetic applications.
The guest suite treats permission-denied states as offline outcomes, so
it does not establish parity of the network-backed features.

## Desktop regression checks

Run these from the repository root after building the default binary.

```sh
python3 tools/visual_smoke.py --binary target/debug/silex
python3 tools/coverage.py --check
python3 tools/suites.py --check
python3 proofs/retention.py
python3 tools/mutation.py
```

Software Vulkan rendered the original 17 cases at 1500 by 920 with 16 unique
outputs. The suite also covers the tour, process list, calculator history and import review. Monitor and Storage share the disabled live-data screen in demo
mode. The checker rejects invalid PNG structure, missing data, implausibly
flat outputs and unintended identical screens. It checks that the demo
did not create a profile. These are structural checks. They cannot determine
whether text is legible or the design matches the upstream renderer.

The [command matrix](coverage.md) measures registration. The [suite
inventory](suites.md) maps test topics. See [retention](retention.md) and
[mutation results](mutation.md) for the bounds of the additional checks.
