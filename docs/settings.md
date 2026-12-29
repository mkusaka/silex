# Local settings

## Desktop

Open **Preferences** from the launcher. In Applications or Commands, type a name or alias, then use the arrow keys or click a row. Save an alias with Enter or **Save alias**. The item editor also lets you clear the alias, pin the item first, unpin it, change its visibility, or reset its learned usage. Hidden items remain visible here so you can restore them. If the Preferences command itself is hidden, run `silex settings unhide command:settings` while the launcher is closed.

The Shortcut tab validates and saves a global shortcut for the next launch. Ranking clears all learned preferences after confirmation. Item edits update the live session immediately. Demo edits affect only memory, and the Shortcut tab is disabled in demo mode.

The desktop tests drive egui with synthetic pointer and text events using an isolated profile. They cover filtering, alias editing, pinning, visibility, confirmation before clearing usage, saving a shortcut and avoiding writes during a demo.

## Command line

Use `silex settings show` to inspect the configured hotkey, ordered pins, aliases and hidden keys as JSON. This read creates no directories or files. The output can contain local paths. It omits usage history and clipboard data.

Use the exact stable key from a search result. Quoting is necessary for keys containing spaces.

```sh
silex settings show
silex settings alias command:clipboard cb
silex settings pin command:clipboard
silex settings pin command:emoji 1
silex settings hide command:emoji
silex settings unhide command:emoji
silex settings unpin command:emoji
silex settings unalias command:clipboard
```

Aliases are trimmed, lowercased, unique and limited to 16 UTF-8 bytes. Pins use zero-based positions and default to the front. Hiding suppresses the result while preserving its pin and alias. These settings use `config/overrides.tsv`. Unrelated settings rows are preserved.

## Global shortcut

```sh
silex settings hotkey
silex settings hotkey Ctrl+Shift+K
silex settings hotkey default
```

The desktop reads `config/hotkey.txt` on startup. The default chord is Ctrl+Alt+Space. Combine Ctrl, Alt, Shift or Super with one letter, digit, Space, Tab, Enter, Escape or F1 through F24. The editor validates syntax. The desktop requires the hotkeys feature and an available OS binding. Platform shortcut registration can still fail if the chord is reserved or in use.

## Reset learned ranking

Each command below has a wider scope than the previous one. The final command erases all learned history in `share/usage.tsv`. The overrides remain intact.

```sh
silex settings reset usage command:clipboard cb
silex settings reset usage command:clipboard
silex settings reset usage
```

The first command removes a single query affinity while preserving overall launch frequency. The second clears all learning for one key. Edits use the shared profile serializer, including its row limits and legacy conversion. Settings CLI writers take a file lock and replace each updated file atomically. Stop persistent launcher sessions before editing so older in-memory state cannot overwrite an external edit. Restart to load changes.
