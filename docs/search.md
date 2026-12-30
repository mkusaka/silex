# Search compatibility

Source baseline: [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/search).
The matcher keeps byte scores and masks, including the 64-byte highlight limit. Masks are metadata, not safe UTF-8 offsets. Rust lowercasing can expand scalars, so boundary detection falls back to folded text in that case.

The matcher tracks one 64-bit path per live cell in two rows. This replaces a separate traceback pass. Search uses partial selection then unstable sort with a total order including original position. The tests compare every top-k prefix to the complete ranking. File search first scores exact spans and directory terms. When results are sparse, at most 250 candidates are scored by the fuzzy matcher. The file scan is breadth first and requires an explicit root, depth and entry budget.

Profile receives a clock in Unix seconds and contains no I/O. It imports legacy usage rows and current usage, pin, alias and hidden rows. Unknown settings pass through. Global and query half-lives are 10 and 30 days. A competing selection reduces query affinity by 1.5 half-lives.

Tests use synthetic versions of upstream matcher, path, abbreviation and typo cases. These are source-derived regression tests. The opt-in Linux test below also verified all five application rankings against the v0.1.3 release executable. It seeds seven synthetic desktop entries, calls the upstream explanation command and compares the relative order of the fixture rows. It covers a prefix, a multi-term query, a compound name, an adjacent transposition and a fuzzy abbreviation. Output excludes unrelated catalog rows and paths. Remaining comparisons include row ordering across mixed providers, typo gating, per-platform metadata and Unicode case folding. Serialization preserves recognized values but can reorder rows. The scan omits non-UTF-8 paths.

## Root aliases

Open Actions with Ctrl+K (Command+K on macOS) and choose Set Alias on
an app, command, snippet, script, extension or quicklink. Enter saves.
Escape and Ctrl+K cancel. Edit Alias selects the current text. An empty edit,
Ctrl+Backspace or Delete Alias removes the binding. The editor preserves
the existing suffix on a long paste and limits aliases to 16 UTF-8 bytes.
A conflict leaves the draft open. A concurrent alias change is checked
under the settings lock before writing. Demo changes stay in memory.

In Root, a visible exact alias outranks inline answers even with a one-row
limit. A saved colon alias takes precedence over the corresponding emoji
shortcode. Explicit cashtag quotes keep the first row. Hidden owners and
dedicated emoji searches do not intercept shortcodes.

The list reserves a complete 18-point alias pill and 80 points for the
title, otherwise it omits the pill. An identical quicklink keyword appears
once. Held modifier numbers and item shortcuts use separate keycaps.
Pinned items outside their group show a pin beside the row type.

## Title highlights

The desktop keeps each match mask with its ranked result through the bounded
heap. The original source position still breaks ties. The mask never enters
the CLI or control response. Catalog and file-name matches contribute bits.
Keywords, alternate names and directory-only matches contribute none. A row
can combine both kinds of evidence across terms. Synthetic answer cards and
fallback actions get zero masks, as do rewritten uninstall titles.

Following v0.1.3 `hl_next_span`, a glyph's Unicode scalar takes its color
from its leading UTF-8 byte. A four-byte character starting at byte 63 can
still be highlighted in full. Continuation bytes never split a character.
The desktop lays out the spans together, leaves one accessible title, and
underlines matched spans under a high-contrast override.

## Reproduction

Set SILEX_REFERENCE to the Linux reference executable, then run:

```sh
cargo test --no-default-features --lib live_upstream_application_order -- --ignored
```

The test creates and removes a temporary profile. The upstream Linux executable can still enumerate system applications in demo mode, so only synthetic indices are asserted or printed. The in-tree golden case runs on every platform.

## Search cost

The first pass rejects single-field titles lacking any ASCII byte in the query. Alternate fields and aliases bypass this shortcut. One-edit fallback rejects titles only if at least two distinct required bytes are absent. A subsequence precheck avoids allocating DP rows on the stack for impossible matches. Once a query has enough strong file matches to suppress the second pass, the scanner stops collecting fuzzy candidates.

## Bounded checks

- The packed rank test visits 45,056 combinations spanning all 16 tiers and the saturation boundaries of each field. It checks agreement on equal normalized tuples, then strict ordering of the 7,168 distinct normalized tuples. For that finite domain strict order of adjacent elements implies strict order of every ordered pair.
- A separate seeded property test compares 32,768 triples against a lexicographic tuple oracle and checks transitivity.
- The file selection test exhausts 7,776 cases covering four equal-length names, three depth choices per name, every hidden subset and six output limits. Its independent oracle sorts by depth then input order. These queries have identical lexical scores and disable fuzzy fallback.

