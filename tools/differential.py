"""Compare full control rows using isolated, synthetic queries only."""
import json, os, subprocess, sys, tempfile
from pathlib import Path

queries = ["20% off 150", "72 F to C", "3pm pst in est", "oklch(55% 0.186 23)", "#fff", "5 km to m", "1+2"]
queries += ["*/15 * * * *", "0 9 * * 1-5", "0 0 * * 0", "0 0 29 2 *", "0 0 1 * *",
            "b64 hello", "url hello world", "url encode hello world", "url decode hello%20there",
            "uppercase hello", "192.0.2.12/24", "192.0.2.2/32", '{"b": 2, "a": 1}',
            "https://example.org/?q=ab&utm_source=t", "zzzzNO_MATCH"]
def rows(binary, root, q):
    env = dict(os.environ, SILEX_HOME=root, SWITCHBLADE_HOME=root, TZ="UTC")
    result = subprocess.check_output([binary, "ctl", "search", q], env=env, timeout=10)
    return json.loads(result)["data"][0]

def schemas(binary, root):
    env = dict(os.environ, HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root)
    request = {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}
    data = subprocess.check_output([binary, "mcp"], input=json.dumps(request) + "\n",
                                   text=True, env=env, timeout=15)
    tools = json.loads(data)["result"]["tools"]
    result = {tool["name"]: tool["inputSchema"] for tool in tools}
    if len(result) != len(tools) or len(result) != 24:
        raise SystemExit("Expected 24 unique MCP tools")
    return result

def configuration(binary, root):
    root.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root)
    cases = [
        ("list", "--json"), ("get", "accent", "--json"),
        ("set", "accent", "copper"), ("set", "window_gaps", "7"),
        ("set", "default_currency", "eur"), ("set", "search.files", "false"),
        ("set", "search.fallbacks", "ql:gh,ql:g"), ("list", "--json"),
        ("reset", "window_gaps"), ("reset", "--all"), ("list", "--json"),
    ]
    results = []
    for args in cases:
        data = subprocess.check_output([binary, "ctl", "config", *args], env=env, timeout=15)
        results.append(json.loads(data))
    return results

with tempfile.TemporaryDirectory() as tmp:
    mismatches = 0
    for query in queries:
        ref, port = [rows(binary, str(Path(tmp)/str(i)), query) for i,binary in enumerate(sys.argv[1:])]
        if ref != port:
            print(query, {k:(ref.get(k),port.get(k)) for k in ref.keys() | port.keys() if ref.get(k)!=port.get(k)})
            mismatches += 1
    print(f"{len(queries)-mismatches}/{len(queries)} first rows matched")
    expected, actual = [schemas(binary, str(Path(tmp)/str(i))) for i, binary in enumerate(sys.argv[1:])]
    changed = sorted(k for k in expected.keys() | actual.keys() if expected.get(k) != actual.get(k))
    if changed:
        print("Different MCP schemas", changed)
    else:
        print("24/24 MCP input schemas matched")
    baseline, candidate = [configuration(binary, Path(tmp)/f"settings-{i}") for i, binary in enumerate(sys.argv[1:])]
    for index, (left, right) in enumerate(zip(baseline, candidate, strict=True)):
        if left != right:
            print(f"Config step {index} differs")
            mismatches += 1
    if baseline == candidate:
        print(f"All {len(candidate)} configuration steps and 43 settings matched")
    sys.exit(bool(mismatches or changed))
