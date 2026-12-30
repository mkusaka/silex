# Automation

Run `silex mcp` for newline-delimited JSON-RPC on standard input and output.
Use a disposable SILEX_HOME when testing. Each process owns its launcher
state. It does not attach to a running GUI. A desktop that was already open
needs a restart to see edits.

The stdio handshake advertises MCP `2024-11-05`, the protocol version
returned by the pinned v0.1.3 executable. Discovery keeps its 24 tool
names, order and input schemas. Neither inventory includes a separate
`annotations` field. Silex reports its own server identity and describes
the supported operations in its own words. In particular, `inspect`
returns rows and a mode, and `screenshot` reports the output path and
dimensions. Neither operation promises a GPU layout audit.

Each stdio request can contain up to 16 MiB before its line ending.
Blank lines and notifications produce no response. An oversized frame
produces error `-32600` and malformed UTF-8 or JSON produces `-32700`.
The next frame remains readable. Unknown methods return `-32601`.
Unknown tools and invalid tool arguments return `-32602` before dispatch.
A rejected operation after dispatch returns `result.isError = true`
with the control response encoded in a single text item.

The MCP adapter treats null optional fields as omitted and checks
numeric limits and numeric setting values as exact unsigned 32-bit
integers. This accepts `1e2` and rejects fractional values, including
those close enough to round to an integer in floating-point arithmetic.
The socket decoder retains its separate argument validation and frame
limit.

Run `python3 -B tools/mcp_differential.py REFERENCE SILEX` to compare
32 replies for discovery, handshake, framing, error envelopes and
synthetic configuration requests. The comparison checks the server
name, version and tool descriptions for presence, then compares the
remaining metadata and decoded control responses in order.

The tools use the upstream switchblade_ prefix. Discovery via tools/list
returns the accepted fields. Status, inspect, switch_mode, search, config_get,
config_list, snippets_list and quicklinks_list are available. The add and
remove operations for snippets and quicklinks update the local profile and
refresh the session catalog. Demo sessions reject these writes. Snippet creation accepts an optional keyword. Quicklink writes accept orig_keyword for renaming and store symbol and app metadata. Activation currently uses the default browser.

Example requests for a disposable profile

```jsonl
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_snippets_add","arguments":{"name":"Hello","keyword":";hi","content":"Hello!"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"switchblade_snippets_list"}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"switchblade_snippets_remove","arguments":{"keyword":";hi"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"switchblade_config_set","arguments":{"key":"hotkey","value":"Ctrl+Shift+K"}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"switchblade_config_reset","arguments":{"key":"hotkey"}}}
```

Use the [typed registry](settings.md) or the legacy `hotkey` alias. Changes report the previous value,
the resulting value and whether it changed. A reset restores
`Ctrl+Alt+Space`. The global shortcut takes effect on the next desktop launch.

`switchblade_import` requires an absolute local export `path` and supports optional `format` and `dry_run`. Omitting `dry_run` applies changes. Send `true` first and review the accepted and skipped rows. Send
`false` with the same path to apply the import and refresh the current session.
Demo sessions reject configuration edits and both import variants.

Keep logs private. Search and collection results can include local paths,
snippet text and personal URLs. Use the AF_UNIX socket only inside a private
directory. A process with access to it can modify collections.

## Offline control commands

Run `silex ctl`, `silex ctl help` or `silex ctl --help` for command help.
The `config`, `import`, `opencode-url` and `ai-model` topics accept `help`,
`-h` and `--help`. Help is local even when a socket is specified. The short
usage messages for `snippets` and `quicklinks` go to standard error with
exit status 2, matching the reference. Invalid control syntax for imports,
quicklinks and snippets follows this convention even with an explicit socket.
The CLI omits unrecognized flags and values from diagnostics. Valid requests
that fail during processing, such as a missing import file, still produce a
JSON error with exit status 1. MCP may intentionally clear metadata with an
empty string. Named quicklink options on the CLI require a nonempty value.

