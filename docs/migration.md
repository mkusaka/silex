# Importing local snippets and Quicklinks

## Desktop

1. Open **Import from Raycast or Alfred** and paste the full path of a local
   export file or extracted Alfred collection directory.
2. Choose **Preview**. Review the counts and scroll through ready entries
   and skipped rows. Only visible rows are rendered. Each title and keyword
   is limited to 64 visible characters plus an ellipsis. Use the CLI for
   untruncated titles. Snippet bodies and destination URLs are omitted.
3. Select **Append all ready entries**, then **Confirm import**. The launcher
   reloads the collections immediately. Clear the review or leave this view
   to discard the preview without importing.

The panel keeps a bounded copy of the source bytes in memory for the review.
Confirmation checks the source again and repeats the CLI dry run. A changed
body, URL, collection file, or conflict report requires another preview.
Keep the export stable until the import finishes. The final CLI call reopens
the source and performs conflict checks under the collection lock. The source
itself is outside that lock. In demo mode the panel is disabled and reads
no exports.

## Command line

Run `silex import FILE` for a read-only preview. Review the accepted titles, keywords, row numbers and rejection categories. Re-run with `--apply` to append the accepted rows. The report omits bodies and URLs. Each target is written atomically under the same lock as interactive edits. A mixed import may update one collection before the second write fails. Preview again before retrying. Repeated unchanged imports skip previous titles and keywords.

Use `silex import FILE --format FORMAT --dry-run` to override detection. Formats are `auto`, `json`, `raycast`, `alfred`, `macos-plist` (`macos`, `plist`), `textexpander` (`te`), `espanso` (`yaml`, `yml`), `csv` and `tsv`. Replace `--dry-run` with `--apply` after reviewing the report. An explicit format selects the decoder. The standalone JSON-based formats share the same field rules. Control imports also check that entries belong to their declared collection. The desktop uses automatic detection.

## Control protocol

**Plain `silex ctl import FILE` appends immediately.** Use `--dry-run` for a
preview. The standalone `silex import FILE` and desktop review still wait for
confirmation. The MCP tool `switchblade_import` accepts an absolute path,
optional `format` and Boolean `dry_run`. Omitting `dry_run` applies the import.
Demo sessions reject import requests.

```sh
silex ctl import --dry-run examples.json
silex ctl import examples.json --format=json
```

Control requests accept regular files only. They share the bounded text and
Alfred archive decoders with the standalone importer. Up to 2,000 source
entries are considered. The control reply contains the resolved format,
preview flag, total and per-collection counts, skipped count and up to 32
warnings plus an omission notice. Warnings can contain names, keywords
and short placeholder identifiers. Treat them as private.

A first control import preserves the six starter snippets. An existing empty
file remains empty until a snippet is accepted. Comparisons use stored
template text without clipboard or date expansion. Entries already saved
under the same name and body are skipped. A missing Quicklink keyword is
derived from the hostname, URL segment or title, with a numeric suffix on
collision. Safe application names are stored as metadata. Import does not
start an application, open a URL or evaluate a script.

The control importer plans both collections under one advisory lock and
checks each destination again before replacing it. If saving snippets fails
after Quicklinks changed, it attempts to restore the previous Quicklinks
bytes. A concurrent external edit blocks rollback. Review both files after
a reported persistence failure. This does not guarantee crash atomicity
across the two files.

Run `python3 tools/import_differential.py REFERENCE SILEX` to compare preview,
apply, both collection lists and repeated import previews for 31 disposable
exports. Another 17 malformed or unsupported files exercise rejection in both
preview and apply mode, checking exit status, diagnostics and absence of
collection writes. Another 13 steps edit persisted imports across CLI and MCP.
Updating a Quicklink keeps its position. Renaming it appends it. Omitted
metadata survives edits and explicit empty fields reset to defaults. Imported
long triggers can be removed by keyword. Twelve additional CLI steps verify
Unicode keyword searches, collisions and removals. The test reports only
the synthetic filename and mismatched step
numbers. It does not use personal profiles.

## Supported formats

