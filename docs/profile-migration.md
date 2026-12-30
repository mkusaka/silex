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
| config/window-layouts.tsv | Validate saved names, bundle ordinals, display indices and normalized rectangles before copying. |
| config/gif.tsv | Import the conversion size only. Keep the destination library path and ignore source paths. |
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
| share/clipboard.tsv | Include only with `--history`. Require readable v2 history. External image paths stay inert unless you also request `--images`. |

The GIF importer takes the last valid upstream `max_kb` value. It skips
sizes outside the local conversion range of 64–16,384 KiB. With an existing
destination file, a changed limit requires `--replace`. The importer appends
the new limit and preserves the destination's previous settings. It never
follows the source library path, opens media or copies the GIF index.
The machine-specific application cache (`catalog.tsv`) is also excluded.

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
into `config/control-settings.json`. It covers 41 of the 43 registry
keys when shortcut migration is enabled. The two exceptions are login
registration and OpenCode password presence. Neither comes from the
profile. Credentials, plugin state, scripts, image caches, logs, sockets
and update state are outside the migration. Only use data you trust.
Existing snippet text, URLs and history can contain private information.

### Preference compatibility

The reader starts with v2 escaping for headerless exports whose first
data row has a known tag. It skips comments and blank lines, accepts
CRLF and honors v1 and v2 markers between sections. A declared unknown
version or unrecognized headerless file stops the import. The differential
suite includes three legacy profiles with rollback checks.

The [saved preference decoder](../src/profile_migration/preferences.rs)
uses the same defaults as v0.1.3 for unknown numeric selections.
Accent falls back to Sapphire, appearance to System and scale to Default.
Clipboard limits fall back to three months, 2,000 items and 512 MiB.
Enter defaults to paste. Invalid window gaps become zero. Unsupported
currency strings and the reserved codes XXX and XTS resolve to USD.
These conversions apply to imports only. The differential suite compares
eight additional profiles, including numeric overflow, extra columns,
case normalization and legacy icon suffixes, then checks rollback.

Migration validates each active boolean flag before it can change a
destination setting. Only `0` and `1` are accepted, even when a later row
would override the malformed value. Switchblade v0.1.3 treats most other
strings as enabled. In particular a typo could otherwise turn on clipboard
history, file search or snippet expansion. The other platform's `Q` or
`QW` flag remains an inert TSV row. Hyperkey has its own field decoder.

Alias rows replay in source order. A later assignment of the same
case-normalized alias takes ownership. An empty alias or one over 16
UTF-8 bytes clears that item's previous binding. Interactive edits
still reject an alias held by another item.

Hidden entries must decode to a key that `settings unhide` can accept.
A missing prefix, blank target or extra column rejects the migration
before publication. Escaped tabs, line breaks and carriage returns in
application and file names are preserved. The removal commands
`settings unhide`, `settings unpin` and `settings unalias` accept those
decoded names. Legacy literal backslashes remain literal.
Unknown but well-formed item IDs can still be restored when their app or
extension becomes available.

| Source rows | Behavior |
| --- | --- |
| D, B, MN, S, CT, U, HK | Retain the flags and Hyperkey fields. Migration does not change login, permissions, updates, notifications or keyboard remapping. Native effects depend on platform support. |
| C, AP, N, Y, Z, WG | Translate color, appearance, icon finish, Thread and scale. Clamp window gaps to 64 points. |
| Q, QW | Import QW on Windows and Q elsewhere. Preserve the other platform's row. |
| V, CS, FS, IS, DC, LP, R, M, MB, E | Translate clipboard and search policy, currency and numeric limits. Built-in sensitive-source filtering remains active. |
| I, J | Trim and deduplicate exclusions. Lowercase app names. Strip tab and newline escapes from patterns. Reject oversized lists instead of silently dropping exclusions. |
| F, L, T, G, GM, FB | Translate panel mode, motion, type labels, autocomplete, GIF mode and ordered unique fallbacks. An explicit empty FB disables fallbacks. |
| XE | Retain disabled extension IDs with a nonempty `ext:` prefix and target. Unscoped names stay inert in the TSV. Either a whole pack or one exact command can be disabled. |
| O, AM | Validate endpoints and models offline using the same rules as the client. Remote plain HTTP and credential-bearing URLs fail before publication. |
| W, CO | Preserve first-run and contacts markers in the TSV. An existing profile suppresses the first-run tour. CO does not grant contacts access. |

Glass ID 0 uses the active fill. IDs 4–9 select custom slots 1–6.
IDs 12–15 are retired and resolve to Dusk. Saved IDs are unsigned decimal
integers, with leading zeros or a plus sign allowed. Unknown IDs, preset
names and malformed values select the active custom fill. Even a trailing
carriage return makes an ID malformed. Backdrop names ignore case and
surrounding whitespace. Blur maps to Acrylic, Off to None and unknown
names to Auto. Only rows with two fields affect these settings. The last
such row for each key wins. Migration retains the original file byte
for byte. The public preset list still contains only the five built-ins.

Active custom fills start with RGB (14, 14, 14) and opacity 0.80. Missing
or malformed channels keep the previous value. Unsigned RGB values above
255 saturate at 255. The desktop displays a minimum alpha of 128/255.
The six editable slot files still require complete, valid fill channels
before import. Extra compositor coefficients stay in the
TSV. Unsupported shortcuts, markers, other-platform flags and unknown
rows contribute to `preserved_only`.

