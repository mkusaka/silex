# Search compatibility

Source baseline: [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/search).
The matcher keeps byte scores and masks, including the 64-byte highlight limit. Masks are metadata, not safe UTF-8 offsets. Rust lowercasing can expand scalars, so boundary detection falls back to folded text in that case.

The matcher tracks one 64-bit path per live cell in two rows. This replaces a separate traceback pass. Search uses partial selection then unstable sort with a total order including original position. The tests compare every top-k prefix to the complete ranking. File search first scores exact spans and directory terms. When results are sparse, at most 250 candidates are scored by the fuzzy matcher. The file scan is breadth first and requires an explicit root, depth and entry budget.

Profile receives a clock in Unix seconds and contains no I/O. It imports legacy usage rows and current usage, pin, alias and hidden rows. Unknown settings pass through. Global and query half-lives are 10 and 30 days. A competing selection reduces query affinity by 1.5 half-lives.

Tests use synthetic versions of upstream matcher, path, abbreviation and typo cases. These are source-derived regression tests. No live differential run has been recorded. Remaining comparisons include row ordering across mixed providers, typo gating, per-platform metadata and Unicode case folding. Serialization preserves recognized values but can reorder rows. The scan omits non-UTF-8 paths.
