# Local extensions

Silex reads a subset of [Switchblade schema 1](https://github.com/anomalyco/switchblade/blob/v0.1.3/docs/EXTENSIONS.md). Use a local directory containing `switchblade.toml`, or pass the manifest path directly.

```toml
schema = 1
slug = "docs-demo"
title = "Documentation"

[[commands]]
name = "find"
title = "Find documentation"
arg = "Topic"
url = "https://example.org/?q={query}"
```

Save the example as `switchblade.toml` and run these commands in that directory.
The subshell uses a disposable profile. The first listing includes the
installed pack. The demo listing shows only the platform fixtures.

```sh
(
  set -eu
  SILEX_HOME=$(mktemp -d)
  export SILEX_HOME
  silex ext validate ./switchblade.toml
  silex ext install ./switchblade.toml --yes
  silex ext list
  silex ctl extensions list --demo --json
  silex ext inspect docs-demo
  silex ext disable ext:docs-demo/find
  silex ext enable docs-demo/find
  silex ext icons --json
  silex ext remove docs-demo
)
```

`ext inspect` treats an existing path as a local pack. To inspect an
installed slug, run it where no file or directory has that name.

## Install and remove local packs

Use `ext` or `extensions` with the optional `ctl` prefix for `new`, `install`,
`remove`, `validate`, `list`, `icons` and `logs` without a socket. Use `ext`
for `inspect`, `enable` and `disable`. Creation, installation and removal are
local operations. Demo mode refuses all three. Use a slug of
1 to 64 lowercase ASCII letters, digits, underscores or hyphens beginning
with a letter or digit.

`ext install DIR` reviews the local manifest and validates the compiled module
for schema 2. The summary includes the slug, schema and command count.
For schema 1 it lists each command name and target kind, with a notice for
sensitive packs. For schema 2 it names requested capabilities without their
values. Inspect the manifest itself for destinations and scopes. The summary
omits command payloads, URLs and machine paths.

Interactive installation asks for confirmation. With noninteractive stdin,
the installer prints the summary and exits with status 1 unless you pass
`--yes` or `-y`. Declining leaves the source untouched and creates no profile
files. Approval installs the pack. Storage and Root access have
[separate grants](plugin.md#permission-boundaries). Installation
uses the same bytes that were checked. The installer writes all files to a
private staging directory outside the catalog and renames it into place.
A write failure leaves no partially installed package. A process crash can
leave an unlisted staging directory. Existing installations are preserved.

`ext remove SLUG` archives the package and retains its private data. To
also remove the plugin's key-value store, grants, diagnostics and matching
legacy private data, use `ext remove SLUG --purge`. This only applies to an
installed package. The purge checks file types before archiving and rejects
links in the data locations. The package archive remains available. A
filesystem failure after archival may leave some data in place.

Installation, removal, grant changes, store requests and log snapshots share
a per-slug advisory lock. A concurrent operation can report a busy extension.
Log snapshots are best effort and are skipped on contention. Silex retains
lock files across removals and records an archive identifier under
`config/.extension-<slug>.generation` before purging data. Sessions check both
the identifier and the active installation directory before writing state.
A session opened from a fallback directory must also be reopened after a
higher-priority installation is removed. A fresh session with identical
manifest and module bytes can reuse retained grants after ordinary removal.
After a purge, grant access again from a fresh session. These guarantees cover cooperating Silex
processes. Avoid editing the profile externally during these operations.

## Registry

`ext help` and `extensions --help` list the public commands. `ext icons` prints
one name per line. The JSON form returns the ordered names under
`data.icons` and their count under `data.count`, with or without `ctl`.

Bare `silex ext` and `silex ext list` print one tab-separated line per command
with its key, title, source and target kind. Use `ext list --json` for
`data.packs` and `data.commands`. Each pack includes its command count and a
logical manifest identifier such as `user:docs-demo`. WebAssembly entries use
the slug as the pack title, the target `wasm` and the tint `accent`.

The live list reflects discovered packs, including disabled commands.
Use `ext inspect SLUG` for enabled flags. Membership depends on the local
profile, available applications and tools. `ext list --demo` ignores all
three. Its fixtures include Hex, Deadbolt and AI Commands on every platform.
macOS also includes CleanShot X, Spotify and Speedtest.

A schema 1 install copies only the validated manifest. An ABI 1 schema 2
install also copies its checked WebAssembly module using the
[plugin loader](plugin.md). Neither starts a command. Removal moves the
installed directory to `config/extensions-removed`. A restart or Reload
Scripts refreshes launcher search.

Discovery reads the following sources in priority order.

1. Profile `config/extensions/<slug>/switchblade.toml`, with `manifest.toml` as an alternate file name
2. Profile `config/providers.d/*.toml`
3. System providers in the Silex providers directory on Linux and macOS
4. Application sidecars named `*.desktop.switchblade.toml` or `Contents/Resources/switchblade.toml`
5. Bundled integrations for installed apps or tools, plus the AI Commands pack

The six bundled manifests and 230 symbol names are derived from Switchblade v0.1.3, distributed under the [MIT license](../LICENSE). AI Commands work independently of installed apps. Hex and Deadbolt depend on a matching app or command. Spotify and CleanShot X require macOS. Speedtest requires Apple networkQuality or a locally installed speedtest executable. Search by title, pack, alias or keyword. A user pack with the same slug takes precedence. Use `ext disable SLUG` for a pack or `ext disable SLUG/COMMAND` for one command. A command remains disabled when its parent is re-enabled. These switches apply to both schema 1 packs and schema 2 WASM plugins. Disabled commands remain visible in the CLI inspection output. A newly opened plugin session checks the switches before loading a guest. Close active sessions to release them.

## Manifest diagnostics

Use `silex ext validate DIR` or `silex ctl extensions validate FILE --json`.
The report gives a command count and warnings on success, or diagnostics
on failure. Invalid manifests return exit status 1. Missing arguments
return 2. Passing a directory looks for `switchblade.toml` first. The
report identifies the manifest by a logical filename to avoid including
machine paths in test output. Unknown icon names are warnings. Validation
rejects unknown root and command keys, symbolic links, empty or oversized
files, and world-writable files on Unix. The validator checks argument,
capability, memory budget and widget field types. For schema 2, memory
budgets must be 16 to 64 MiB and widgets need a refresh interval of at least
60 seconds. Line hints assume conventional table headers. Host-specific
rejections can use the generic
`ext.manifest.invalid` code.

Manifest aliases include `id` for the pack slug, `name` for its title, and
`id` or `slug` for a command name. For one inline argument, `argument` and
`arg` both take a placeholder string. An argument table can use `title` for
its placeholder and `required = false` for an optional argument.

Validation checks manifest declarations without installing anything or
loading guest code. Use `silex plugin validate DIR` to check a compiled
WebAssembly module. Installation still verifies the binary.

## Review and execution

The launcher stages the selected command. Review the complete URL, direct argument array, AppleScript invocation or AI request before pressing the action button. The CLI lists metadata without printing target values. The panel accepts text supplied by the user for selection and clipboard placeholders. It displays paste-mode results with an explicit copy action. No extension command arguments or selected text enter launch history.

- URL values use RFC 3986 escaping. HTTP and HTTPS hosts must be fixed. CleanShot and Hex deep links also work on macOS.
- A single named argument or `arg` shorthand can be required or optional. An empty optional argument removes the standalone placeholder and its preceding long flag. Inserted text stays literal.
- Commands execute directly, with a restricted environment, a two-minute deadline and a 1 MiB output limit. AppleScript runs on macOS. These programs have the user's native permissions. Only run reviewed, trusted packs.
- Prompt commands use the [configured provider](services.md). Explicit models override the saved default for that request. Selection or clipboard input is appended when the template has no matching placeholder. Date expansion uses local calendar time.
- The manifest limit is 1 MiB. App sidecars currently contribute only ordinary web links. Signature verification, remote installation, automatic selection capture, and replacement of selected text remain outside this implementation.

The offline tests parse all six starter packs, check precedence, toggles and archival, verify one-pass substitutions and model selection, and pass literal arguments to a local printf process on Unix.

## Create a Rust plugin

Run `silex ext new hello --dir ./examples` to generate a self-contained Rust guest, ABI manifest, lockfile, dependency-free SDK source and license. This operation never downloads dependencies, builds the module or starts a guest. With the WebAssembly standard library installed, use the Cargo executable shipped with Ohm. The following offline check assumes the default target directory and Silex on your PATH.

```sh
(
  set -eu
  cd examples/hello
  SILEX_HOME=$(mktemp -d)
  export SILEX_HOME
  silex ext validate .
  cargo build --locked --offline --target wasm32-unknown-unknown --release
  cp target/wasm32-unknown-unknown/release/plugin.wasm .
  silex plugin validate .
  silex plugin run . hello
  silex ext install . --yes
  silex ext inspect hello
)
```

The generated `hello` command requests only a notification. The one-shot
run returns a toast preview. The [SDK smoke example](../sdk/README.md)
also requests clipboard output and records a completion marker.

## Speedtest

Open **Run Speedtest** and choose **Run speed test**. The test uses internet bandwidth. Review the installed tool’s terms before running. Silex prefers Apple networkQuality on macOS and otherwise uses the first speedtest binary in an absolute PATH directory. Only a help probe selects Apple JSON progress mode. Silex passes no automatic license acceptance flags.

The panel displays download and upload throughput in Mbps and idle latency in milliseconds. Progress readings are provisional. A successful exit must include at least one final measurement. Missing values remain blank. Use the platform shortcut for R to rerun or C to copy final metrics. The launcher excludes addresses, endpoint names, ISP fields, jitter and loaded latency from the summary. Cancellation ends the child process. Leaving the panel also cancels the test. A two-minute deadline and 1 MiB output cap apply.

The Speed Test demo displays the reference fixture with synthetic network and server labels. Run Again replays synthetic readings. No shortcut initiates a real test or changes the clipboard. The idle, start, running, partial, Ookla and failed scenes use the same offline code path. In the live panel, the three readings use the same download, upload and latency icons.

Tests parse synthetic Apple progress and final records, legacy terminal updates, and Python and Ookla summaries. They never launch a speed test.
