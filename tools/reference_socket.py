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

        def call(*args):
            result = subprocess.run([reference, "ctl", "--socket", sock, *args],
                                    env=env, cwd=root, timeout=20, capture_output=True)
            if result.returncode:
                raise RuntimeError(f"Reference client failed on {args[0]}")
            message = json.loads(result.stdout)
            if message.get("ok") is not True:
                raise RuntimeError(f"Request rejected on {args[0]}")
            return message["data"]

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
                assert status["running"]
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
                assert any("Rocket" in row["title"] for row in call("search", "rocket"))
                scene = call(json.dumps({"op": "dev.set", "mode": "root",
                                         "query": "Notes", "query_cursor": 2, "selected": 0}))
                assert scene["mode"] == "root" and scene["query"] == "Notes"
                assert call("hide")["visible"] is False
                assert call("status")["pinned"]
                call("quit")
                assert daemon.wait(timeout=10) == 0 and not sock.exists()
            finally:
                if daemon.poll() is None:
                    daemon.kill()
        print("Reference client passed with endpoint cleanup on", "desktop" if desktop else "daemon")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3:] == ["--desktop"])
