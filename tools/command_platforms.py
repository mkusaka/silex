#!/usr/bin/env python3
"""Check the P19 command inventory and navigation policies without launching Silex."""

import argparse
from collections import Counter, defaultdict
import json
import re

if __package__:
    from .coverage import ROOT, platform_check, require
else:
    from coverage import ROOT, platform_check, require

OUTPUT = ROOT / "docs/platforms.md"
MARKER = "## Checked inventory\n"
PLATFORMS = {"l": "Linux", "m": "macOS", "w": "Windows"}
SUPPORT = {"All": "lmw", "MacAndWindows": "mw", "MacOnly": "m"}
POLICIES = {"open": 33, "stage": 31, "run": 46, "deny": 3}


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def unique(rows, label):
    result = {}
    for key, value in rows:
        require(key not in result, f"Repeated {label} {key}")
        result[key] = value
    return result


def matrix():
    # Reuse the binary-backed coverage checker with its checked-in key snapshot.
    # Rebuilding that snapshot and checking live demo rows remain separate tests.
    inventory = read("docs/coverage.md").split("### Launcher commands")[-1]
    pairs = re.findall(r"^\| `(\w+)` \| `(command:[^`]+)` \|", inventory, re.M)
    matched = unique(pairs, "coverage action")
    require(len(matched) == 111, "Expected 111 main actions")
    report = {"missing": [], "matched": {k: (None, v) for k, v in matched.items()},
              "extra": re.findall(r"`(command:[^`]+)`", inventory.split("Additional local rows")[-1])}
    doc = read("docs/command-platforms.md")
    platform_check(json.loads(read("docs/reference.json")), report, doc, read("docs/platform.md"))
    rows = {}
    for line in doc.splitlines():
        if line.startswith("| `"):
            action, key, tag, *cells = [field.strip(" `") for field in line.strip("|").split("|")]
            require(tag in SUPPORT and key not in rows, f"Invalid matrix entry {key}")
            rows[key] = (action, SUPPORT[tag], cells[:3])
    require(sum(len(mask) for _, mask, _ in rows.values()) == 295 + 4,
            "Expected 295 platform and action pairs plus four synthetic quit pairs")
    return rows


def catalog():
    # Discovery first loads policies, then iterates the platform's command
    # rows. Variants of one command can have different localized descriptions.
    ids = defaultdict(set)
    for line in read("src/control/offline/commands.tsv").splitlines():
        mask, slug, title, _, _ = line.split("\t")
        require(mask and title and slug.startswith("cmd:"), f"Bad command {slug}")
        for system in mask:
            require(system in PLATFORMS and system not in ids[slug],
                    f"Invalid or overlapping platform row for {slug} on {system}")
            ids[slug].add(system)
    rules = {}
    for line in read("src/control/offline/discovery.tsv").splitlines():
        mask, kind, slug, policy = line.split("\t")
        if kind == "mode":
            continue
        require(kind == "action" and mask == "lmw" and slug not in rules and policy in POLICIES,
                f"Invalid discovery entry {slug}")
        rules[slug] = policy
    require(ids.keys() == rules.keys(), f"Discovery mismatch {sorted(ids.keys() ^ rules.keys())}")
    require(Counter(rules.values()) == POLICIES, "Link policy totals changed")
    require({k for k, v in rules.items() if v == "deny"} ==
            {"cmd:open_latest_download", "cmd:quit-all-apps", "cmd:quit-all-other-apps"},
            "Denied commands changed")
    return ids, rules


def routing():
    mapping = read("src/profile_migration/commands.rs").split("#[cfg(test)]")[0]
    keys = unique(re.findall(r'"(cmd:[^"]+)"(?:,| =>) "(command:[^"]+)"', mapping), "command ID")
    actions = read("src/profile_migration/command_actions.rs")
    cases = re.findall(r'\(\s*"(cmd:[^"]+)",\s*"([^"]+)",\s*(\w+),?\s*\)', actions)
    presets = read("src/windows.rs").split("pub const COMMANDS:", 1)[1].split("];", 1)[0]
    for preset in re.findall(r'"([a-z0-9-]+)"', presets):
        cases.append(("cmd:window_" + preset.replace("-", "_"), "window_" + preset, "Layout"))
    routes = unique(((slug, route) for slug, _, route in cases), "dispatch test")
    require(keys == {slug: "command:" + local for slug, local, _ in cases},
            "ID mapping differs from Rust dispatch tests")
    parser = read("src/links.rs")
    for function, policy in (("desktop_stage", "stage"), ("background_command", "run")):
        body = parser.partition(f"pub fn {function}(")[2].partition("}")[0]
        require(f'catalog_command(input, "{policy}")' in body, f"Changed policy for {function}")
    entries = read("src/links/open.rs").split("#[cfg(test)]")[0]
    opened = unique(re.findall(r'"([^"]+)" => "([^"]+)"', entries), "panel target")
    return keys, routes, {"cmd:" + name: panel for name, panel in opened.items()}


