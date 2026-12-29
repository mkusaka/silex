# Automation

Run `silex mcp` for newline-delimited JSON-RPC on standard input and output.
Use a disposable SILEX_HOME when testing. Each process owns its launcher
state. It does not attach to a running GUI. A desktop that was already open
needs a restart to see edits.

The tools use the upstream switchblade_ prefix. Discovery via tools/list
returns the accepted fields. Status, inspect, switch_mode, search, config_get,
config_list, snippets_list and quicklinks_list are available. The add and
remove operations for snippets and quicklinks update the local profile and
refresh the session catalog. Demo sessions reject these writes. Both
collections require explicit keywords. Link updates do not support renaming,
browser selection or icon metadata through MCP.

Example requests for a disposable profile

```jsonl
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_snippets_add","arguments":{"name":"Hello","keyword":";hi","content":"Hello!"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"switchblade_snippets_list"}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"switchblade_snippets_remove","arguments":{"keyword":";hi"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"switchblade_config_set","arguments":{"key":"hotkey","value":"Ctrl+Shift+K"}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"switchblade_config_reset","arguments":{"key":"hotkey"}}}
```

The writable setting is `hotkey`. Both operations report the previous value,
the resulting value and whether it changed. A reset restores
`Ctrl+Alt+Space`. The global shortcut takes effect on the next desktop launch.

`switchblade_import` requires an absolute local export `path` and a boolean
`dry_run`. Send `true` first and review the accepted and skipped rows. Send
`false` with the same path to apply the import and refresh the current session.
Demo sessions reject configuration edits and both import variants.

Keep logs private. Search and collection results can include local paths,
snippet text and personal URLs. Use the Unix socket only inside a private
directory. A process with access to it can modify collections.

## Offline MCP smoke check

Run the check against an existing binary. A headless build is sufficient.
Python 3.9 or later and its standard library are the only test dependencies.

```sh
python3 tools/offline_mcp.py --binary target/debug/silex
```

On Windows use `python tools/offline_mcp.py --binary target/debug/silex.exe`.
The script creates a temporary profile shared by four short-lived server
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