These tests establish the stated finite cases only. They do not prove memory safety, unrestricted rank correctness or complete compatibility.

### Linux scan-order ties

A generated fixture creates 260 isolated desktop entries in 26 groups
and compares 104 queries against the application rows in the pinned
release's explain stream. Each group contains several overlapping title
prefixes, two equally long titles and multi-word names. The first pass
matched 78 queries. The other 26 reversed two equally scored entries.
The reference breaks the tie by catalog position. Keeping Linux application
discovery order instead of sorting titles fixed all 26 discrepancies on the
test filesystem. Directory enumeration order can differ across filesystems.
The test discovers the same folder on both sides and rejects empty results.
File-only entries still sort by normalized title and path.

Run with SILEX_REFERENCE set to the existing Linux executable.

```sh
cargo test --locked --no-default-features --test catalog -- --ignored
```

### Diagnostics

Use `silex --demo --explain Notes` for an isolated example. The app
receipt shows the tier, match class, prior, health, frequency, lexical
score, query affinity and highlight mask. Following [the v0.1.3
inspector](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/bench.blood),
`post` sums the five score components. Sorting subtracts up to 40 bytes
of title length from that sum. A title and a longer title can therefore
have the same displayed score and different sort keys. Desktop entries
with a nonempty Icon in the main section receive an extra 120 health
points. The one-edit fallback also uses health and title length.
Matches from alternatives or keywords clear their title highlights.

The first live probe caught discrepancies on all 18 application queries.
Silex had printed the packed score, ignored Linux icons and ordered
one-edit app hits by scan order alone. [The differential
test](../tools/differential.py) builds two ten-entry desktop catalogs
in one temporary directory, with and without icons. It compares all
114 reference application receipts by position, title, tier, class,
every numeric component and highlight mask. The comparison excludes
header timing, total catalog sizes, subtitle paths and non-application
rows. Inline and fallback rows in Silex are still marked unranked.
Keep real reports private because they include the query and display titles.

## Rejecting impossible matches before reading the full record

The first implementation kept ASCII presence in the low 41 bits of a
folded field’s mask. Eleven bits summarized possible initials at word
starts and position zero. Twelve bits summarized adjacent byte pairs.
The wider masks described below preserve the same rejection rules.
For a single term, an accepted match must have at least one of these
properties.

- Every adjacent query pair occurs in the field. This covers every
  contiguous match, including UTF-8 substrings.
- Its first byte is an eligible initial. Acronyms and anchored fuzzy
  subsequences require this. A one-byte interior match scores below
  the threshold and therefore only initials can qualify.
- For a possible swap of the first two bytes, the second byte is an
  eligible initial instead.

Bit collisions only cost additional matcher calls. Aliases, secondary
fields, multi-term queries, the typo fallback and path-only matches
keep their separate eligibility rules. The file index stores each
pair of 64-bit filters together in a contiguous vector. Replacements
and swap removal update it alongside the full entries. The fuzzy
candidate budget still applies to the original eligible rows.

The regression test sets all hint bits on a second catalog and compares
full ordered rank keys across both indexes. A separate local check
compared 7,944 ordered result lists before and after the change, using
331 distinct queries, four limits, two profiles, an application and
command catalog, and both file scopes. All matched, including the number
of fuzzy file rows examined. The five live reference queries also passed.

### Paired Linux measurements

A trial with per-record hints alone produced mixed results at 100,000
entries. Separating the compact file filters reduced the amount of data
needed for rejection. The final comparison used five alternating pairs
of the original and revised implementation, the unchanged
`tests/latency.rs` workload, isolated search modules, Ohm with optimization
level 3, one codegen unit and mold. Both executables returned a checksum
of 2,240 for every workload. Values below are medians of the five
per-run percentiles in milliseconds.

| Catalog | Size | p50 before | p50 after | p95 before | p95 after | p99 before | p99 after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Apps | 10,000 | 0.193 | 0.132 | 1.023 | 0.419 | 1.498 | 0.647 |
| Files | 10,000 | 0.065 | 0.061 | 0.284 | 0.129 | 0.742 | 0.290 |
| Apps | 100,000 | 2.182 | 2.131 | 7.817 | 6.430 | 10.126 | 13.487 |
| Files | 100,000 | 2.348 | 1.191 | 14.169 | 5.589 | 43.751 | 6.502 |

