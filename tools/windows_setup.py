"""Build an unsigned per-user preview and exercise it on disposable hosted runners."""

import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tempfile
import time
import tomllib

from footprint import environment, validate

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "target/release/silex.exe"
SILENT = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]


def run(argv, **kwargs):
    try:
        result = subprocess.run(argv, capture_output=True, timeout=150, **kwargs)
    except (OSError, subprocess.TimeoutExpired):
        raise SystemExit("Windows installer operation did not complete") from None
    if result.returncode:
        # Inno output may contain absolute filenames. Keep logs on the runner.
        print("Installer exit code", result.returncode)
        for line in (result.stdout + result.stderr).decode(errors="replace").splitlines():
            match = re.search(r"(?i)error on line (\d+)", line)
            if match:
                print("Setup script error on line", match.group(1))
        raise SystemExit("Windows installer operation failed")
    return result.stdout


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def build():
    if platform.system() != "Windows" or platform.machine().lower() not in {"amd64", "x86_64"}:
        raise SystemExit("The installer targets Windows x64")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise SystemExit("Expected a numeric package version")
    compiler = Path(os.environ["ProgramFiles(x86)"]) / "Inno Setup 6/ISCC.exe"
    if not compiler.is_file():
        located = shutil.which("ISCC.exe")
        if not located:
            raise SystemExit("Install Inno Setup 6 to build the Windows installer")
        compiler = Path(located)
    name = f"silex-{version}-windows-x64-setup"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    run([compiler, "/Qp", f"/O{dist}", f"/F{name}", f"/DSourceRoot={ROOT}",
         f"/DVersion={version}", ROOT / "packaging/windows/silex.iss"])
    artifact = dist / (name + ".exe")
    artifact.with_suffix(".exe.sha256").write_text(
        f"{digest(artifact)}  {artifact.name}\n", encoding="ascii", newline="\n")
    return artifact


def smoke(setup):
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("SILEX_SETUP_RUNNER") != "github-hosted":
        raise SystemExit("Use a disposable GitHub-hosted runner for the setup smoke test")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        app = root / "Silex test"
        exe = app / "silex.exe"
        uninstall = app / "uninstall/unins000.exe"
        keep = app / "unmanaged.txt"
        for attempt in range(2):
            run([setup, *SILENT, "/NOICONS", "/TASKS=", f"/DIR={app}"])
            if digest(exe) != digest(EXE) or not uninstall.is_file():
                raise SystemExit("Unexpected setup payload")
            validate(run([exe, "--demo", "ctl", "search", "20% off 150"],
                         cwd=root, env=environment(root)))
            if not attempt:
                keep.write_bytes(b"preserve")
        run([uninstall, *SILENT])
        for _ in range(100):
            if not exe.exists() and not uninstall.exists():
                break
            time.sleep(0.1)
        if exe.exists() or uninstall.exists() or keep.read_bytes() != b"preserve":
            raise SystemExit("Unexpected installer ownership after removal")
    print("Windows setup, reinstall, cold demo search and removal passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    installer = build()
    if args.smoke:
        smoke(installer)