Session commands accept `inspect --mode MODE`, `mode MODE --reveal`,
`run COMMAND --reveal`, `toast MESSAGE --reveal` and
`logs [--limit N] [--clear]`. Use `open silex://mode/emoji` to resolve a
navigation link. A standalone invocation creates a fresh session. Use
`ctl --socket PATH` to read prior log entries or reveal an existing panel.
The `open`, `open_url` and `open-url` operations accept exactly one
navigation URL. The reply contains only `outcome`, `mode` and `visible`.
It reports session visibility. A desktop connected to that session
reveals its panel, applies any query to the editor and selects a requested
settings tab. In a headless session, visibility is logical state only.
For example, `silex://search?q=c++` preserves both plus signs. A query
never presses Enter or executes a command. The control path accepts built-in
navigation commands such as `silex://command/emoji`. It rejects Clipboard,
Paste Deck and commands that would run or stage an action. A failed request leaves the
previous mode and visibility intact. The separate offline JSON interface
continues to reject URL operations.

An empty inspection mode in a socket request selects the current view.
For a socket log request, a limit of zero selects the default 50 entries.
The named CLI rejects a missing mode value, invalid log count or repeated
log or save option before dispatch. The reference client accepts repeated
log options and defaults invalid log counts to 50. Search text and snippet
content keep literal `--reveal` words.

The `active-tab` command can return a private URL and page title.
`quicklinks save-tab [--keyword K] [--name N]` writes to the profile.
In demo mode the browser data is synthetic and the save command fails.
For per-extension diagnostics use `ext logs <slug>`. [Plugin snapshots](plugin.md)
exclude free-form messages. Shader reload uses the launcher's configured
shader directory. The reference's native library reload command and setting
OpenCode passwords via command-line arguments remain unsupported.

Plain `ctl status`, typed config and collection commands read the target
profile without building an application or file catalog. Offline status
reports the local build version, `running: false` and counts for
quicklinks and snippets. A count is null if the store is unreadable.
Use an explicit socket to inspect a running session.

The plain commands `status`, `state`, `commands`, `search QUERY`,
`snippets`, `quicklinks` and `opencode-url` also accept the spelling without `ctl`.
The endpoint alias uses the same offline URL validation and never contacts
a server. Use `opencode-url get` to read the active endpoint, `opencode-url set URL`
to configure an HTTP or HTTPS endpoint and `opencode-url reset` to clear it.
User information, queries and fragments are rejected. The read-only
`commands`, `state` and `status` verbs ignore extra arguments, including help
flags, matching the reference. Put `--socket PATH` before the verb to select a
running session.
Use `snippets list --json` or `quicklinks list --json` to request a
control envelope explicitly. The standalone editor syntax is unchanged.
After `ctl snippets list` or `ctl quicklinks list`, extra words are ignored.
Missing socket and screenshot paths produce a usage error with exit status 2.
Configuration syntax is checked before connecting to a socket.

Named offline searches return up to 12 rows by default. Use
`silex ctl search window --limit 2` to request two rows. Silex recognizes
the final `--limit N` pair only when N parses as an unsigned integer.
Missing, negative or nonnumeric values remain part of the query.
To search for the literal words `--limit 2`, pass them as a single quoted
argument.
For a running session, `mcp --socket PATH` and `ctl mcp --socket PATH`
send standard input requests to the same socket as `--socket PATH mcp`.
Omitting the path after this flag is an error. The object protocol accepts
`ai_model` and `ai-model` with a get, set or reset action. Editing still
requires a writable session. Both `ext icons --json` and `ctl extensions icons --json`
return the count and names in the data object. Omit `--json` for newline-separated names.

### Offline JSON requests

On Unix and Windows, pass a single JSON object after `ctl` to use the
same request validation as the local socket. Without a socket, the allowed
operations are `status`, `state`, `commands`, `search`, `config.list`,
`config.get`, `config.set`, `config.reset`, and the `list`, `add` and
`remove` operations on `snippets` and `quicklinks`. The object form accepts
typed setting values and cannot trigger native actions. Use named commands
for imports and the legacy hotkey alias. A rejected JSON request returns
an error object on standard output and exit status 1.

