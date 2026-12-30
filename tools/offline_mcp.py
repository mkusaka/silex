"""Exercise every Silex MCP tool over stdio against a disposable offline profile."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

PREFIX = "switchblade_"
SNIPPET = {"keyword": ";hello", "name": "Greeting", "content": "Hello\nWorld!"}
LINK = {"keyword": "mcpdocs", "name": "Example", "url": "https://example.invalid/search?q={query}"}
IMPORTED = {"keyword": ";imported", "name": "Imported", "content": "From the export"}
HOTKEY = "Ctrl+Shift+K"
GET = ("config_get", {"key": "hotkey"})
SET = ("config_set", {"key": "hotkey", "value": HOTKEY})
RESET = ("config_reset", {"key": "hotkey"})
COLLECTION_WRITES = {"snippets_add", "snippets_remove", "quicklinks_add", "quicklinks_remove"}
WRITES = COLLECTION_WRITES | {"config_set", "config_reset", "import"}
COMMON = {
    "status": ("status", {}),
    "settings": ("config_list", {}),
    "shortcut": GET,
    "answer": ("search", {"query": "20% off 150", "limit": 1}),
    "mode": ("switch_mode", {"mode": "snippets"}),
    "snippet": ("snippets_add", SNIPPET),
    "inspect": ("inspect", {}),
    "link": ("quicklinks_add", LINK),
}
LIST = {"snippets": ("snippets_list", {}), "links": ("quicklinks_list", {})}
REMOVE = {
    "remove_snippet": ("snippets_remove", {"keyword": SNIPPET["keyword"]}),
    "remove_link": ("quicklinks_remove", {"keyword": LINK["keyword"]}),
}
TOOLS = {op for op, _ in {**COMMON, **LIST}.values()} | WRITES


SESSION = {
    "show": ("show", {}), "tab": ("active_tab", {}),
    "save": ("quicklinks_save_active_tab", {}),
    "run": ("run", {"command":"Calculator", "reveal":True}),
    "toast": ("toast", {"message":"private fixture text"}),
    "logs": ("logs_tail", {"limit":10, "clear":True}),
    "hide": ("hide", {}), "hidden": ("status", {}),
}
TOOLS.update(op for op, _ in SESSION.values())
TOOLS.update(["quit","screenshot"])
WRITES.add("quicklinks_save_active_tab")

def require(ok, message):
    if not ok:
        raise SystemExit(message)


def exchange(binary, stage, demo, calls, desktop=False):
    """Batch requests in one process, including a notification with no reply."""
    messages = [
        {"id": "init", "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "silex-smoke", "version": "1"},
        }},
        {"method": "notifications/initialized"},
        {"id": "ping", "method": "ping"},
        {"id": "list", "method": "tools/list"},
    ]
    for label, (op, args) in calls.items():
        messages.append({"id": label, "method": "tools/call",
                         "params": {"name": PREFIX + op, "arguments": args}})
    wire = "".join(json.dumps(dict(msg, jsonrpc="2.0")) + "\n" for msg in messages)
    env = dict(os.environ, SILEX_HOME=str(stage / "profile"), HOME=str(stage),
               XDG_DATA_HOME=str(stage), XDG_DATA_DIRS=str(stage), APPDATA=str(stage),
               ProgramData=str(stage), USERPROFILE=str(stage))
    # Isolating application discovery via XDG_DATA_DIRS also hides the
    # system Vulkan manifest. Keep the app catalog empty and locate Mesa
    # separately, respecting explicit loader settings.
    if demo and not (env.get("VK_DRIVER_FILES") or env.get("VK_ICD_FILENAMES")):
        drivers = sorted(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
        if drivers:
            env["VK_DRIVER_FILES"] = os.pathsep.join(map(str, drivers))
            env["VK_ICD_FILENAMES"] = env["VK_DRIVER_FILES"]
    command = [binary, "--demo", "mcp"] if demo else [binary, "mcp"]
    if desktop:
        command.append("--desktop")
    try:
        result = subprocess.run(command, input=wire.encode(), capture_output=True,
                                cwd=stage, env=env, timeout=60)
    except (OSError, subprocess.TimeoutExpired):
        raise SystemExit("Could not run Silex MCP within 60 seconds") from None
    if result.returncode:
        # Classify failures without printing captured paths, tool arguments or environment.
        stderr = result.stderr.lower()
        markers = ("xkb", "x11", "xlib", "xcb", "xrandr", "xinput", "display", "wayland",
                   "event loop", "winit", "window", "vulkan", "wgpu", "glx", "egl",
                   "adapter", "device", "backend", "panicked", "failed to load",
                   "not found", "permission", "broken pipe", "unsupported", "unknown",
                   "invalid", "connection", "render", "font", "runtime", "surface")
        tags = [key for key in markers if key.encode() in stderr]
        mode = "desktop" if desktop else "stdio"
        raise SystemExit(f"MCP {mode} exited {result.returncode} with markers {tags}")
    expected = {msg["id"] for msg in messages if "id" in msg}
    replies = {}
    for line in result.stdout.splitlines():
        reply = json.loads(line)
        label = reply["id"]
        require(label in expected and label not in replies, "Unexpected or duplicate JSON-RPC ID")
        require(reply["jsonrpc"] == "2.0" and "error" not in reply, f"RPC failed for {label}")
        replies[label] = reply["result"]
    require(replies.keys() == expected, "Missing JSON-RPC replies")
    init = replies["init"]
    require(init["serverInfo"]["name"] == "silex" and init["protocolVersion"] == "2024-11-05",
            "Unexpected initialize response")
    require("tools" in init["capabilities"] and replies["ping"] == {}, "Missing tools or ping")
    tools = replies["list"]["tools"]
    schemas = {tool["name"]: tool["inputSchema"] for tool in tools}
    require(len(tools) == len(schemas) and schemas.keys() == {PREFIX + op for op in TOOLS},
            "Tool inventory changed. Update the smoke cases for tools/list.")

    values = {}
    for label, (op, args) in calls.items():
        schema = schemas[PREFIX + op]
        require(schema["type"] == "object" and
                set(schema.get("required", [])) <= args.keys() <= schema["properties"].keys(),
                f"Unexpected argument schema for {op}")
        response = replies[label]
        items = response["content"]
        require(len(items) == 1 and items[0]["type"] == "text", f"Invalid content for {op}")
        payload = json.loads(items[0]["text"])
        if op == "screenshot" and not payload.get("ok"):
            detail = str(payload.get("error", "")).lower()
            hint = next((key for key in ("adapter", "device", "png", "permission", "capture feature", "demo", "mode", "path")
                         if key in detail), "unclassified")
            raise SystemExit(f"Screenshot request failed ({hint})")
        blocked = demo and op in WRITES
        require(response["isError"] is blocked and payload["ok"] is (not blocked),
                f"Unexpected tool outcome for {op}")
        if blocked:
            require(payload["error"] == "profile writes disabled in demo",
                    f"Unexpected demo failure for {op}")
        else:
            values[label] = payload["data"]
            if op in COLLECTION_WRITES:
                if op.endswith("_remove"):
                    require(values[label] == {"removed": args["keyword"]}, f"Missing removal for {op}")
                else:
                    require(all(values[label][k] == v for k, v in args.items()),
                            f"Incorrect saved record for {op}")
    return values


def check_common(data, demo):
    status = data["status"]
    require(status["mode"] == "root" and status["demo"] is demo and status["version"],
            "Unexpected initial session")
    require(len(data["settings"]) == 43 and data["shortcut"] == "Ctrl+Alt+Space",
            "Default hotkey mismatch")
    require(len(data["answer"]) == 1 and data["answer"][0]["copy_text"] == "120",
            "Calculator result mismatch")
    require(data["mode"] == {"mode": "snippets"} and data["inspect"]["mode"] == "snippets",
            "Session mode did not persist")
    matches = [row for row in data["inspect"]["rows"] if row["subtitle"] == SNIPPET["keyword"]]
    require(len(matches) == int(not demo), "Stale snippet view")
    if not demo:
        require(matches[0]["copy_text"] == SNIPPET["content"], "Stale snippet content")


def check_collections(data, present):
    for label, sample, fields in [
        ("snippets", SNIPPET, {"symbol", "keyword", "name", "content"}),
        ("links", LINK, {"keyword", "name", "url", "symbol", "app", "takes_query", "builtin"}),
    ]:
        rows = data[label]
        require(isinstance(rows, list) and all(set(row) == fields for row in rows),
                f"Invalid {label} collection")
        found = [row for row in rows if row["keyword"] == sample["keyword"]]
        require(len(found) == int(present), f"Unexpected {label} count")
        if present:
            require(all(found[0][k] == v for k, v in sample.items()),
                    f"Incorrect {label} contents")
    require(any(row["content"] == "{date}" for row in data["snippets"]),
            "Starter template should remain unexpanded")


def check_import(report, applied):
    require(report == {"format": "json", "dry_run": not applied, "imported": 1,
                       "imported_snippets": 1, "imported_quicklinks": 0,
                       "skipped": 0, "warnings": []},
            "Unexpected migration report")


def check_imported(rows, present):
    found = [row for row in rows if row["keyword"] == IMPORTED["keyword"]]
    require(len(found) == int(present), "Unexpected imported snippet count")
    if present:
        require(found[0]["content"] == IMPORTED["content"], "Imported content mismatch")


def check_hotkey(report, previous, value):
    require(report == {"key": "hotkey", "previous": previous, "value": value, "changed": True},
            "Unexpected hotkey change report")


def smoke(binary, stage):
    source = stage / "example export.json"
    source.write_text(json.dumps([IMPORTED]), encoding="utf-8")
    preview = ("import", {"path": str(source), "dry_run": True})
    apply = ("import", {"path": str(source), "dry_run": False})
    live = exchange(binary, stage, False, {
        **COMMON, "set": SET, "changed": GET, "preview": preview, **LIST,
        "links_mode": ("switch_mode", {"mode": "quicklinks"}),
        "expanded": ("search", {"query": "mcpdocs a b", "limit": 1}),
    })
    check_common(live, False)
    check_collections(live, True)
    check_hotkey(live["set"], live["shortcut"], HOTKEY)
    require(live["changed"] == HOTKEY, "Hotkey change not visible")
    check_import(live["preview"], False)
    check_imported(live["snippets"], False)
    require(live["links_mode"] == {"mode": "quicklinks"} and len(live["expanded"]) == 1
            and live["expanded"][0]["url"] == LINK["url"].replace("{query}", "a%20b"),
            "Quicklink expansion mismatch")

    demo = exchange(binary, stage, True, {
        **COMMON, "set": SET, "reset": RESET, "apply": apply, **REMOVE, **LIST,
    })
    target=stage/"mcp.png"
    panel=exchange(binary,stage,True,{**SESSION,"image":("screenshot",{"path":str(target)}),"quit":("quit",{})})
    require(panel["show"]["visible"] and not panel["hidden"]["visible"],"Visibility mismatch")
    require(panel["tab"]["found"] and panel["run"]["mode"]=="calculator","Activation mismatch")
    require(panel["toast"]["shown"] and not panel["quit"]["running"],"Lifecycle mismatch")
    require(panel["logs"]["lines"] and "private fixture" not in str(panel["logs"]),"Log data mismatch")
    require(target.read_bytes().startswith(bytes.fromhex("89504e470d0a1a0a")),"Invalid PNG")
    check_common(demo, True)
    check_collections(demo, False)
    restored = exchange(binary, stage, False, {
        **LIST, "saved": GET, "reset": RESET, "default": GET,
        "apply": apply, "imported": ("snippets_list", {}), **REMOVE,
    })
    check_collections(restored, True)
    check_imported(restored["snippets"], False)
    check_hotkey(restored["reset"], HOTKEY, live["shortcut"])
    require(restored["saved"] == HOTKEY and restored["default"] == live["shortcut"],
            "Hotkey persistence or reset failed")
    check_import(restored["apply"], True)
    check_imported(restored["imported"], True)
    final = exchange(binary, stage, False, {**LIST, "shortcut": GET})
    check_collections(final, False)
    check_imported(final["snippets"], True)
    require(final["shortcut"] == live["shortcut"], "Reset did not persist")
    print(f"Passed {len(TOOLS)} MCP tools across five sessions, including demo write protection")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", action="store_true")
    parser.add_argument("--binary", type=Path, required=True, help="Existing Silex executable")
    args = parser.parse_args()
    binary = args.binary.resolve()
    require(binary.is_file(), "Missing executable")
    with tempfile.TemporaryDirectory(prefix="silex-mcp-") as stage:
        try:
            if args.desktop:
                values = exchange(binary, Path(stage).resolve(), True, {
                    "show": ("show", {}), "run": ("run", {"command":"Emoji"}),
                    "state": ("status", {}), "toast": ("toast", {"message":"Demo"}),
                    "hide": ("hide", {}), "again": ("show", {}), "exit": ("quit", {}),
                }, desktop=True)
                require(values["state"]["mode"] == "emoji" and values["again"]["visible"]
                        and not values["exit"]["running"], "Window session failed")
                print("Desktop control session passed")
            else:
                smoke(binary, Path(stage).resolve())
        except (UnicodeError, ValueError, TypeError, KeyError, IndexError):
            raise SystemExit("Malformed MCP response") from None


if __name__ == "__main__":
    main()
