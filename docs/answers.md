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

Silex rechecks the answer against the local calculator, converter or
rate cache before recording the displayed and copied values. An explicit
copy of an eligible result is stored under Calculator, Convert, Crypto
or Currency. Conversion rows preserve the amount at the time of the
copy even when a later price changes. History never refreshes rates.
Color, date, developer tools, snippets and clipboard entries are excluded.
Expressions over 512 UTF-8 bytes, control characters, backslashes,
hexadecimal literals and runs of seven or more digits, including common
phone or card number groupings, are skipped. These checks cannot
identify every sensitive calculation.

Search by category, expression, title or copied result. Every
space-separated term must match. Use arrows to select a result, Return
to copy its value, or Command-Return to start a [delayed paste](clipboard.md#paste-in-3s)
on supported platforms. Use Ctrl in place of Command outside macOS.
Command-Shift-C copies the full equation or conversion with its units.
Command-K opens Actions. Command-Backspace removes the selected entry
when the filter is empty. Clear Calculator History includes hidden entries
and asks for confirmation. If another process has changed the list,
reload before trying to remove entries again. Silex preserves unreadable
files and unsupported formats.

Demo mode uses six synthetic arithmetic, currency, crypto and unit examples
and keeps changes in memory. No demo action copies or pastes into the
desktop. Reload in Actions restores the examples.

### Decimal output and calendar boundaries

A differential probe found that decimal output was following the integer
restriction used by binary, octal and hexadecimal output. The decimal case
now formats the evaluated value, including fractions. An exact integer
literal takes precedence, preserving every bit even with thousands separators
or whitespace after a sign. For example, converting 9,007,199,254,740,993
to hex yields `0x20000000000001`. Passing through a double loses the last bit.

The pinned launcher treats `2024-1` as subtraction and reserves `2024/01`
for date handling. A percent or a decimal point following the month can
instead indicate arithmetic. The calculator suite passed all 383 vectors
in isolation, including 20 new cases. The differential runner repeats
these queries at the CLI boundary to check which result wins.

A second pass compared 231 arithmetic, percentage, scale and radix inputs
through the answer module against the pinned launcher's first result.
Three queries incorrectly accepted the word `percent` inside operands,
including `increase 150 by 10 percent`. That word is now recognized
only within the question grammar. The rerun matched all 231 answer
decisions and fields. The calculator table now contains 386 cases.

### ISO week and leap year questions

The fixed clock tests include January 1, 2021 (ISO week 53 of 2020) and
December 31, 2025 (ISO week 1 of 2026). Current-week answers show the
Monday and Sunday dates. Questions with an explicit date show that date
and its ISO week year. Leap year answers include the year length.

The first 180-query date comparison found ten missing week answers and
ten incomplete leap year subtitles. After the change the Rust answer
module matched all 180 pinned first answers or non-answers. The 24
absolute queries added to the CLI runner also matched in the isolated
module. The full CLI comparison checks fallback rows and order separately.