def open_modes(keys, opened):
    """Check the 33 destinations against launcher modes and special panel entry points."""
    accepted = read("src/lib.rs").partition("pub fn set_mode(")[2].partition(") {")[0]
    modes = set(re.findall(r'"([a-z0-9-]+)"', accepted))
    overlay_source = read("src/links.rs").partition("pub fn opens_overlay")[2].partition("}")[0]
    overlays = set(re.findall(r'"([a-z0-9-]+)"', overlay_source))
    controls = read("src/control.rs").partition("pub fn enter_navigation(")[2].partition("})?;")[0]
    redirects = dict(re.findall(r'"([^"]+)" => "([^"]+)"', controls))
    require(redirects == {"new-snippet": "snippets", "deck": "clipboard"},
            "Review changed shortcut destinations")
    require(overlays == {"audio", "bluetooth", "camera", "speedtest"}
            and 'target.opens_overlay() => "root"' in controls, "Review overlay entry points")
    result = {}
    for slug, destination in opened.items():
        key = keys[slug].removeprefix("command:")
        require(destination == ("shell" if key == "app-icon" else key),
                f"Wrong launcher destination for {slug}")
        mode = "root" if destination in overlays else redirects.get(destination, destination)
        require(mode in modes, f"Launcher rejects {mode} for {slug}")
        result[slug] = f"`{mode}`" if mode == destination else f"`{mode}` → `{destination}`"
    return result


def platform_expectations():
    # The Rust parser test counts combinations independently using available().
    links = read("src/links.rs")
    cases = re.findall(r"\('([lmw])', \[([0-9, ]+)\]\)", links)
    expected = unique(((system, [int(n) for n in totals.split(",")])
                       for system, totals in cases), "platform policy test")
    require(expected.keys() == PLATFORMS.keys(), "Missing platform policy test")
    return expected


def snapshot():
    rows = matrix()
    ids, rules = catalog()
    keys, routes, opened = routing()
    require(ids.keys() == keys.keys() and set(keys.values()) == rows.keys() and len(rows) == 113,
            "Expected the same 113 distinct commands in discovery, mappings and OS matrix")
    require(opened.keys() == {slug for slug in ids if rules[slug] == "open"},
            "Panel navigation targets differ from the open policy")
    destinations = open_modes(keys, opened)
    expected = platform_expectations()
    for slug, key in keys.items():
        require(ids[slug] == set(rows[key][1]), f"Platform mask differs for {slug}")
        if rules[slug] == "run":
            require(routes[slug] in {"Desktop", "Media", "Layout", "Celebrate", "Reload"},
                    f"Unexpected background dispatcher for {slug}")
    docs = " ".join(read("docs/links.md").split())
    for policy in ("open", "stage", "run"):
        require(re.search(rf"\b{POLICIES[policy]} (?:built-in navigation )?actions marked `{policy}`", docs),
                f"Review the {policy} count in docs/links.md")
    lines = [MARKER, "| Reference discovery | IDs | Open | Stage | Run | Deny | Unavailable in full matrix |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for i, (system, label) in enumerate(PLATFORMS.items()):
        offered = [slug for slug, mask in ids.items() if system in mask]
        totals = Counter(rules[slug] for slug in offered)
        require([totals[k] for k in POLICIES] == expected[system],
                f"{label} policy counts differ from the Rust platform test")
        counts = " | ".join(str(totals[k]) for k in POLICIES)
        missing = sum(cells[i] == "Unavailable" for _, _, cells in rows.values())
        lines.append(f"| {label} | {len(offered)} | {counts} | {missing} |")
    lines += ["", "| Command ID | Local key | Reference OS | Policy | Rust dispatch | Open destination |",
              "| --- | --- | --- | --- | --- | --- |"]
    for slug, key in sorted(keys.items()):
        mask = rows[key][1]
        oses = "All" if mask == "lmw" else ", ".join(PLATFORMS[p] for p in mask)
        panel = destinations.get(slug, "—")
        lines.append(f"| `{slug}` | `{key}` | {oses} | `{rules[slug]}` | {routes[slug]} | {panel} |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Check the documented table (default)")
    mode.add_argument("--write", action="store_true", help="Update the checked inventory table")
    args = parser.parse_args()
    expected = snapshot()
    text = OUTPUT.read_text(encoding="utf-8")
    require(text.count(MARKER) == 1, "Missing or duplicate inventory heading")
    updated = text.partition(MARKER)[0] + expected
    if args.write:
        OUTPUT.write_text(updated, encoding="utf-8", newline="\n")
    else:
        require(text == updated, "Command inventory drift. Review tools/command_platforms.py --write")
    print("Checked 113 command IDs and their platform masks, mappings, dispatch tests and link policies")


if __name__ == "__main__":
    main()
