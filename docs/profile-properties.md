# Stateful profile checks

[The profile state test](../tests/profile_state.rs) runs 64 fixed seeds.
Each seed generates 128 operations followed by a forced save and reload,
for 8,256 transitions. The generator uses a fixed-width integer stream.
All item identifiers and text are synthetic and the clock starts at a
fixed instant. The test never opens a user profile.

The reference model stores pin positions as indexes, one optional alias
and one visibility flag per item, and independent counters for global and
per-query history. Advancing the clock decays the counters directly. The
application instead stores logarithmic timestamps. At a reload the model
quantizes counters to the nearest second to match the persistence format.

After every operation the test compares pin order, visibility, alias
contents, global weights, frequency and affinity boosts and the strong
match flag. It checks rejected edits and unrelated override rows as well.
A directed sequence exercises saturation, half-life boundaries, competing
prefixes and partial resets. Cases include escaped separators, duplicate
aliases, multibyte byte limits and repeated moves beyond the last pin.

## Reproducing a mismatch

Run the `profile_state` integration test. The failure message includes
the seed, property and reduced operation list. For a local replay, pass
the printed steps to the test's `run` helper. IDs, terms and aliases are
indices into the three small fixture arrays in the test.

The reducer tries deleting contiguous chunks of decreasing width.
After a successful deletion it restarts at the first position. Width one
continues until deleting any single step no longer reproduces the same
property failure. The result is deterministic and locally minimal under
single-step deletion. A test checks that a two-operation interaction
survives reduction and replay. Unexpected Rust panics remain normal test
failures. The reducer handles reported model mismatches.

All three tests passed under the local Ohm toolchain using mold. These
bounded checks cover ordinary profile histories. They do not establish
the behavior of every malformed input or storage-capacity eviction.
