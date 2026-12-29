"""Compare full control rows using isolated, synthetic queries only."""
import json, os, re, subprocess, sys, tempfile
from pathlib import Path

queries = ["20% off 150", "72 F to C", "3pm pst in est", "oklch(55% 0.186 23)", "#fff", "5 km to m", "1+2"]
queries += ["*/15 * * * *", "0 9 * * 1-5", "0 0 * * 0", "0 0 29 2 *", "0 0 1 * *",
            "b64 hello", "url hello world", "url encode hello world", "url decode hello%20there",
            "uppercase hello", "192.0.2.12/24", "192.0.2.2/32", '{"b": 2, "a": 1}',
            "https://example.org/?q=ab&utm_source=t", "zzzzNO_MATCH"]
queries += [
    "1/0",
    "0/0",
    "sqrt(-1)",
    "2^3^2",
    "1 +",
    "2+2*5",
    "sqrt(81)",
    "99999999999+1",
    "cos(0)",
    "2(3+4)",
    "log(100)",
    "1/3",
    "15% of 45",
    "12% off 89",
    "10 kg in lbs",
    "50 mi to km",
    "0 K to C",
    "20 C to F",
    "-40 F in C",
    "3 ft to cm",
    "1 h to min",
    "32 oz to g",
    "1000 ms to s",
    "999 xyz to kg",
    "2m + 3m",
    "10 MB to KB",
    "3 GiB to MB",
    "#123",
    "#12",
    "#11223344",
    "rgb(255,0,0)",
    "rgb(300,0,0)",
    "hsl(120,100%,50%)",
    "hsv(240,100%,100%)",
    "0xFF",
    "0b1111",
    "bin 10",
    "hex 255",
    "unix 1700000000",
    "1700000000",
    "2025-02-29",
    "2024-02-29",
    "12:30 UTC in JST",
    "13:30 PST to CET",
    "13:75 UTC in JST",
    "utc to jst",
    "b64 decode dGVzdA==",
    "b64 decode !!!",
    "base64 hello",
    "url decode %GG",
    "lowercase HELLO",
    "slug hello world",
    "title case foo bar",
    "word count foo bar",
    "{\"bad\":}",
    "[1,2,3]",
    "10.0.0.1/33",
    "0.0.0.0/0",
    "::1/128",
    "61 * * * *",
    "0 0 31 2 *",
    "* * * * *",
    "*/0 * * * *",
    "* * * * * *",
    "fooZZZ",
    "mono HelloHTTP Test-12日",
    "bold HelloHTTP Test-12日",
    "italic HelloHTTP Test-12日",
    "bold italic HelloHTTP Test-12日",
    "script HelloHTTP Test-12日",
    "bold script HelloHTTP Test-12日",
    "fraktur HelloHTTP Test-12日",
    "double struck HelloHTTP Test-12日",
    "small caps HelloHTTP Test-12日",
    "fullwidth HelloHTTP Test-12日",
    "strike HelloHTTP Test-12日",
    "title HelloHTTP Test-12日",
    "camel HelloHTTP Test-12日",
    "snake HelloHTTP Test-12日",
    "kebab HelloHTTP Test-12日",
    "single line HelloHTTP Test-12日",
    "trim HelloHTTP Test-12日",
    "backticks HelloHTTP Test-12日",
    "reverse HelloHTTP Test-12日",
    "upper HelloHTTP Test-12日",
    "lower HelloHTTP Test-12日",
    "url decode HelloHTTP Test-12日",
    "pretty json {\"a\":1}",
    "clean url https://example.org/?a=1&utm_source=ad",
    "url decode %ff",
    "unurl one+two",
    "title don't STOP-now"
]

def environment(root):
    return dict(HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root, XDG_DATA_DIRS=root,
                XDG_DATA_HOME=root, XDG_CONFIG_HOME=Path(root)/".config", TZ="UTC",
                LANG="C.UTF-8", PATH=os.defpath,
                LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))


def receipts(binary, root, query):
    result = subprocess.run([Path(binary).resolve(), "--explain", query],
                            env=environment(root), cwd=root, capture_output=True,
                            check=True, text=True, timeout=15)
    rows = []
    pattern = (r"  #(\d+) (.+?) +Application +S(\d+) (\w+) +post=(-?\d+) "
               r"\(pri=(-?\d+) hlt=(-?\d+) frc=(-?\d+) lex=(-?\d+) aff=(-?\d+)\) hl=(\d+)")
    for line in (result.stdout + result.stderr).splitlines():
        if not line.startswith("  #") or " Application " not in line:
            continue
        # The reference includes a local path after the score. Silex omits it.
        match = re.fullmatch(pattern + r"(?: \[.*\])?", line)
        if not match:
            raise ValueError(f"Unexpected --explain row for fixture {query}")
        rows.append(match.groups())
    if not rows:
        raise ValueError(f"No --explain receipts for fixture {query}")
    return rows


def explain(binaries, root):
    # Share one read-only catalog between the two runs to preserve scan-order ties.
    apps = root/"applications"
    apps.mkdir(parents=True)
    cases = []
    for stem, icon in (("Asterwood", "Icon=terminal\n"), ("Zephyrplain", "")):
        names = [stem, f"{stem} Ed", f"{stem} Edit", f"{stem} Editor", f"{stem}Editor",
                 f"My {stem} Editor", f"{stem} Studio Pro", f"{stem} Studio",
                 f"{stem} Studio Cloud", f"The {stem} Suite"]
        for i, name in enumerate(names):
            (apps/f"{stem}{i}.desktop").write_text(
                f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{icon}")
        cases.extend([stem.lower(), stem.upper(), stem[:-2], f"{stem} edit",
                      f"{stem}studio", f"{stem} suite", f"{stem} studio pro",
                      stem[:4] + stem[5] + stem[4] + stem[6:], stem[:-1] + "z" + stem[-1]])
    errors = checked = 0
    fields = "rank title stratum class post pri hlt frc lex aff hl".split()
    for query in cases:
        left, right = [receipts(b, root, query) for b in binaries]
        checked += len(left)
        if left != right:
            errors += 1
            changed = {k for a, b in zip(left, right)
                       for k, x, y in zip(fields, a, b, strict=True) if x != y}
            print("--explain", query, "counts", len(left), len(right), "changed", sorted(changed))
    print(f"{len(cases)-errors}/{len(cases)} --explain application lists matched ({checked} reference receipts)")
    return errors


def rows(binary, root, q):
    Path(root).mkdir(exist_ok=True)
    env = environment(root)
    result = subprocess.check_output([binary, "ctl", "search", q], env=env, timeout=45)
    rows = json.loads(result)["data"]
    if not isinstance(rows,list) or not rows:
        raise ValueError("Expected at least one control row")
    return rows

def schemas(binary, root):
    env = environment(root)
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
    env = environment(root)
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
    mismatches = explain(sys.argv[1:], Path(tmp)/"ranking")
    checked = 0
    for query in queries:
        ref, port = [rows(binary, str(Path(tmp)/str(i)), query) for i,binary in enumerate(sys.argv[1:])]
        checked += len(ref)
        if ref != port:
            print(query, "row counts", len(ref), len(port))
            for i, (a,b) in enumerate(zip(ref,port)):
                if a != b:
                    print("row", i, "changed fields", sorted(k for k in a.keys() | b.keys() if a.get(k)!=b.get(k)))
            mismatches += 1
    print(f"{len(queries)-mismatches}/{len(queries)} ordered result lists matched ({checked} reference rows)")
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
