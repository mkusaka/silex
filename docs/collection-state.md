# Stateful collection compatibility

Run the same edit sequence against the pinned Switchblade release and a
Silex build. The script takes two executable paths in that order.

```sh
python3 -B tools/collection_state.py "$REFERENCE" "$SILEX"
```

Eight fixed, nonzero seeds drive a 32-bit xorshift generator. Each seed
starts a new temporary profile per executable. Four mixed exports contain
synthetic snippets, placeholder URLs and browser metadata. All paths passed
to the importer refer to those temporary files. The harness does not open
a URL, execute a template or inspect the user's profile.

Each trace has 24 operations in three separate stdio MCP processes per
binary. The harness compares both lists when each process starts, then the
operation receipt, error flag and both ordered lists after every step.
An independent check rejects changes after a preview or refused command,
unexpected writes to the other collection and changes across restarts.
The suite compares 624 replies per executable across 192 transitions.

The default traces cover 20 previews, 20 applied import requests, adds,
renames, metadata clearing, duplicates and removals. They include case
variants of Unicode keywords, a leading dash, escaped text, newlines,
unexpanded fields and named browser preferences. The reference returned
71 expected refusals in the first run. A Linux comparison took four to
eight seconds depending on other compilation work. Only test failures
and counts are printed.

## Replaying a difference

```sh
python3 -B tools/collection_state.py "$REFERENCE" "$SILEX" --seed 1 --reduce
python3 -B tools/collection_state.py "$REFERENCE" "$SILEX" --seed 1 --steps 2 15
```

The optional reducer removes chunks of earlier edits, retaining the same
failing operation and category. It finishes at single-step deletion and
prints an ordered list of zero-based indices for replay. Reduction is
disabled in regular CI. The replay starts from empty profiles and uses
only the indexed operations.

An older candidate reproduced two independent failures on seed 1. Step
7 alone rejected a leading dash. Steps 2 and 15 together created a second
snippet when only the case of an accented character changed. Both reduced
sequences now match the reference. These checks complement the separate
[format fixtures](migration.md) and [profile model](profile-properties.md).
