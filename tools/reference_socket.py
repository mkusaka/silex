"""Run the unmodified v0.1.3 client against an isolated Silex demo daemon."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def main(reference, binary):
    with tempfile.TemporaryDirectory() as name:
        root = Path(name)
        sock = root / "daemon.sock"
        env = dict(HOME=name, SWITCHBLADE_HOME=name, SILEX_HOME=name,
                   XDG_DATA_HOME=name, XDG_CONFIG_HOME=name, XDG_RUNTIME_DIR=name,
                   PATH=os.defpath, LANG="C.UTF-8",
                   LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))

        def call(*args):
            result = subprocess.run([reference, "ctl", "--socket", sock, *args],
                                    env=env, cwd=root, timeout=20, capture_output=True)
            if result.returncode:
                raise RuntimeError(f"Reference client failed on {args[0]}")
            message = json.loads(result.stdout)
            if message.get("ok") is not True:
                raise RuntimeError(f"Request rejected on {args[0]}")
            return message["data"]

        with subprocess.Popen([binary, "--demo", "--headless-daemon", "--socket", sock],
                              cwd=root, env=env, stdout=subprocess.DEVNULL) as daemon:
            try:
                for _ in range(200):
                    if sock.exists() or daemon.poll() is not None:
                        break
                    time.sleep(.02)
                assert sock.exists() and call("status")["running"]
                assert call("show")["visible"]
                assert call("pin", "on")["pinned"]
                assert call("mode", "emoji")["mode"] == "emoji"
                assert any("Rocket" in row["title"] for row in call("search", "rocket"))
                assert call("hide")["visible"] is False
                assert call("status")["pinned"]
                call("quit")
                assert daemon.wait(timeout=10) == 0 and not sock.exists()
            finally:
                if daemon.poll() is None:
                    daemon.kill()
        print("Reference client completed eight requests and the demo daemon removed its socket")


if __name__ == "__main__":
    main(*(Path(arg).resolve() for arg in sys.argv[1:]))