```sh
(
  set -eu
  SILEX_HOME=$(mktemp -d)
  export SILEX_HOME
  silex ctl '{"op":"search","query":"weather","limit":1}'
  silex ctl '{"op":"config.set","key":"window_gaps","value":9}'
  silex ctl '{"op":"config.get","key":"window_gaps"}'
  silex ctl '{"op":"config.reset","key":"window_gaps"}'
)
```

Run `python3 -B tools/raw_control_differential.py REFERENCE SILEX` with
the pinned Linux executable and the candidate binary to compare 80 requests
in separate temporary profiles. The search checks cover empty and Unicode
queries, option-like text and ordered results at the limit boundaries.
Omitting the JSON limit or passing zero requests ten rows. The upper bound
is 50. Discovery and status are checked again after collection edits.
Reset checks include nullable optional fields, conflicting targets and
invalid JSON types. Use `"all": true` to reset all settings. The literal
key `--all` is rejected. The check omits the app-specific version string
from status replies.

A socket `quit` request returns `{"ok":true,"data":{"quitting":true}}`
before the endpoint closes. Malformed requests leave the session running.
Socket `status` and `state` replies include the connected endpoint, headless
flag, channel and catalog counts. Keep these replies private. A restricted
session returns null for the clipboard count without loading private
history. A demo uses its own samples. Disabling clipboard history reports
zero.

### Collection commands

```sh
silex ctl snippets list
silex ctl snippets add ';demo' Greeting 'Hello {date}'
silex ctl snippets remove ';demo'
silex ctl quicklinks add example 'https://example.invalid/?q={query}' --name Example --symbol book
silex ctl quicklinks list
silex ctl quicklinks remove example
```

