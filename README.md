# Silex

A native Rust launcher targeting [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3) compatibility. In development.

Reference commit: `879c5aacf2e1ba1237c913aee35e36ca29a96b40`.

Use [Ohm](https://github.com/astral-experiments/ohm-rust) locally and upstream Cargo in CI. Linux builds use mold. Never use personal clipboard data or live profiles in tests.

## Run

Use the Cargo executable shipped with Ohm for local commands. Install mold on Linux.
The default build opens an egui panel using wgpu. The headless build omits the desktop dependencies.

```sh
cargo run --locked -- --demo
cargo run --locked --no-default-features -- --demo ctl search '72 F to C'
cargo run --locked --no-default-features -- ctl status
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
```

Type to search, navigate with the arrow keys and press Enter to activate.
Ctrl+K or Command+K shows actions. Escape clears a query, returns to the
root or closes the panel. For a platform-specific demo, use `--demo`.
For the same eight apps on every platform, use `--demo --synthetic-catalog`.
Both [demo catalogs](docs/demo-catalog.md) use generated data and suppress
external launches and profile writes. Explicit copy actions can still change
the system clipboard.

## Profile and automation

Set `SILEX_HOME` to a disposable directory for migration tests. The fallback
is `SWITCHBLADE_HOME` when explicitly set, then the user's .silex directory.
Never point a development instance at the only copy of a production profile.

* Add one absolute directory per line in `config/roots.txt` to index files.
* Use `clipboard add Notes` with text on stdin, then `clipboard list`.
* Use `timers start 5m` and `timers list` to track a countdown.
* Use `ext validate DIR` and `ext install DIR` for a local command pack.
* Use `plugin validate DIR` and `plugin run DIR NAME` for a sandboxed guest.
* Use `mcp` for JSON-RPC search, view changes, inspection, settings and collection queries.
* On Unix, pass `--demo --headless-daemon --socket PATH` in a private directory.
  Use `ctl --socket PATH search Safari` and `ctl --socket PATH quit`.
  The [local control protocol](docs/automation.md) accepts Silex argument arrays and supported Switchblade JSON operations.

## Verification

See [phase criteria](docs/plan.md), [reference inventory](docs/reference.json),
[search](docs/search.md), [offline answers](docs/answers.md),
[clipboard](docs/clipboard.md), [extensions](docs/extensions.md) and
[measurements](docs/performance.md). The port is incomplete. Desktop integration,
data migration and distribution still require platform testing.

## Desktop and tools

The live launcher attempts to register Ctrl+Alt+Space. Set
`SILEX_NO_HOTKEY=1` to disable registration. Change the chord in Preferences
and restart. Use a compositor binding on Wayland if registration is unavailable.
Use Quit to exit a resident panel.

| Task | Example |
| --- | --- |
| Render a synthetic panel to a new file | `silex --demo screenshot preview.png "72 F to C"` |
| Search emoji | `silex --demo ctl search :rocket:` |
| Inspect shortcut and pins | `silex settings show` |
| Add a snippet | `silex snippets set ';hello' Greeting 'Hello world'` |
| Preview an import | `silex import collection.json` |
| Review window geometry without moving a window | `silex windows plan left-half 0 0 1440 900 10 20 500 300` |
| Read system metrics | `silex monitor` |
| Read a local calendar | `silex schedule today` |
| Preview contacts | `silex --demo contacts` |
| Request a forecast | `silex weather Tokyo` |

[Verification](docs/verification.md) covers the comparison fixtures and rank proof.
[Preview packaging](docs/packaging.md) explains the unsigned archives.
[Online lookups](docs/online.md) lists the data sent on explicit requests.

## Feature guides

- [Preferences](docs/settings.md), [catalog discovery](docs/platform.md) and [window actions](docs/windows.md)
- [Collection editor](docs/editor.md), [templates](docs/productivity.md) and [migration](docs/migration.md)
- [Calendar and contacts](docs/agenda.md), [timers](docs/timers.md) and [translation](docs/translate.md)
- [Automation](docs/automation.md), [WASM host](docs/plugin.md) and [Rust guest SDK](sdk/README.md)

For Japanese text, install Noto Sans CJK on Linux. The renderer also looks for
installed CJK fonts on macOS and Windows. No fonts are downloaded at startup.

See the [command inventory](docs/coverage.md) for launcher and MCP mappings,
[inline inspection](docs/devtools.md) for developer tools, [test inventory](docs/suites.md) for upstream topics, and
[media controls](docs/media.md) for platform dependencies.
The [update rehearsal](docs/updates.md) only stages and verifies local files.

Search for **Welcome Tour** to try four examples in the launcher. Open
**Calculator History** to review or clear previously copied arithmetic.
**Processes** shows a read-only snapshot. **Import from Raycast or Alfred**
previews local export files before any confirmed changes.