The [synthetic fixture](../tests/fixtures/profile) records the output
of the Linux v0.1.3 configuration CLI. The integration test compares
every registry value after restarting the candidate. To repeat the
comparison against both executables, including every saved glass ID,
run the following with disposable homes created by the script.

```sh
python3 tools/profile_differential.py "$REFERENCE" "$SILEX"
```

Before the settings matrix, the script compares 24 offline shortcut edits
including aliases, function keys and punctuation. It migrates the 23
non-automatic preferences from the reference, checks the saved value and
rolls back after each one. Seven additional profiles pair numeric summon
codes with an independently checked item shortcut. No global shortcut is
registered.

The script also imports a synthetic mixed export
with the reference launcher. It migrates both collections, compares their
bytes, verifies both lists and four searches, then rolls back and checks
that the original profile is unchanged.

The first comparison found four differences. Repeated fallbacks and
patterns survived, ignored app names retained their case and duplicate
entries, and an OpenCode URL retained its trailing slash. Normalizing
those values during import produced 731 matches across 17 profiles and
43 settings per profile. Seven more profiles exercise incomplete, unknown
and extended Hyperkey fields. The reader defaults each field independently
and ignores trailing columns. All 1,032 settings matched in the expanded run.
Twelve additional glass fixtures exercise malformed fields, duplicate
keys, aliases, line endings and rollback of the original TSV. All 36 profiles
matched across 1,548 settings. The scalar and legacy suites independently
exercise eight numeric edge cases and three older file headers.
These checks cover stored preferences. They
do not exercise desktop registration or native effects.

### Launcher targets and shortcuts

Migration translates all 113 command IDs in the combined
v0.1.3 catalog for pins, aliases, hidden rows and usage records.

The [explicit mapping](../src/profile_migration/commands.rs) distinguishes
31 launcher views from 82 other commands. For example, `cmd:calc_history`
becomes `command:history`, which opens a launcher view. Only those 31
views can receive imported command shortcuts. Migration never runs
a command.

Eleven scoped legacy IDs from the bundled Hex and CleanShot manifests
map to their canonical extension commands in pins, aliases, hidden
entries and usage records. When both IDs have aliases, the canonical
alias wins. The importer uses an [explicit table](../src/profile_migration/legacy_extensions.rs).
It never reads installed manifests, migrates arbitrary script IDs or
assigns extension shortcuts. Unrecognized IDs and disabled-extension
settings remain unchanged.

Quicklink and keyword-based snippet IDs map to their catalog rows. Usage and fallback records keep the `ql:` prefix.
Query text, unknown IDs and keywordless snippet fingerprints remain
unchanged. Keywordless snippets lack a matching catalog key.

The default import keeps H and K rows in the source-format file without
assigning global shortcuts. To import assignments, run both steps with
`--hotkeys` and review the nested `hotkeys` preview before applying.

```sh
silex migrate-profile "$SOURCE" --hotkeys --dry-run
silex migrate-profile "$SOURCE" --hotkeys --apply
```

- H rows supply an item ID, modifier bits and a hardware code. The importer
  ignores the display label. It supports applications, launcher views,
  named snippets and recognized audio and Bluetooth device keys on macOS.
  A snippet needs exactly one matching trigger in the exported collection.
  Silex restores its original case. Missing, duplicate and fingerprint-only
  owners count as unsupported. A matching destination trigger alone cannot
  authorize an assignment. Quicklinks, scripts and extensions stay inert.
- K rows supply the summon shortcut. Both the portable names and numeric
  codes use macOS modifier semantics. On Windows, Command maps to Ctrl and
  Control maps to Super. Letters, digits, US punctuation, Space, Return,
  arrows, Home, End, Page Up, Page Down, Backspace and Delete require a
  primary modifier. F1 through F20 also accept no modifiers or Shift
  alone. Hyper combines Control, Option and Command. Shift is independent.
  The dedicated keypad Enter alias and unsupported targets remain inert.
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
replaces affected TSV files in full, except for the GIF settings merge.
Typed settings and item shortcuts retain unrelated destination entries. Repeat any flags such as `--history`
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

### Checkout line endings

The saved glass preset parser treats a trailing carriage return as part of
the numeric field. A Windows checkout with automatic CRLF conversion
changed the LF fixture for preset 10 from mist to custom. Git now preserves
LF in the tracked TSV files. A separate test supplies literal CRLF bytes
and still expects custom. This keeps actual imported profiles independent
of repository checkout settings.

### Including saved PNGs

Use `migrate-profile SOURCE --history --images --dry-run` before adding
`--apply`. This reads the copied profile's `share/clip-images` directory
(or its standard-layout equivalent). It never follows the directory
portion of an image path stored in history. Copy the PNGs alongside
`clipboard.tsv` before migrating a profile from another machine.

The importer requires the reference filename `clip-<16 lowercase hex digits>.png`
and checks the macOS SHA-256 prefix or Linux/Windows FNV-1a name against
the file. It checks the PNG header, dimensions and any recorded byte
count. Missing or inconsistent files abort the preview or apply step.
The report contains the number of converted images and no image paths.

The same rollback journal covers the converted history. The first
ordinary clipboard save moves the inline bytes to the managed image
directory. Each source image must fit the 4 MiB image limit. The encoded
history must fit the existing 8 MiB migration limit. If it exceeds that
limit, omitting `--images` imports history without copying the files.
