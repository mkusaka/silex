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

Run `cargo test --no-default-features answers` with the local Ohm toolchain. The fixtures only cover the listed queries. The additional `clock.tsv` cases use fixed timestamps and local UTC offsets from
the v0.1.3 date tests. Each row specifies the clock, offset, query, expected
title, subtitle, copy value and rejection flag. Empty expectations skip a
field when the original assertion covered only part of the answer. The
181 cases cover relative dates, calendar arithmetic, time zones, business
days and unsupported inputs. The initial run had 62 differences. All 181
passed after adding calendar queries and correcting timestamp and clock
recognition. The weekday calculation skips weekends without consulting
national holiday calendars. The date grammar recognizes a small set of
named holidays including US Thanksgiving.

An offline cryptocurrency conversion with no recent price returns a
non-copyable unavailable result. Looking up a cached conversion never
starts a request. A refresh needs a separate action.

## Calculator History

The desktop saves a calculation when the user explicitly copies its result
from the launcher or Calculator. Opening a search, typing, browsing results,
using the CLI and copying from the history panel do not add entries. The
history code never reads the clipboard.

Silex stores up to 100 expression and answer pairs in
`share/calc-history.tsv` under the active profile. Repeating a pair moves it
to the top. The file uses the upstream `SWITCHBLADE_CALC_HISTORY_V1` columns
for timestamp, category, expression, title and copied answer. Writes use a
profile lock and atomic replacement with private file permissions on Unix.
The data is local plaintext. Treat the profile as private.

Silex only records an arithmetic row after checking the expression against
the offline calculator and comparing both the displayed and copied answer.
Conversions, color and date answers, snippets and clipboard entries are
excluded. Expressions longer than 512 UTF-8 bytes, control characters,
backslashes, hexadecimal literals and runs of seven or more digits, including
common phone or card number groupings, are skipped. These checks cannot
identify every sensitive calculation.

Search the panel by expression or result. Every space-separated term must
match. **Copy result** copies the answer and **Copy equation** includes the
expression. **Clear all** includes filtered-out entries and requires a
second confirmation. If another process updates history before confirmation,
reload the list and review the newer entries before clearing it. Silex leaves
unreadable files and unsupported history formats untouched.

Demo mode shows six synthetic examples, disables copying and keeps changes
in memory. **Reload** restores the examples. Tests cover filtering, repeated
results, limits, demo isolation, private storage, confirmation and concurrent
changes.