Both 10,000-entry p99 medians were under 1 ms. Both 100,000-entry
p99 medians exceeded 5 ms and the application p99 increased in this
run. The machine was shared and timings varied substantially between
runs. These measurements exclude index construction, including the
additional work to compute hints. Tail latency on dedicated hardware
and the million-entry workload remain open.

## Reducing the 100,000-application tail

A per-term run pointed to `ed` and `東京`. The old initial hash treated
digits and letters alike, so a number at a word boundary could pass an
alphabetic initial test. A UTF-8 term had no ASCII requirements and its
short pair mask often collided with a purely ASCII title.

The field now owns a boxed folded string and two 64-bit masks. On the
64-bit test target the string no longer needs a capacity word, leaving
the total field size at 40 bytes. The first mask contains 41 ASCII
presence flags, one non-ASCII flag and 22 initial buckets. Digits,
lowercase ASCII letters, other ASCII and non-ASCII initials have separate
bucket ranges. The second mask holds adjacent byte pairs. The two byte
positions use distinct odd multipliers before XOR and reduction modulo
64. This distributes all 100 decimal pairs over 53 buckets, up from
36 with the previous path filter. One trial using a multiplicative hash
of the combined 16-bit pair still admitted every `Document` title for
`ed` because it collided with `um`.

On the 100,000-application fixture, the number of titles sent to the
full matcher fell from 31,945 to 12,500 for `e`, from 41,269 to 12,500
for `ed` and from 47,340 to 12,500 for `東京`. These are first-pass
counts, before the one-edit fallback. Other datasets can still have
collisions. The scoring rules are unchanged. The 7,944 ordered lists
from the mixed catalog comparison matched again.

### Repeated searches

The launcher now uses `Catalog` over the existing `Index` tuple. A
nonempty search of at least 2,048 rows builds a contiguous snapshot
of the two masks per item on first use. At 100,000 rows the snapshot
costs 1,600,000 bytes plus vector overhead. The threshold keeps this
allocation away from small catalogs. An empty search does not build it.
Every mutable borrow of the underlying index discards the snapshot.
It contains no prior queries, rankings or profile state.

Files and entries with alternative names or keywords always pass the
snapshot. A matching alias prefix bypasses the snapshot for that query.
Tests compare ordered results after editing a title, adding secondary
fields, removing and reordering entries, changing usage, hiding results
and adding aliases. The direct `Index` path remains available for
single searches.

### Reproduction

```sh
cargo test --release --locked --no-default-features --test latency -- --ignored --exact latency --nocapture
```

The `apps` workload exercises the public tuple directly.
`launcher_apps` reuses the same items through the snapshot and prints
the first query separately. Both rotate through the same eight terms.
The launcher measurement covers catalog ranking only. It excludes UI,
provider evaluation, rendering and filesystem discovery.

### Results on a shared Linux host

Five alternating pairs compared the pre-hint Rust implementation used
above with the revised code. Both used isolated search modules built
with Ohm at optimization level 3, one codegen unit and mold. The table
reports medians of five per-run percentiles in milliseconds. All 50
timed workloads returned checksum 2,240.

| Workload | Entries | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Original apps | 10,000 | 0.177 | 1.618 | 3.866 |
| Revised apps | 10,000 | 0.115 | 1.540 | 3.974 |
| Revised launcher apps | 10,000 | 0.077 | 0.277 | 3.495 |
| Original files | 10,000 | 0.074 | 0.371 | 1.719 |
| Revised files | 10,000 | 0.052 | 0.194 | 2.169 |
| Original apps | 100,000 | 3.799 | 24.116 | 48.047 |
| Revised apps | 100,000 | 2.116 | 8.557 | 15.533 |
| Revised launcher apps | 100,000 | 1.099 | 2.965 | 10.935 |
| Original files | 100,000 | 3.879 | 19.354 | 42.803 |
| Revised files | 100,000 | 1.098 | 2.147 | 5.298 |

The median first launcher query including snapshot construction cost
0.223 ms at 10,000 rows and 3.371 ms at 100,000. The five cold 100,000
runs ranged from 2.801 to 23.693 ms. The first query measured here was
`e` on an already constructed index.

