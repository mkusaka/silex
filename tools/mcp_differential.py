"""Compare pinned JSON-RPC envelopes and ordered discovery in temporary profiles."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def requests():
    yield ""
    yield "{"
    yield json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"})
    for index, method in enumerate(["initialize", "tools/list", "ping", "missing/method"]):
        yield json.dumps({"jsonrpc": "2.0", "id": index, "method": method})
    yield '{"id":false,"method":"ping"}'
    yield '{"id":"legacy","jsonrpc":"1.0","method":"ping"}'
    yield '{"id":"empty"}'
    yield '{"id":"params","method":"tools/call"}'

    def call(name, arguments):
        return json.dumps({"jsonrpc": "2.0", "id": name, "method": "tools/call",
                           "params": {"name": "switchblade_" + name, "arguments": arguments}})
    for name, args in [
        ("unknown", {}), ("config_get", {}), ("config_get", {"key": "  "}),
        ("config_get", {"key": "appearance"}), ("config_get", {"key": "fixture.invalid"}),
        ("config_get", {"key": "accent", "extra": None}), ("config_set", {"key": "accent"}),
        ("config_reset", {"all": True, "key": "accent"}), ("config_reset", {"all": False}),
        ("config_list", None), ("search", {"query": False}),
        ("snippets_list", []), ("snippets_remove", {"keyword": ";absent"}),
        ("quicklinks_list", {"extra": False}),
    ]:
        yield call(name, args)
    for number in ["1.0", "1e2", "0.0", "-0.0", "1.00000000000000001", "-1", "4294967296", "1e309"]:
        yield call("config_set", {"key": "fixture.invalid", "value": "token"}).replace('"token"', number)
    yield '{"jsonrpc":"2.0","id":"end","method":"ping"}'


def exchange(binary, profile):
    env = {key: str(profile) for key in ("HOME", "USERPROFILE", "PATH", "SILEX_HOME",
           "SWITCHBLADE_HOME", "XDG_DATA_DIRS", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR")}
    stream = "\n".join(requests()) + "\n"
    result = subprocess.run([binary, "mcp"], env=env, cwd=profile, input=stream,
                            text=True, capture_output=True, timeout=30)
    if result.returncode or result.stderr:
        raise ValueError("MCP process failed")
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    if len(replies) != len(list(requests())) - 2:
        raise ValueError("unexpected reply count")
    for item in replies:
        body = item.get("result", {})
        if "serverInfo" in body:
            info = body["serverInfo"]
            if not info.pop("name") or not info.pop("version"):
                raise ValueError("missing identity")
        if "tools" in body:
            for tool in body["tools"]:
                if not tool.pop("description").strip():
                    raise ValueError("missing description")
        if "content" in body:
            content = body["content"]
            if len(content) != 1 or content[0]["type"] != "text":
                raise ValueError("invalid content")
            content[0]["text"] = json.loads(content[0]["text"])
    return replies


def main():
    with tempfile.TemporaryDirectory() as tmp:
        profiles = [Path(tmp) / name for name in ("reference", "candidate")]
        for profile in profiles:
            profile.mkdir()
        try:
            left, right = [exchange(Path(binary).resolve(strict=True), profile)
                           for binary, profile in zip(sys.argv[1:], profiles, strict=True)]
        except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as exc:
            raise SystemExit(f"MCP comparison failed ({type(exc).__name__})") from None
        for index, (baseline, actual) in enumerate(zip(left, right, strict=True), 1):
            if baseline != actual:
                raise SystemExit(f"MCP reply {index} differed")
        print(f"All {len(left)} MCP replies matched, including ordered tool metadata")


if __name__ == "__main__":
    main()
