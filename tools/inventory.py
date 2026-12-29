"""Extract the reference surface without copying local paths."""
import json, re, sys
from pathlib import Path
src = Path(sys.argv[1]) / 'src'
def extract(file, pattern):
    return [dict(zip(pattern.groupindex, m.groups())) for m in pattern.finditer((src/file).read_text())]
inventory = dict(
    ref="879c5aacf2e1ba1237c913aee35e36ca29a96b40",
    commands=extract("search/commands.blood", re.compile(r'CmdSpec { action: SystemAction\.(?P<action>\w+), support: PlatformSupport\.(?P<platform>\w+), (?:confirm: true, )?title: "(?P<title>[^"]*)"')),
    tools=extract("control/mcp.blood", re.compile(r'McpToolSpec { name: "(?P<name>[^"]+)", op: "(?P<operation>[^"]+)"')),
    suites={str(p.relative_to(src)):len(re.findall(r'^test "',p.read_text(),re.M)) for p in sorted(src.rglob('*_tests.blood'))})
assert inventory["commands"] and inventory["tools"]
print(json.dumps(inventory,indent=2,ensure_ascii=False))
