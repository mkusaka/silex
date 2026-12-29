# Local extensions

Silex reads a subset of [Switchblade schema 1](https://github.com/anomalyco/switchblade/blob/v0.1.3/docs/EXTENSIONS.md). Use a local directory containing `switchblade.toml`, or pass the manifest path directly.

```toml
schema = 1
slug = "docs"
title = "Documentation"

[[commands]]
name = "find"
title = "Find documentation"
arg = "Topic"
url = "https://example.org/?q={query}"
```

```sh
silex ext validate ./switchblade.toml
silex ext install ./switchblade.toml
silex ext list
silex ext inspect docs
silex ext disable ext:docs/find
silex ext enable docs/find
silex ext icons --json
silex ext remove docs
```

## Registry

A schema 1 install copies only the validated manifest. An ABI 1 schema 2 install also checks and copies its WebAssembly module using the [plugin loader](plugin.md). Neither starts the command or replaces an existing pack. Remove moves an installed directory to `config/extensions-removed` and preserves its data. A restart or Reload Scripts refreshes launcher search.

Discovery reads the following sources in priority order.

1. Profile `config/extensions/<slug>/switchblade.toml`, with `manifest.toml` as an alternate file name
2. Profile `config/providers.d/*.toml`
3. System providers in the Silex providers directory on Linux and macOS
4. Application sidecars named `*.desktop.switchblade.toml` or `Contents/Resources/switchblade.toml`
5. Bundled integrations for installed apps or tools, plus the AI Commands pack

The six bundled manifests and 230 symbol names are derived from Switchblade v0.1.3, distributed under the [MIT license](../LICENSE). AI Commands work independently of installed apps. Hex and Deadbolt depend on a matching app or command. Spotify, CleanShot X and Speedtest are macOS integrations. Search by title, pack, alias or keyword. A user pack with the same slug takes precedence. Use `ext disable SLUG` for a pack or `ext disable SLUG/COMMAND` for one command. A command remains disabled when its parent is re-enabled. These switches apply to schema 1.

## Review and execution

The launcher stages the selected command. Review the complete URL, direct argument array, AppleScript invocation or AI request before pressing the action button. The CLI lists metadata without printing target values. The panel accepts text supplied by the user for selection and clipboard placeholders. It displays paste-mode results with an explicit copy action. No extension command arguments or selected text enter launch history.

- URL values use RFC 3986 escaping. HTTP and HTTPS hosts must be fixed. CleanShot and Hex deep links also work on macOS.
- A single named argument or `arg` shorthand can be required or optional. An empty optional argument removes the standalone placeholder and its preceding long flag. Inserted text stays literal.
- Commands execute directly, with a restricted environment, a two-minute deadline and a 1 MiB output limit. AppleScript runs on macOS. These programs have the user's native permissions. Only run reviewed, trusted packs.
- Prompt commands use the [configured provider](services.md). Explicit models override the saved default for that request. Selection or clipboard input is appended when the template has no matching placeholder. Date expansion uses local calendar time.
- The manifest limit is 1 MiB. App sidecars currently contribute only ordinary web links. Signature verification, remote installation, automatic selection capture, replacement of selected text and streaming Speedtest progress remain outside this implementation.

The offline tests parse all six starter packs, check precedence, toggles and archival, verify one-pass substitutions and model selection, and pass literal arguments to a local printf process on Unix.

## Create a Rust plugin

Run `silex ext new hello --dir ./examples` to generate a self-contained Rust guest, ABI manifest, dependency-free SDK source and license. This operation never downloads dependencies, builds the module or starts a guest. In the generated folder, use the local Ohm distribution with the WebAssembly standard library.

```sh
cargo build --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/plugin.wasm .
silex ext validate .
silex ext install .
```
