"""Compare full control rows using isolated, synthetic queries only."""
import json, os, subprocess, sys, tempfile
from pathlib import Path

queries = ["20% off 150", "72 F to C", "3pm pst in est", "oklch(55% 0.186 23)", "#fff", "5 km to m", "1+2"]
def rows(binary, root, q):
    env = dict(os.environ, SILEX_HOME=root, SWITCHBLADE_HOME=root, TZ="UTC")
    result = subprocess.check_output([binary, "ctl", "search", q], env=env, timeout=10)
    return json.loads(result)["data"][0]

with tempfile.TemporaryDirectory() as tmp:
    mismatches = 0
    for query in queries:
        ref, port = [rows(binary, str(Path(tmp)/str(i)), query) for i,binary in enumerate(sys.argv[1:])]
        if ref != port:
            print(query, {k:(ref.get(k),port.get(k)) for k in ref.keys() | port.keys() if ref.get(k)!=port.get(k)})
            mismatches += 1
    print(f"{len(queries)-mismatches}/{len(queries)} first rows matched")
    sys.exit(bool(mismatches))