A separate five-run comparison isolated the 100,000-application workload.
The intermediate 11-bit initial and 12-bit pair version measured
3.400 ms p50 and 71.172 ms p99. The revised plain index measured
2.041 ms p50 and 12.759 ms p99. The revised launcher catalog measured
1.629 ms p50 and 11.100 ms p99. This run recorded per-term timings as
well, so it is separate from the table.

The 100,000-application p99 improved within each comparison. The
10,000-entry direct application and file p99 increased in the paired
run. Machine contention varied widely and the launcher sample still
missed both p99 targets. Neither run establishes an idle-host latency
bound or measures the upstream native executable.


## Keyboard navigation

Home and End move to the first and last result. Ctrl+Up and Ctrl+Down
do the same on Windows and Linux. On macOS use Command. Page Up and
Page Down move by the number of fully visible rows. Alt+Up and Alt+Down
are equivalent. The Actions menu uses six rows per page. After scrolling
the results by hand, Up and Down bring an off-screen selection back into
the visible range.

On macOS, Control+P or Control+K moves up and Control+N or Control+J
moves down. These shortcuts leave the query or action filter intact.
Command+K opens Actions. Windows and Linux use Ctrl+K for Actions.
The reference XKB backend exposes Super+Ctrl as a separate modifier.
The current Linux egui backend drops Super, so Silex cannot distinguish
that chord from plain Ctrl.

## Reindexing from the launcher

Ctrl+R (Cmd+R on macOS) refreshes apps and files in root and file
search. It keeps the query and the selected result when its key still
exists. The Reindex Apps & Files command uses the same worker. The
worker indexes explicit launch roots when supplied and otherwise uses
the configured roots. It replaces only app and file entries. Usage,
favorites, options and the rest of the command catalog remain live.
An outstanding review delays the swap. A replaced profile or a change
to file visibility discards a stale result. Demo refreshes only rerun
the current search over synthetic entries.

The selected Price widget handles its own refresh first. When platform
metadata marks the selected app as running, Ctrl+R opens restart review
and Ctrl+H opens hide review. Neither shortcut confirms an operation.
Ctrl+Q closes the launcher except in Switch Window, which reserves that
key while its actions menu is closed. On macOS use Cmd for these keys.

### Command keywords

The desktop maps the 113 pinned catalog IDs to launcher rows. It indexes
each keyword separately and applies the existing 62% weight to contiguous
keyword matches. The current platform selects the keyword list when several
variants share an ID. A demo row unique to another platform keeps the first
declared spelling. This lets queries such as `nudge north` find Move Up and
`snap left split` find Left Half without changing the command title.

### Swapped prefixes and loose matches

For the query `acbde`, the title `Acbedxxxe` has both a transposed
prefix and a later matching `e`. The first implementation scored the
loose match at 1,086 in stratum 2. The pinned executable scored the swap
at 1,170 in stratum 3, highlighting the first five bytes. That difference
reversed the order relative to `Acbedxe`, whose tight match scores 1,150.
Keep a loose alignment until after the prefix, alternate names and
keywords have been scored. This avoids computing the alignment twice.
The unit test checks all four fixture receipts and the differential
suite compares the ordered list from both applications.

The app scorer also distinguishes path-like input containing a dot, slash
or backslash. A query such as `qaurtz.nimbus` should not recover a swapped
prefix for `Quartz.Nimbus`. Contiguous and tight matches remain eligible.
A short abbreviation can require a second pass when an interior substring
scores below the per-byte threshold. For example, `av` matches bytes 0
and 8 of `AlphaBravoCharlie` with a score of 445 even though the title
also contains adjacent `av` at bytes 7 and 8.

A standalone harness using the Rust index and receipt formatter matched
25 lists (126 application receipts) from the pinned Linux executable.
The full launcher comparison also exercises discovery and merging with
non-application results.

### Item hotkeys from search

On a supported application, snippet, launcher view or device command, use
Ctrl+Shift+H (Cmd+Shift+H on macOS) or **Configure Hotkey** from Actions.
An assigned item offers **Change Hotkey** and **Delete Hotkey**. Ask AI
answers share an existing AI command assignment. The prompt never becomes
a shortcut target.

Record a chord and press Enter or **Assign shortcut** to save it. A conflict
requires a separate transfer confirmation. Escape or focus loss drops an
unassigned draft and keeps the original search and selection. Backspace
while listening removes an existing assignment. The recorder shares the
Settings validation and concurrent-edit checks. Demo changes stay in memory.
System-wide activation requires a running shortcut listener. The synthetic
test covers assignment, cancellation and removal without registering OS keys.
