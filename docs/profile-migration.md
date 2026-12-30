# Moving a Switchblade profile

Use `migrate-profile` with a trusted local copy of a Switchblade home.
Close the launcher and any background process writing to the destination.
Set `SILEX_HOME` to a separate absolute directory. Start with a dry run.
The CLI reports relative destination names, conflicts and setting counts.
It omits source paths, queries, snippets, URLs and clipboard text.

```sh
export SILEX_HOME="$DESTINATION"
silex migrate-profile "$SOURCE" --dry-run
silex migrate-profile "$SOURCE" --apply
```

The source format follows [host_store.blood](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/host/host_store.blood).
For an isolated `SWITCHBLADE_HOME`, pass the directory containing
`config` and `share`. For the standard layout, pass the directory
containing `.config/switchblade` and `.local/share/switchblade`.
A source with both configurations is ambiguous. Supply a copy containing
only the desired layout. Migration only reads named files. It never
enumerates installed applications or runs a script, extension or provider.

| Input | Default behavior |
| --- | --- |
| config/overrides.tsv | Decode v1 or v2 pins, aliases, hidden entries and settings. Escape legacy fields and normalize pin order. |
| config/glass.tsv | Preserve the original and translate supported numeric presets and Windows backdrops. |
| config/emoji-combos.tsv | Preserve named emoji runs and validate the v1 format. |
| config/emoji-favorites.tsv | Require the v1 favorites header and validate the input size. |
| config/glass-custom-1.tsv through config/glass-custom-6.tsv | Preserve saved slots with valid fill channels. Additional fields remain available for round trips. |
| config/widgets.tsv | Validate v1 widget ordering, enabled slots and price symbol. |
| config/snippets.tsv | Preserve v1 snippet templates without expanding them. |
| config/quicklinks.tsv | Preserve HTTP and HTTPS rows and deletion markers. Reject URLs containing inline credentials. |
| share/timers.tsv | Validate the timer store and preserve its deadlines. |
| share/translator.tsv | Preserve versioned language and provider preferences. |
| config/weather.tsv | Include only with `--history`. Preserve city, units and optional coordinates. |
| share/price-cache.tsv | Include only with `--history`. Validate the ticker, currency, positive price and timestamp. |
| share/weather-cache.tsv | Include only with `--history`. Validate a saved weather snapshot. No refresh occurs. |
| share/usage.tsv | Include only with `--history`. Preserve legacy S scores and U/A ranking rows. |
| share/calc-history.tsv | Include only with `--history`. Validate Calculator, Convert, Currency and Crypto entries with the same decoder as the desktop. |
| share/rates-cache.tsv | Include only with `--history`. Preserve v1 data and convert dated fiat and cryptocurrency records for offline use. |
| share/clipboard.tsv | Include only with `--history`. Require readable v2 history. External images are never opened or copied. |

### Local conversions and history

A `SWITCHBLADE_RATES_V1` export stores US dollars per currency unit.
Silex takes the reciprocal for the fiat cache and retains US dollars per
coin for crypto. Fiat needs a dated table, an original fetch time, a USD
entry equal to one and at least one other currency. Each crypto price
needs its own positive timestamp. Legacy three-column crypto rows and
zero-price placeholders remain in the original TSV only. The importer
never substitutes the migration time or contacts a provider. Existing
cache expiry rules still apply. A fiat conversion from the imported table
identifies the source as an imported Switchblade profile.

The preview lists `cache/fiat.json` and `cache/crypto.json` when applicable.
They participate in the same conflict check and rollback as the original
export. Keep the launcher closed during migration. Refreshing rates before
rollback edits a protected target and blocks the restore.

Calculator history supports at most 100 entries in a 128 KiB file.
Arithmetic expressions must still produce the recorded result. Conversion
labels and finite numeric copy values are retained without repricing.
The reader rejects control characters, backslashes, hexadecimal expressions
and long digit sequences under the same privacy rules used for recording.
Incompatible entries fail the migration before publication. Omit
`--history` to copy preferences without reading these files.

The translator maps [override tags](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/search/overrides_io.blood)
into `config/control-settings.json`. This includes appearance, icon finish and Thread, clipboard policy, search options, labs,
OpenCode model and URL, Hyperkey and disabled extension IDs. Registry
validation runs before publishing files. Unsupported keycodes, other-platform
flags, custom glass coefficients and unrecognized override rows can remain
in the source-format files without changing desktop behavior. The report
counts such rows under `preserved_only`. Credentials, plugin state, scripts,
image caches, log files, sockets, startup registration and update state are
outside the migration. Only use data you trust. Existing snippet text, URLs
and history can contain private information.

### Launcher targets and shortcuts

Migration translates known Switchblade command IDs in pins, aliases,
hidden rows and usage records. For example, `cmd:calc_history` becomes
`command:history`. Query text and unknown IDs remain unchanged.

The default import keeps H and K rows in the source-format file without
assigning global shortcuts. To import assignments, run both steps with
`--hotkeys` and review the nested `hotkeys` preview before applying.

```sh
silex migrate-profile "$SOURCE" --hotkeys --dry-run
silex migrate-profile "$SOURCE" --hotkeys --apply
```

- H rows supply an item ID, modifier bits and a hardware code. The importer
  ignores the display label. It supports applications and launcher views,
  plus recognized audio and Bluetooth device keys on macOS.
- K rows supply the summon shortcut. Both the portable names and numeric
  codes use macOS modifier semantics. On Windows, Command maps to Ctrl and
  Control maps to Super. Letters, digits, F1–F20, Return and Space with a
  primary modifier are portable. Bare function keys, arrow keys and
  unsupported target types remain inert.
- The preview counts items, indicates whether a summon shortcut was found
  and reports unsupported rows. It omits labels, chords and item IDs.
  Duplicate owners, conflicting chords, reserved shortcuts, a different
  summon binding or an exceeded binding limit block the entire apply.
  `--replace` cannot bypass these checks. Resolve assignments in a copy
  of the export or omit `--hotkeys`.
- Migration checks local settings and possible automatic fallback chords.
  It never registers a shortcut or queries the OS. Availability still
  depends on the desktop, visible catalog entries and other apps at startup.

## Conflicts and rollback

The command skips byte-identical files. A different destination file
blocks the entire apply unless you explicitly add `--replace`. That option
replaces affected TSV files in full. Typed settings and item shortcuts
retain unrelated destination entries. Repeat any flags such as `--history`
or `--hotkeys` when applying.
A dry run makes no changes. Applying reopens and validates the source,
so keep both directories stable between review and application.

Before publishing changes the command saves a private local
`profile-rollback-v1.json` containing previous file contents and the
SHA-256 of each proposed replacement. Keep this file private. It may
contain plaintext history. Each file is replaced atomically. If the
process stops partway through, the journal covers files already changed
and files still at their original values.

- Run `silex migrate-profile --rollback` to restore overwritten files and
  remove newly created ones. All target contents are checked before the
  first restoration. A later edit to a migrated file blocks rollback.
- Run `silex migrate-profile --finalize` to keep the current files and
  discard the backup. Finalization cannot be undone.

Only one backup can be active. The migration lock serializes migrations.
Ordinary application writers do not acquire that lock. The lock file and
empty directories may remain after rollback. Input and previous files
are bounded to 8 MiB each, selected inputs to 32 MiB and the serialized
backup to 64 MiB. Use UTF-8 regular files and real configuration directories.

Tests use disposable profiles in both layouts, verify translated values,
simulate post-import edits and check dry runs, conflict refusal, idempotent
application, rollback, finalization, invalid records and symlink rejection.
