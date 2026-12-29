# Offline answers

The answer boundary returns a row kind, display title, subtitle and clipboard value. An unrecognized input returns no row, so ordinary launcher search remains available.

## Choices

* The calculator uses a Pratt parser with a 128-level depth bound. A percentage flag survives grouping. Subtracting 20% from 150 returns 120, while subtracting 0.2 returns 149.8. Exact integer literals use unsigned 64-bit magnitude plus sign for radix conversions, avoiding precision loss above 2^53.
* The converter uses dimension-specific scales. Temperatures have special formulas at absolute zero and freezing points to avoid exposing floating-point noise. Financial outputs carry the same reference-rate marker as Switchblade's offline table. They do not represent live prices.
* The color parser accepts hex, RGB, HSL, OKLCH, named colors and contrast queries. Out-of-gamut OKLCH inputs reduce chroma using 14 bisection steps. Contrast labels use the full ratio, then truncate its displayed value.
* Date calculations use civil days and deterministic zone rules. Chrono supplies the machine's local offset. The zone table tracks the reference release and must be revised if daylight-saving laws change.

## Checks and provenance

The normal test suite reads tab-separated fixtures under `src/answers`. The calculator, unit and color cases derive from [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/src/calc) and are covered by the upstream MIT notice. The unit and zone tables use the same release. The date tests exercise a complete 400-year Gregorian cycle, plus frozen-clock examples.

The 362 entries in `rows.tsv` came from running `switchblade ctl search QUERY` against v0.1.3 with a fresh, isolated `SWITCHBLADE_HOME` per query. Each row stores the query, kind, title, subtitle and copy text in that order. All 362 matched locally. Clock-dependent queries use frozen tests in place of snapshots that would go stale.

Run `cargo test --no-default-features answers` with the local Ohm toolchain. The fixtures only cover the listed queries. Remaining work includes broader natural-language dates, holiday and working-day rules, live exchange-rate updates and exact handling of every partially entered unit name.

