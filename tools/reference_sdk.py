"""Exercise the actual Rust guest inside an isolated reference launcher on Linux."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def exercise(root, binary, guest, validate_only, template=None):
    source = root / "smoke"
    source.mkdir()
    profile = root / "profile"
    profile.mkdir()
    manifest = Path(__file__).resolve().parents[1] / "sdk/smoke/switchblade.toml"
    slug = "rust-smoke"
    if template is not None:
        import tomllib

        if not validate_only:
            raise ValueError("Template checks require --validate-only")
        manifest = template / "switchblade.toml"
        slug = tomllib.loads(manifest.read_text(encoding="utf-8"))["slug"]
    shutil.copyfile(manifest, source / manifest.name)
    shutil.copyfile(guest, source / "plugin.wasm")
    env = {
        "PATH": os.defpath,
        "HOME": str(root),
        "XDG_RUNTIME_DIR": str(root),
        "SWITCHBLADE_HOME": str(profile),
        "SILEX_HOME": str(profile),
        "SWITCHBLADE_CONTROL_SOCK": str(root / "ctl.sock"),
        "LANG": "C.UTF-8",
    }

    def call(*args):
        result = subprocess.run(
            [binary, *args], env=env, cwd=root, capture_output=True, timeout=15
        )
        if result.returncode:
            raise RuntimeError(f"Reference {args[0]} {args[1]} failed")
        return result.stdout.decode()

    call("ext", "validate", str(source))
    call("ext", "install", str(source), "--yes")
    key = f"ext:{slug}/hello"
    if key not in call("ext", "list", "--json"):
        raise RuntimeError("Missing installed SDK command")
    print("Reference host validated and installed the Rust guest.", flush=True)
    if validate_only:
        return

    # Headless mode substitutes a demo registry. Start the live app on its own
    # virtual display so clipboard and notifications cannot reach a user session.
    with subprocess.Popen(
        ["xvfb-run", "-a", binary], cwd=root, env=env, start_new_session=True,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ) as daemon:
        try:
            for _ in range(150):
                if daemon.poll() is not None:
                    raise RuntimeError("Reference launcher exited before readiness")
                if (root / "ctl.sock").is_socket():
                    if json.loads(call("ctl", "status"))["data"]["running"]:
                        break
                time.sleep(0.2)
            else:
                raise RuntimeError("Reference control socket not ready")

            reply = json.loads(call("ctl", "run", key))
            if not reply["ok"] or reply["data"].get("key") != key:
                raise RuntimeError("Reference launcher resolved a different command")
            for _ in range(20):
                if "[INFO] Silex SDK smoke completed" in call("ext", "logs", "rust-smoke"):
                    print("Rust guest completed copy and toast on the reference host.")
                    return
                time.sleep(0.1)
            raise RuntimeError("Guest did not log completion")
        finally:
            try:
                if daemon.poll() is None and (root / "ctl.sock").is_socket():
                    call("ctl", "quit")
                    daemon.wait(timeout=5)
            finally:
                if daemon.poll() is None:
                    os.killpg(daemon.pid, 9)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("guest", type=Path)
    parser.add_argument("--validate-only", action="store_true")
    parser.add_argument("--template", type=Path, help="Generated ext new directory (validation only)")
    args = parser.parse_args()
    if args.template and not args.validate_only:
        parser.error("--template requires --validate-only")
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(directory), args.binary.resolve(), args.guest.resolve(), args.validate_only, args.template)