Use [`ctl import FILE --dry-run`](migration.md#control-protocol) to review
counts and warnings. Omitting `--dry-run` appends immediately, matching the
MCP import default. The standalone `silex import FILE` remains preview-first.

Plain `ctl commands` returns the pinned reference discovery manifest for
the current platform. The `switchblade://` URLs and policies in this JSON
describe Switchblade v0.1.3. Silex accepts a restricted set of navigation
links, including [panel commands](links.md). Use `--demo ctl commands` for
the Silex demo inventory consumed by the packaging and coverage checks.

`ctl opencode-url` reads the stored endpoint. Use `set URL` or `reset` to
change it. This is a local settings edit. No HTTP request or server discovery
takes place. The compatibility reply reports the reference default on port
49374 when no URL is stored. Silex keeps its separate provider configuration
and local fallback on port 4096. Configure an explicit HTTPS or loopback
HTTP URL to select the same endpoint in both paths. URLs with embedded
credentials, queries or fragments are rejected without echoing the input.

The CLI and MCP collection commands return structured records with raw
templates. Add returns the saved record and remove returns its keyword.
A missing snippet store shows six starter snippets without creating a
file. An existing empty store stays empty. The first control edit saves
the starter rows along with the change. A duplicate keyword fails unless
the caller explicitly identifies an original quicklink to edit. Omitted
name, symbol and application fields then retain their saved values.
Use the separate `silex snippets set` or `silex quicklinks set` syntax
for the standalone editor commands.

An exact snippet keyword in root control search returns the unexpanded
template and its `snip:` key. A quicklink returns a `ql:` key and the URL
template unless a query argument is present. Arguments are percent-encoded
once. Configured fallbacks follow the exact result. Desktop activation and
the dedicated quicklink and snippet views keep their own expansion rules.

Plain `silex ctl search` mirrors the offline reference path. It ranks built-in
commands, settings, snippets and quicklinks alongside inline answers, returning
up to twelve rows by default. It reads currency and fallback preferences but
leaves Labs off. Saved pins, hidden rows, aliases, usage and query affinities
do not affect these offline results. Installed applications, files, emoji and process lists are
absent from that catalog. A port or shortcode lookup can therefore return an
empty array. Use `--explain` for installed application rankings. Explicit demo,
root and socket sessions keep their own catalogs.

An explicit plain offline `ctl search` for `pw`, `password` or `genpass` generates
a fresh 20-character value with OS randomness. Treat the JSON on stdout as
sensitive. Both `title` and `copy_text` contain the generated value. Keep it out
of logs and shared terminals. This command does not copy the result or record
it in the profile. The desktop, socket and MCP paths do not offer password
generation. Use `uuid`, `uuid4` or `guid` for a random UUID v4.

The read-only command and settings metadata in `src/control/offline/` comes
from the MIT-licensed Switchblade v0.1.3 sources. To regenerate the tables
from a local checkout, run `python3 tools/control_metadata.py CHECKOUT`.
`tools/differential.py` compares the Linux titles, settings qualifiers,
typos, configured providers, saved ranking profiles and application omission against a locally
built reference. This comparison does not cover native macOS and Windows
ranking or commands whose labels depend on live system state.

Configuration commands accept comma-separated lists or JSON string
arrays. Quicklink keywords in `search.fallbacks` acquire the `ql:` prefix,
`ask` and `ai` select `cmd:chat`, and `none` disables fallbacks. Repeated
entries are removed in input order. Clipboard exclusions have limits of
64 entries and 128 bytes per entry. Typed Boolean edits accept `true`
or `false` case-insensitively. OpenCode URLs and models are validated
offline. Provider requests still require an explicit separate operation.

The [differential check](../tools/differential.py) uses isolated homes
and a pinned v0.1.3 reference. It compares 223 config operations, 27
collection CLI operations and 12 MCP collection replies, including
failed edits, repeated reads, optional metadata and template preservation.

## Offline MCP smoke check

Run the check against the default binary with a working GPU or software Vulkan adapter.
Python 3.9 or later and its standard library are the only test dependencies.

```sh
python3 tools/offline_mcp.py --binary target/debug/silex
```

On Windows use `python tools/offline_mcp.py --binary target/debug/silex.exe`.
The script creates a temporary profile shared by five short-lived server
processes. It sends JSON-RPC messages over standard input and validates the
reply IDs, initialization handshake, ping, tool discovery, required arguments
and results. A notification must produce no reply. The check fails if the
advertised tool inventory differs from the tested set.

The first session checks a hotkey change, calculation, mode changes, inspection,
a multiline snippet, expansion of a synthetic quicklink and a JSON import
preview. The demo session must hide the saved entries and reject all seven
write attempts. Every other operation must succeed. Two more sessions verify
that the preview added nothing, that applying the import refreshes the catalog,
and that the imported snippet, hotkey reset and deletions persist after a
restart. No URL is opened and the script never prints response bodies or
retains the profile.

## Desktop sessions

Run `silex --demo mcp --desktop` to start a visible demo launcher and handle
standard input requests on its event loop. Normal `mcp` has a private
session. Its visibility is logical. On Unix and Windows, `silex --socket PATH mcp`
forwards calls to a Silex daemon instead. Quit ends a session. Closing
standard input also ends the linked desktop session.

The remaining tools are show, hide, quit, run, toast, logs_tail, screenshot,
active_tab and quicklinks_save_active_tab. Run prefers an exact key, then a
command title before an application with the same title. System changes and
scripts require explicit activation in the desktop. The diagnostic ring
keeps 256 operation names and success indicators. It excludes arguments
and output. Logs can be cleared on read.

Screenshot renders a synthetic launcher panel to a new absolute PNG path
in the capture-enabled demo. It does not read the screen. The headless
build and live profiles return an error. The offscreen image uses RGBA
without an embedded Display P3 profile. Browser access is platform-specific.
See [browser controls](browser.md).

The smoke test uses five disposable sessions and exercises all 24 advertised
tools, including demo refusal of the active-tab write. Run the additional
desktop lifecycle check on an interactive host or under Xvfb.

```sh
xvfb-run -a python3 tools/offline_mcp.py --binary target/debug/silex --desktop
```

## Local daemon

Start `silex --demo --headless-daemon --socket PATH` and issue commands with
`silex ctl --socket PATH status` or `silex --socket PATH mcp`. The process owns
one launcher and one automation session. Each AF_UNIX connection carries one
newline-terminated request and one JSON response. The server accepts an
array of strings or a v0.1.3 object with an `op` field. For example,
`silex ctl --socket PATH '{"op":"search","query":"rocket","limit":12}'`
uses the object form. The shared MCP argument validator maps supported
operations into the same session. Additional aliases include `state`, `tree`,
`logs`, `pin` and `open_url`. Unknown verbs are rejected. Input lines
are limited to 1 MiB. No TCP listener is created. Use `ctl --socket PATH quit`
to shut down and remove the endpoint. Existing files and sockets are never
replaced at startup. A stale endpoint after abnormal termination requires
inspection before reuse.

A capture-enabled demo daemon accepts `ctl --socket PATH screenshot OUTPUT`.
Use an absolute, unused PNG path. The daemon renders its selected view with
synthetic data. The client allows up to 30 seconds for renderer startup.
Live screenshot requests remain disabled.

By default a live daemon hides snippet, clipboard and contact results, and
rejects snippet listing and private inspection. The daemon owner can opt in
with `--allow-private` at startup. This grants access to every client that
can connect to that socket. Clipboard inspection returns at most ten saved
rows with text limited to 256 characters or the dimensions of an image.
It does not poll the OS clipboard. Demo inspection uses the same synthetic
rows as the desktop. Direct offline CLI commands and standard I/O sessions
do not inherit the daemon flag.

Unix sockets receive mode 0600. Windows requires AF_UNIX support and a fixed
local drive. Use a short private directory under your profile. The absolute
socket path must fit in 107 UTF-8 bytes. Windows PowerShell checks inherited
permissions on bind and connect. A missing directory is created with an
owner-only access rule. An existing directory must grant inheritable access
to the current account and exclude unrelated accounts. The checks permit
SYSTEM, Administrators and Creator Owner. Redirections and network paths
are refused. The Windows implementation relies on directory permissions
and does not compare a connected peer's process identity or integrity level.
Run the daemon at normal user privilege.

The Windows CI tests use disposable demos. They exercise malformed requests,
persistent state, MCP forwarding, clean shutdown, restart and preservation
of existing files.

### Desktop control endpoint

With a desktop build, launch `silex --demo --socket PATH` without a command
to bind an endpoint to the visible launcher. Use an unused path in a private
directory. The listener posts requests to the same queue as desktop MCP.
Only the UI thread changes the launcher. The owner removes the endpoint
when the UI returns. Supplying a command selects client mode, so
`silex ctl --socket PATH mode emoji` updates the existing window.
The desktop endpoint applies the default private-data restrictions.
The optional private-data flag is specific to the headless daemon.

The reference-client smoke test uses an isolated demo, first headless and
then under Xvfb. It checks state, visibility, pinning, mode changes, emoji
search, shutdown and cleanup. The in-memory test covers the same requests
without requiring permission to bind a local socket.

The raw socket operation `dev.set` accepts a view, scope, clipboard filter,
query, byte cursor, selected index, action-menu flag, vertical offset, panel
height and paired window coordinates. Requests only update memory. Mode
changes discard the previous scene. The desktop applies bounds through
the window manager. The headless demo keeps fixed image dimensions and
uses the specified search and action state for its next capture.

```sh
silex ctl --socket PATH '{"op":"dev.set","mode":"emoji","query":"rocket","selected":0}'
```

Live replies redact query text unless the owner opted into private access.
Set `dev_inspect` and `dev_inspect_selected` to open a field in the root inspector. Use `active_script` to stage a catalog script by title or filename stem.
Matching ignores case. An empty selector clears the preview and an unknown
name leaves the current choice unchanged. The query fills the argument
field. Automation previews cannot execute scripts or replace a manually
opened review. Leave the preview and open the script from search to run it.
The demo catalog contains no local scripts.
A stored scene is a replay of the request. It does not capture subsequent
manual edits to unrelated controls.
