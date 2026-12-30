"""Compare offline JSON requests across processes with disposable profiles."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile


def steps():
    yield {"op": "status"}
    yield {"op": "state"}
    yield {"op": "commands"}
    yield {"op": "search", "query": "weather", "limit": 1}
    # Linux has at least 50 matches for this prefix. Check the exact ordered
    # results around the default and maximum without relying on installed apps.
    yield {"op": "search", "query": "s"}
    for limit in (0, 1, 9, 10, 11, 49, 50, 51, 2**32 - 1):
        yield {"op": "search", "query": "s", "limit": limit}
    for query in ("", "  ", "日本語", "--socket", "--limit 1", "settings clipboard"):
        yield {"op": "search", "query": query}
    yield {"op": "config.list"}
    for key, value in [
        ("window_gaps", 9),
        ("accent", "copper"),
        ("search.files", False),
        ("search.fallbacks", ["g", "ai"]),
    ]:
        yield {"op": "config.get", "key": key}
        yield {"op": "config.set", "key": key, "value": value}
        yield {"op": "config.get", "key": key}
        yield {"op": "config.reset", "key": key}
        yield {"op": "config.get", "key": key}
    yield {"op": "config.set", "key": "window_gaps", "value": 4}
    yield {"op": "config.reset", "all": True}
    yield {"op": "config.list"}
    yield {"op": "config.reset", "key": " accent ", "all": None}
    yield {"op": "config.reset", "key": None, "all": True}
    yield {"op": "config.reset", "key": " ", "all": True}
    yield {"op": "snippets.list"}
    yield {"op": "snippets.add", "keyword": ";sample", "name": "Fixture", "content": "One\nTwo"}
    yield {"op": "snippets.add", "name": "Generated", "content": "Sample text"}
    yield {"op": "snippets.list"}
    yield {"op": "status"}
    yield {"op": "search", "query": ";sample"}
    yield {"op": "snippets.remove", "keyword": ";sample"}
    yield {"op": "snippets.remove", "keyword": ";sample2"}
    yield {"op": "snippets.list"}
    yield {"op": "quicklinks.list"}
    yield {"op": "quicklinks.add", "keyword": "sample", "name": "Fixture", "symbol": "book",
           "app": "Browser", "url": "https://example.invalid/{query}"}
    yield {"op": "quicklinks.add", "keyword": "sample2", "orig_keyword": "sample",
           "url": "https://example.invalid/new"}
    yield {"op": "quicklinks.list"}
    yield {"op": "state"}
    yield {"op": "commands"}
    yield {"op": "search", "query": "sample2"}
    yield {"op": "quicklinks.remove", "keyword": "sample2"}
    yield {"op": "quicklinks.list"}


def failures():
    yield {"op": "config.reset"}
    yield {"op": "config.reset", "key": False}
    yield {"op": "config.reset", "key": None, "all": 1}
    yield {"op": "config.reset", "key": "accent", "all": True}
    yield {"op": "config.reset", "key": "--all"}
    yield {"op": "config.get", "key": False}
    yield {"op": "config.set", "key": "accent", "value": None}
    yield {"op": "config.set", "key": "accent"}
    yield {"op": "config.set", "key": "hotkey", "value": "fixture"}
    yield {"op": "config.get", "key": "fixture.unknown"}
    yield {"op": "config.set", "key": "accent", "value": "invalid-value"}
    yield {"op": "snippets.add", "name": "Empty", "content": " "}
    yield {"op": "snippets.remove", "keyword": ";sample"}
    yield {"op": "quicklinks.remove", "keyword": "sample2"}
    yield '{"op":'


def run(binary, profile, request, success):
    env = {key: str(profile) for key in (
        "SILEX_HOME", "SWITCHBLADE_HOME", "HOME", "USERPROFILE", "PATH",
        "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_DIRS",
    )}
    env.update(TZ="UTC", LANG="C.UTF-8")
    payload = request if isinstance(request, str) else json.dumps(request)
    process = subprocess.run([binary, "ctl", payload], env=env, cwd=profile,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    if process.returncode != (0 if success else 1) or process.stderr:
        raise ValueError("unexpected exit status or stderr")
    response = json.loads(process.stdout)
    if response.get("ok") is not success:
        raise ValueError("unexpected response status")
    if success and request["op"] in ("status", "state"):
        if not response["data"].pop("version"):
            raise ValueError("missing build version")
    if success and request["op"] == "commands":
        sizes = tuple(len(response["data"][key]) for key in ("views", "commands", "settings_tabs"))
        if sizes != (19, 79, 9):
            raise ValueError("unexpected Linux discovery inventory")
    if success and request["op"] == "search" and request["query"] == "s":
        expected = min(request.get("limit") or 10, 50)
        if len(response["data"]) != expected:
            raise ValueError("unexpected search boundary")
    return response


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        hosts = [(binary.resolve(strict=True), Path(tmp) / name) for name, binary in
                 [("reference", args.reference), ("candidate", args.candidate)]]
        for _, profile in hosts:
            profile.mkdir()
        requests = [(r, True) for r in steps()] + [(r, False) for r in failures()]
        for index, (request, success) in enumerate(requests, 1):
            op = "malformed" if isinstance(request, str) else request["op"]
            try:
                baseline, candidate = [run(b, p, request, success) for b, p in hosts]
            except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
                raise SystemExit(f"Raw control step {index} ({op}) failed: {type(exc).__name__}") from None
            if baseline != candidate:
                raise SystemExit(f"Raw control step {index} ({op}) differed")
    print(f"All {len(requests)} offline JSON control steps matched")


if __name__ == "__main__":
    main()
