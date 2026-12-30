"""Run the unmodified v0.1.3 client against an isolated Silex demo daemon."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


def main(reference, binary, desktop):
    with tempfile.TemporaryDirectory() as name:
        root = Path(name)
        sock = root / "daemon.sock"
        env = dict(HOME=name, SWITCHBLADE_HOME=name, SILEX_HOME=name,
                   XDG_DATA_HOME=name, XDG_CONFIG_HOME=name, XDG_RUNTIME_DIR=name,
                   PATH=os.defpath, LANG="C.UTF-8",
                   LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))

        flags = ["--demo"]
        if desktop:
            source = Path(__file__).resolve().parents[1] / "examples/shaders"
            shaders = shutil.copytree(source, root / "shaders")
            flags.extend(["--shader-dir", shaders])
            env.update({key: os.environ[key] for key in ("DISPLAY", "XAUTHORITY")
                        if key in os.environ})
            env.update(SILEX_NO_HOTKEY="1", WGPU_BACKEND="vulkan")
        else:
            flags.append("--headless-daemon")

        def call(*args, error=None):
            result = subprocess.run([reference, "ctl", "--socket", sock, *args],
                                    env=env, cwd=root, timeout=20, capture_output=True)
            command = "JSON request" if args[0].startswith("{") else args[0]
            if result.returncode != (0 if error is None else 1):
                raise RuntimeError(f"Reference client failed on {command}")
            message = json.loads(result.stdout)
            if error is not None:
                assert message == {"ok": False, "error": error}
                return
            if message.get("ok") is not True:
                raise RuntimeError(f"Request rejected on {command}")
            return message["data"]

        def raw(op, *, error=None, **fields):
            return call(json.dumps({"op": op, **fields}), error=error)

        with subprocess.Popen([binary, *flags, "--socket", sock],
                              cwd=root, env=env, stdout=subprocess.DEVNULL) as daemon:
            try:
                for _ in range(200):
                    if sock.exists() or daemon.poll() is not None:
                        break
                    time.sleep(.02)
                assert sock.exists()
                # Endpoint ownership precedes the initial GPU frame.
                if desktop:
                    for _ in range(15):
                        try:
                            status = call("status")
                            break
                        except RuntimeError:
                            if daemon.poll() is not None:
                                raise
                            time.sleep(.2)
                    else:
                        raise RuntimeError("Desktop did not answer")
                else:
                    status = call("status")
                assert status["running"] and status["demo"]
                assert status["headless"] is (not desktop)
                assert status["channel"] == "stable"
                assert status["socket"] == str(sock)
                for key in ("apps", "files", "snippets", "quicklinks", "clipboard_count"):
                    assert type(status[key]) is int and status[key] >= 0
                assert status["apps"] and status["snippets"] and status["clipboard_count"]
                before = raw("config.get", key=" appearance ")
                assert before["key"] == "appearance"
                raw("config.reset", key="appearance", all=True,
                    error="specify either 'key' or 'all: true', not both")
                raw("config.reset", key=None, all=True, error="profile writes disabled in demo")
                raw("config.set", key="appearance", value=None, error="value is required")
                raw("fixture.unknown", error="unknown op: fixture.unknown")
                raw("quit", extra=True, error="invalid control arguments")
                assert raw("config.get", key="appearance") == before
                assert raw("state")["running"]
                view = call("inspect")
                assert raw("tree", mode="  ")["mode"] == view["mode"]
                lines = call("logs", "--limit", "0")["lines"]
                assert lines and lines == raw("logs", limit=50)["lines"]
                assert call("show")["visible"]
                if desktop:
                    def wait_for_shader(previous):
                        deadline = time.monotonic() + 25
                        while time.monotonic() < deadline:
                            generation = call("status")["shader_reload_gen"]
                            if generation > previous:
                                return generation
                            time.sleep(.15)
                        raise RuntimeError("Shader generation did not advance")

                    initial = wait_for_shader(0)
                    assert call("reload-shaders")["queued"]
                    manual = wait_for_shader(initial)
                    part = shaders / "ui_types.wgsl"
                    part.write_text(part.read_text() + "\n// automatic reload\n")
                    wait_for_shader(manual)
                assert call("pin", "on")["pinned"]
                assert call("mode", "emoji")["mode"] == "emoji"
                assert raw("state")["mode"] == "emoji"
                assert any("Rocket" in row["title"] for row in call("search", "rocket"))
                scene = call(json.dumps({"op": "dev.set", "mode": "root",
                                         "query": "Notes", "query_cursor": 2, "selected": 0}))
                assert scene["mode"] == "root" and scene["query"] == "Notes"
                assert call("hide")["visible"] is False
                # Use the original client's raw JSON transport with the same
                # socket for every transition. No real host actions are required.
                for operation, link, mode in [
                    ("open_url", "switchblade://search?q=private-marker%20C++", "root"),
                    ("open", "switchblade://command/emoji", "emoji"),
                    ("open-url", "silex://mode/prefs?tab=hotkeys", "settings"),
                    ("open_url", "silex://mode/emoji?q=private-marker", "emoji"),
                ]:
                    assert raw(operation, url=link) == {
                        "outcome": "opened", "mode": mode, "visible": True,
                    }
                for link, message in [
                    ("silex://command/restart", "command is not a navigation target"),
                    ("silex://command/media_next", "command is not a navigation target"),
                    ("silex://command/paste_deck", "private view requires desktop"),
                    ("silex://search?q=%ff", "invalid UTF-8"),
                ]:
                    raw("open_url", url=link, error=message)
                    assert raw("state")["mode"] == "emoji"
                logs = raw("logs", limit=50)["lines"]
                assert logs and not any("private-marker" in entry for entry in logs)
                assert call("hide")["visible"] is False
                assert call("status")["pinned"]
                reply = call("quit")
                assert reply == {"quitting": True}
                assert daemon.wait(timeout=10) == 0 and not sock.exists()
            finally:
                if daemon.poll() is None:
                    daemon.kill()
        print("Reference client passed with endpoint cleanup on", "desktop" if desktop else "daemon")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3:] == ["--desktop"])
