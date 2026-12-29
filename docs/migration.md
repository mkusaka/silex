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

## Supported formats

| Source | Accepted fields |
| --- | --- |
| Raycast JSON | Single objects, arrays and wrappers named snippets, quicklinks or quickLinks. Name or title, text or content, link or url, keyword or alias. |
| Alfred | A single alfredsnippet JSON object or a directory of extracted JSON files. Optional XML info.plist supplies snippetkeywordprefix and snippetkeywordsuffix. The dontautoexpand flag clears the keyword. |
| macOS replacements | Arrays or NSUserReplacementItems in JSON or XML plist. Accept shortcut and phrase, or replace and with. Disabled rows are skipped. |

Quicklinks require HTTP or HTTPS without credentials. The importer normalizes the Query placeholder and derives a missing keyword from up to 24 ASCII letters or digits of the title. Named browser overrides, unsupported placeholders and ambiguous field aliases are skipped. Snippets accept date, day, time and basic named argument templates. Unrecognized brace syntax can cause a row to be skipped. Empty snippet keywords remain searchable by name. Keywords containing whitespace or exceeding 32 UTF-16 units are rejected.

Limits are 1 MiB total input, 4,096 records, 24 levels of plist nesting, and regular input files. XML supports dictionaries, arrays, strings, integers and booleans. DTD subsets, custom entities and binary plists are unsupported. Extract an Alfred archive before selecting the directory. Encrypted Raycast backups, archives, scripts and automatic undo are outside this importer.
