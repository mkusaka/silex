"""Compare the demo command and MCP inventories with the pinned reference."""

import argparse
import json
import os
import re
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
# Reviewed pairs of differently titled views. No fuzzy or substring matching.
ALIASES = {
    "QuitSwitchblade": "command:quit",
    "OpenSettings": "command:settings",
    "OpenTimers": "command:timers",
}


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def inventory(binary):
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, HOME=home, USERPROFILE=home, SILEX_HOME=home)
        def query(*args, data=""):
            result = subprocess.run(
                [binary, "--demo", *args], input=data, capture_output=True,
                encoding="utf-8", env=env, cwd=home, check=True, timeout=60,
            )
            return json.loads(result.stdout)

        request = {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}
        reply = query("mcp", data=json.dumps(request) + "\n")
        require(reply.get("jsonrpc") == "2.0" and reply.get("id") == 1
                and "result" in reply, "Invalid tools/list response")
        require(not reply["result"].get("nextCursor"), "Unexpected MCP pagination")
        commands = query("ctl", "commands")
        require(commands.get("ok") is True, "Command listing failed")
        require(all(r["kind"] == "command" for r in commands["data"]), "Unexpected row")
        return reply["result"]["tools"], commands["data"]


def index(rows, field):
    require(isinstance(rows, list) and rows, f"Missing entries for {field}")
    result = {}
    for row in rows:
        key = row[field]
        require(isinstance(key, str) and key and key not in result,
                f"Missing or duplicate {field}")
        result[key] = row
    return result


def compare(reference, tools, commands):
    names = index(tools, "name")
    specs = index(reference["tools"], "name")
    actions = index(reference["commands"], "action")
    rows = index(commands, "key")
    require(ALIASES.keys() <= actions.keys(), "Unknown reference alias")
    # Complete each priority level before considering the next. One local row
    # cannot count for both an exact identifier and another action's title.
    matched = {}
    remaining = dict(rows)
    for method in ("identifier", "title", "alias"):
        for action, spec in actions.items():
            if action in matched:
                continue
            if method == "title":
                candidates = [k for k, row in remaining.items() if row["title"] == spec["title"]]
                require(len(candidates) <= 1, f"Ambiguous local title for {action}")
                key = candidates[0] if candidates else None
            else:
                key = action if method == "identifier" else ALIASES.get(action)
            if key in remaining:
                matched[action] = (method, key, remaining.pop(key)["title"])
    return {
        "ref": reference["ref"],
        "tools": sorted(names.keys() & specs.keys()),
        "missing_tools": sorted(specs.keys() - names.keys()),
        "extra_tools": sorted(names.keys() - specs.keys()),
        "matched": matched,
        "missing": {a: spec["platform"] for a, spec in actions.items() if a not in matched},
        "extra": {k: r["title"] for k, r in remaining.items()},
    }


def identifiers(values):
    return ", ".join(f"`{name}`" for name in sorted(values)) or "None"


def markdown(report):
    tools, missing = report["tools"], report["missing_tools"]
    matches, gaps = report["matched"], report["missing"]
    counts = {method: sum(row[0] == method for row in matches.values())
              for method in ("identifier", "title", "alias")}
    lines = [
        f"Reference commit `{report['ref']}`.",
        "", "### MCP tool names", "",
        f"Exact matches ({len(tools)}/{len(tools) + len(missing)})", "",
        identifiers(tools), "", f"Unlisted reference names ({len(missing)})", "",
        identifiers(missing), "", "Additional local names", "", identifiers(report["extra_tools"]),
        "", "### Launcher commands", "",
        f"Of {len(matches) + len(gaps)} actions, {counts['identifier']} match by identifier, "
        f"{counts['title']} by title and {counts['alias']} by reviewed alias. "
        f"{len(gaps)} have no corresponding row in the demo inventory.",
        "", "| Reference action | Local key | Local title | Match |",
        "| --- | --- | --- | --- |",
    ]
    for action, (method, key, title) in sorted(matches.items()):
        lines.append(f"| `{action}` | `{key}` | {title} | {method} |")
    lines.extend(["", "Additional local rows", "", identifiers(report["extra"])])
    for support in sorted(set(gaps.values())):
        group = [a for a, platform in gaps.items() if platform == support]
        lines.extend(["", f"Unmapped actions tagged `{support}` ({len(group)})", "",
                      identifiers(group)])
    return "\n".join(lines) + "\n"


def platform_check(reference, report, matrix, native):
    """Check the reviewed routes without invoking an OS action."""
    expected = index(reference["commands"], "action")
    require(not report["missing"], "Missing commands have no platform routing")
    keys = {action: match[1] for action, match in report["matched"].items()}
    for action, slug in (("QuitAllApps", "quit-all-apps"), ("QuitAllOtherApps", "quit-all-other-apps")):
        key = f"command:{slug}"
        require(key in report["extra"] and action not in expected, f"Missing synthetic command {action}")
        expected[action] = {"platform": "MacAndWindows"}
        keys[action] = key
    routes = {}
    for row in native.split("### Registered actions", 1)[-1].split("### Other platform", 1)[0].splitlines():
        if row.startswith("| `"):
            fields = [s.strip() for s in row.strip("|").split("|")]
            require(len(fields) == 5, "Malformed native action row")
            for command in fields[0].split():
                key = command.strip("`")
                require(key not in routes, f"Repeated native command {key}")
                routes[key] = fields[1:4]
    require(routes, "No native command routes")

    seen = set()
    for row in matrix.splitlines():
        if not row.startswith("| `"):
            continue
        cells = [s.strip() for s in row.strip("|").split("|")]
        require(len(cells) == 7, "Malformed platform matrix row")
        action, key = (s.strip("`") for s in cells[:2])
        require(action in expected and action not in seen, f"Unexpected platform row {action}")
        seen.add(action)
        require(key == keys[action], f"Incorrect local key for {action}")
        require(cells[2] == expected[action]["platform"], f"Wrong upstream OS tag for {action}")
        require(all(cells[3:6]), f"Missing OS description for {action}")
        route = key.removeprefix("command:").removeprefix("window_")
        if route in routes:
            require(cells[3:6] == routes.pop(route), f"Conflicting native routes for {action}")
        source = re.fullmatch(r"\[[a-z_]+\]\(\.\./(src/[a-z0-9_/]+\.rs)\)", cells[6])
        require(source and (ROOT / source[1]).is_file(), f"Missing Rust source for {action}")
    require(seen == set(expected), "Reference commands missing from platform matrix")
    require(not routes, "Native command map contains an unreviewed command")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    executable = "silex.exe" if os.name == "nt" else "silex"
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug" / executable)
    output = parser.add_mutually_exclusive_group()
    output.add_argument("--json", action="store_true")
    output.add_argument("--check", action="store_true", help="Fail if the documented snapshot differs")
    args = parser.parse_args()
    require(args.binary.is_file(), "Build silex first or supply --binary")
    reference = json.loads((ROOT / "docs/reference.json").read_text(encoding="utf-8"))
    report = compare(reference, *inventory(args.binary.resolve()))
    if args.check:
        doc = (ROOT / "docs/coverage.md").read_text(encoding="utf-8")
        require(doc.partition("## Inventory snapshot\n\n")[2] == markdown(report),
                "Inventory differs from docs/coverage.md. Review the new report.")
        platform_check(reference, report,
                       (ROOT / "docs/command-platforms.md").read_text(encoding="utf-8"),
                       (ROOT / "docs/platform.md").read_text(encoding="utf-8"))
        print("Demo inventory and platform matrix match the reference")
    elif args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(markdown(report), end="")


if __name__ == "__main__":
    main()
