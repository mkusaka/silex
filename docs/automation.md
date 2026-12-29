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

Example requests for a disposable profile:

```jsonl
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_snippets_add","arguments":{"name":"Hello","keyword":";hi","content":"Hello!"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"switchblade_snippets_list"}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"switchblade_snippets_remove","arguments":{"keyword":";hi"}}}
```

Keep logs private. Search and collection results can include local paths,
snippet text and personal URLs. Use the Unix socket only inside a private
directory. A process with access to it can modify collections.
