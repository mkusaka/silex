# Demo application catalogs

The launcher uses two isolated application catalogs for demonstrations and
screenshots. Neither catalog reads installed applications or personal ranking
data. The identifiers in both are logical names such as `app:Terminal.app`.
They never point at a user's home directory or a real executable.

| Invocation | Applications | Initial pins |
|---|---:|---|
| `--demo` on Linux | 12 | Safari, Ghostty |
| `--demo` on macOS | 13 including Finder | Safari, Ghostty |
| `--demo` on Windows | 12 | Microsoft Edge, Windows Terminal |
| `--demo --synthetic-catalog` on any platform | 8 | Notes, Terminal |

Use `silex --demo ctl inspect` to inspect the platform demo. Add
`--synthetic-catalog` before `ctl` to match the fixed screenshot fixture.
The flag also enables demo isolation when used on its own. Both argument
orders select the same fixture. The comparison runner explicitly selects
the fixed catalog on both sides so the first two rows remain comparable.

Platform demos include the terminal alias `gt` or `wt` on Windows, `cb`
for Clipboard, `repo` for GitHub, `bye` for Email Sign-off and `myip` for
Copy Local IP. The fixed catalog has no aliases. Both variants include the
six starter snippets and four script previews. Scripts have no backing
file and cannot run, even if a real profile contains a matching filename.
Snippet templates remain in memory and previewing a script never reads
the clipboard. Offline `ctl search` without demo flags
continues to use the independent command and setting inventory.

The v0.1.3 source selects these catalogs in `src/boot.blood`, with application
metadata in `src/search/catalog.blood` and pin defaults in
`src/search/overrides.blood`. The CLI regression in `tests/dev_session.rs`
checks that inspection is read-only. Unit tests in `src/reindex/demo.rs`
exercise all four fixtures independently of the build platform.

## Desktop isolation

The v0.1.3 `AppDemo` service layer accepts simulated clipboard writes and
returns empty reads. In the interactive Silex demo, widgets can still emit
copy intents for previews. The desktop adapter discards text, image and
URL commands before the window backend handles them. Paste text supplied
by the window backend is discarded before it reaches widgets. The
Clipboard shortcut keeps its navigation event without the payload.
This does not prevent the window backend itself from receiving paste data.

Window navigation and explicit development session controls remain available.
Tests drive egui without a window or an OS clipboard and compare live and
demo command queues.
