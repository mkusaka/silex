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