| Source | Accepted fields |
| --- | --- |
| Raycast JSON | Single objects, arrays and wrappers named snippets, quicklinks or quickLinks. Name or title, text or content, link or url, keyword or alias. |
| Alfred | A single alfredsnippet JSON object, a .alfredsnippets archive or a directory of extracted JSON files. Optional info.plist supplies snippetkeywordprefix and snippetkeywordsuffix. The dontautoexpand flag clears the keyword. |
| macOS replacements | Arrays, NSUserReplacementItems or NSUserDictionaryReplacementItems in JSON or XML plist. Accept shortcut and phrase, or replace and with. Disabled rows are skipped. |
| Espanso YAML | A top-level matches list. Single triggers and multiple triggers in inline or indented lists, labels, quoted and plain text and literal or folded blocks. Each trigger produces one snippet. |
| CSV and TSV | Headers for title, keyword, text, URL or app with common aliases including label, trigger, abbreviation, body, content and link. Quoted fields can contain a delimiter, doubled quote or newline. Two-column files without headers map to keyword and text. |
| TextExpander XML | Modern snippetPlists and legacy snippetsTE2 arrays. Plain text with an abbreviation or label. Type zero or omitted. Percent escapes, cursor and clipboard markers are converted. |

The Espanso reader handles a limited YAML subset. It does not evaluate variables or invoke programs. Unsupported fields, computed replacements, forms, aliases and scripts cause the affected match to be skipped. Espanso cursor, clipboard, date and time markers are converted. TextExpander fill-ins, nested snippets, script types and key actions are skipped. Spreadsheet formulas in text remain literal text.

Quicklinks require HTTP or HTTPS without credentials. The importer maps case-insensitive query markers and anonymous argument
markers to `{query}`. Named URL inputs keep their names and defaults. A
true percent-encoding flag is redundant and removed. Repeated inputs in
a subdomain and path share the query value. Requests to disable percent
encoding, use a completely dynamic hostname, or specify conflicting encoding
flags are skipped.

For a Quicklink named `docs`, the standalone expansion command
`silex quicklinks expand docs "search terms" "Owner=Example Team"` supplies
a query and a named input. Each inserted value is encoded once. The command
returns the URL without opening it.

The standalone importer normalizes the Query placeholder and derives a missing keyword from up to 24 ASCII letters or digits of the title. Named browser overrides, unsupported placeholders and ambiguous field aliases are skipped. Snippets support formatted dates and times, day, cursor, clipboard, selection and up to three distinct named inputs. The datetime placeholder expands to consecutive date and time placeholders separated by a space. Clipboard expansion requires a supplied value. Unrecognized brace syntax can cause a row to be skipped. Empty snippet keywords remain searchable by name. Whitespace in keywords is rejected. The standalone importer rejects keywords over 32 UTF-16 units.
Control import preserves longer keywords up to 128 UTF-8 bytes for manual use.
Its compatibility warning counts at most 512 eligible auto-expansion triggers.
This count does not enable system-wide expansion.

For non-archive inputs, limits are 1 MiB total input, 4,096 records (2,000 for tables, Espanso and TextExpander), 64 table columns, 1 MiB of expanded Espanso text and labels, 24 levels of plist nesting, and regular input files. XML supports dictionaries, arrays, strings, integers, finite real numbers, booleans and comments between elements. The XML replacement flag `on` accepts booleans and integer 0 or 1. An ambiguous flag rejects the file before any row is applied. DTD subsets and custom entities are unsupported. Standalone binary plists, encrypted Raycast backups, scripts and automatic undo are outside this importer.

## Alfred archives

Control imports recognize the upstream `ALFRED` line stream, with one JSON
snippet per nonempty line. A Quicklink in this stream is skipped. The
`.zip` and `.alfredsnippets` extensions require a real archive in auto mode.

Choose an Alfred archive directly in the desktop or CLI. Silex checks the ZIP directory and local headers, reads root-level JSON files in filename order, and verifies sizes and CRC-32 in memory. No archive member is written to disk. Stored files and raw DEFLATE streams are supported. The parser rejects unsafe paths, symbolic links, duplicate root names, encrypted snippets, multi-disk archives and ZIP64. Nested files and Apple metadata sidecars are ignored. The archive's optional info.plist may use XML or a binary property list with direct string values for the two affixes.

The input cap is 8 MiB. The directory can contain up to 8,192 members totaling 16 MiB of declared uncompressed data. At most 2,000 snippets can contribute up to 2 MiB of normalized output. Each JSON file is capped at 1 MiB and info.plist at 64 KiB. Synthetic tests cover both compression methods, CRC damage, every truncated prefix of a small archive, duplicate and unsafe names, UTF-16 metadata, a dry run, an append and a repeated append.
