# Search compatibility

Source baseline: [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/search).
The matcher keeps byte scores and masks, including the 64-byte highlight limit. Masks are metadata, not safe UTF-8 offsets. Rust lowercasing can expand scalars, so boundary detection falls back to folded text in that case.

The matcher tracks one 64-bit path per live cell in two rows. This replaces a separate traceback pass. Search uses partial selection then unstable sort with a total order including original position. The tests compare every top-k prefix to the complete ranking. File search first scores exact spans and directory terms. When results are sparse, at most 250 candidates are scored by the fuzzy matcher. The file scan is breadth first and requires an explicit root, depth and entry budget.

Profile receives a clock in Unix seconds and contains no I/O. It imports legacy usage rows and current usage, pin, alias and hidden rows. Unknown settings pass through. Global and query half-lives are 10 and 30 days. A competing selection reduces query affinity by 1.5 half-lives.

Tests use synthetic versions of upstream matcher, path, abbreviation and typo cases. These are source-derived regression tests. The opt-in Linux test below also verified all five application rankings against the v0.1.3 release executable. It seeds seven synthetic desktop entries, calls the upstream explanation command and compares the relative order of the fixture rows. It covers a prefix, a multi-term query, a compound name, an adjacent transposition and a fuzzy abbreviation. Output excludes unrelated catalog rows and paths. Remaining comparisons include row ordering across mixed providers, typo gating, per-platform metadata and Unicode case folding. Serialization preserves recognized values but can reorder rows. The scan omits non-UTF-8 paths.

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

The low 41 bits of a folded field's mask retain the existing presence
test. Eleven high bits summarize possible initial bytes at word starts
and position zero. The last twelve bits summarize adjacent byte pairs.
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
