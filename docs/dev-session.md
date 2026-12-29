# Development sessions

Use an isolated `SILEX_HOME` and made-up queries. A named session uses the
synthetic app catalog and sample clipboard, even after a restart. The
`--synthetic-catalog` flag selects the same profile as `--demo`.

```sh
silex --demo --dev-session search set root Notes 2 0
silex --demo --dev-session search inspect
silex --demo --dev-session search
silex --demo --dev-session search clear
```

The first command seeds a search with the caret after “No” and row zero
selected. The second reports mode, byte count, caret, selection, geometry
summary and the number of matches in the launcher catalog. The third
opens the desktop. Close it before clearing the session. The command
accepts a UTF-8 byte offset and zero-based result index. A caret inside
a character rounds down to the nearest boundary. The desktop clamps
selection to the filtered list, including the separate sample clipboard.

## Storage and privacy

Session names use 1–64 ASCII letters, digits, underscores or hyphens.
The only state file is `dev-sessions/session-NAME.tsv` inside the chosen
profile. This intentionally avoids a caller-supplied destination path.
Version 1 uses escaped TSV, logical points with two decimal places and
paired window coordinates. Writes use a private temporary file and rename.
Changes settle for 100 ms before writing. Closing the application normally
flushes pending changes. Abrupt process termination can lose the latest edit.

This is opt-in local development state. Neither ordinary startup nor regular
demo mode records a session. Only launcher, app, file, emoji, calculator
and clipboard search fields can persist text. Filters discard URLs, paths,
long identifiers, long digit sequences and some common credential labels.
These checks cannot detect every secret. **Use synthetic input only.** The
saved query is plaintext. CLI reports omit it. The session commands open
no listener and execute no result.

## Compatibility

The launcher restores search state, selection, scroll and panel geometry.
Clipboard restores its filter, query, selection and scroll. Other panels
restore their mode without private forms. The desktop respects its 280-point
minimum height. A hidden snapshot opens inactive so the demo remains
reachable without a global shortcut. Window placement depends on the
compositor. The codec retains the upstream knobs flag. There is no Metal
shader reload command in this renderer.

Tests cover TSV escaping, Unicode carets, negative coordinates, deferred
writes, cancellation, exit flush, synthetic catalogs, profile separation,
CLI restarts, and typing into restored launcher and clipboard fields.
