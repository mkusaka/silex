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


def run(argv, *, expected_exit=0, **kwargs):
    try:
        result = subprocess.run(argv, capture_output=True, timeout=150, **kwargs)
    except (OSError, subprocess.TimeoutExpired):
        raise SystemExit("Windows installer operation did not complete") from None
    if result.returncode != expected_exit:
        # Inno output may contain absolute filenames. Keep logs on the runner.
        print("Installer exit code", result.returncode)
        for line in (result.stdout + result.stderr).decode(errors="replace").splitlines():
            match = re.search(r"(?i)error on line (\d+)", line)
            if match:
                print("Setup script error on line", match.group(1))
                reason = re.search(r"(?i)(unknown (?:type|identifier)|type mismatch|invalid prototype|syntax error|duplicate identifier)(?:[: ]+'?([a-zA-Z_][a-zA-Z0-9_]{0,48})'?)?", line)
                if reason:
                    print("Compiler diagnostic", reason.group(1), reason.group(2) or "")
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


UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{8B84A4AD-C187-45B4-BB59-9EAC2555F1D7}_is1"
OWNER = r"Software\mkusaka\Silex\Setup"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
SCHEME = r"Software\Classes\silex"
COMMAND = SCHEME + r"\shell\open\command"


def registry_value(key, name):
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            return winreg.QueryValueEx(handle, name)
    except FileNotFoundError:
        return None


def key_exists(key):
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key):
            return True
    except FileNotFoundError:
        return False


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def check_archive_conflicts(setup, root):
    """Exercise both managed archive states before any normal setup run."""
    target = root / "ZIP preview" / "Silex"
    target.mkdir(parents=True)
    receipt = target / ".silex-receipt.json"
    binary = target / "silex.exe"
    receipt.write_bytes(b"archive receipt fixture")
    binary.write_bytes(b"managed bytes")
    command = [setup, *SILENT, "/NOICONS", "/TASKS=", f"/DIR={target}"]
    # Inno Setup exit code 7 is refusal during Preparing to Install.
    run(command, expected_exit=7)
    check(set(target.iterdir()) == {receipt, binary}
          and receipt.read_bytes() == b"archive receipt fixture"
          and binary.read_bytes() == b"managed bytes", "Setup modified the managed archive")
    journal = target.parent / ".silex-upgrade"
    journal.mkdir()
    previous = journal / "previous"
    target.rename(previous)
    run(command, expected_exit=7)
    check(not target.exists() and set(journal.iterdir()) == {previous}
          and (previous / receipt.name).read_bytes() == b"archive receipt fixture"
          and (previous / binary.name).read_bytes() == b"managed bytes",
          "Setup replaced an interrupted archive upgrade")


def smoke(setup):
    if (platform.system() != "Windows" or os.environ.get("GITHUB_ACTIONS") != "true"
            or os.environ.get("SILEX_SETUP_RUNNER") != "github-hosted"):
        raise SystemExit("Use a disposable GitHub-hosted Windows runner for the setup smoke test")
    import winreg

    shortcut = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Silex.lnk"
    check(not shortcut.exists() and not any(map(key_exists, [UNINSTALL, OWNER, SCHEME]))
          and registry_value(RUN, "Silex") is None,
          "Refusing to touch pre-existing Silex registrations")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    original = registry_value("Environment", "Path")
    before, kind = original if original is not None else ("", winreg.REG_EXPAND_SZ)
    check(kind in (winreg.REG_SZ, winreg.REG_EXPAND_SZ), "Unsupported runner PATH type")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        check_archive_conflicts(setup, root)
        check(not any(map(key_exists, [UNINSTALL, OWNER, SCHEME]))
              and registry_value(RUN, "Silex") is None
              and registry_value("Environment", "Path") == original and not shortcut.exists(),
              "Refused setup changed shell integration")
        app = root / "Silex test"
        exe = app / "silex.exe"
        uninstall = app / "uninstall/unins000.exe"
        keep = app / "unmanaged.txt"
        delimiter = ";" if before and not before.endswith(";") else ""
        expected_path = (before + delimiter + str(app), kind)
        expected_run = (f'"{exe}" --background', winreg.REG_SZ)
        expected_command = (f'"{exe}" "%1"', winreg.REG_SZ)
        home = root / "profile home"
        home.mkdir()
        check(not app.exists(), "Expected a fresh temporary install directory")
        try:
            for attempt, tasks in enumerate(["", "addtopath,protocol,autostart",
                                             "addtopath,protocol,autostart"]):
                run([setup, *SILENT, "/NOICONS", f"/TASKS={tasks}", f"/DIR={app}"])
                for installed, source in [(exe, EXE), (app / "README.md", ROOT / "README.md"),
                                          (app / "LICENSE", ROOT / "LICENSE")]:
                    check(installed.is_file() and digest(installed) == digest(source),
                          "Unexpected setup payload")
                check(uninstall.is_file() and not shortcut.exists(), "Wrong uninstaller or icon state")
                check(registry_value(UNINSTALL, "DisplayVersion") == (version, winreg.REG_SZ),
                      "Missing Apps and Features version")
                check(registry_value("Environment", "Path") == (expected_path if tasks else original),
                      "Incorrect PATH insertion or duplicate registration")
                check(registry_value(RUN, "Silex") == (expected_run if tasks else None),
                      "Incorrect sign-in command")
                check(registry_value(COMMAND, "") == (expected_command if tasks else None),
                      "Incorrect protocol command")
                if tasks:
                    check(registry_value(SCHEME, "URL Protocol") == ("", winreg.REG_SZ)
                          and registry_value(SCHEME, "") == ("URL:Silex Protocol", winreg.REG_SZ)
                          and registry_value(SCHEME + r"\DefaultIcon", "") == (f"{exe},0", winreg.REG_SZ),
                          "Incomplete protocol registration")
                else:
                    check(not key_exists(SCHEME), "Setup registered the protocol without consent")
                env = environment(home)
                check(run([exe, "--version"], cwd=home, env=env).strip() == f"silex {version}".encode(),
                      "Incorrect installed version")
                validate(run([exe, "--demo", "ctl", "search", "20% off 150"], cwd=home, env=env))
                if not attempt:
                    keep.write_bytes(b"preserve")
                else:
                    check(keep.read_bytes() == b"preserve", "Reinstall changed an unmanaged file")
        finally:
            if uninstall.is_file():
                run([uninstall, *SILENT])
                for _ in range(100):
                    if not exe.exists() and not uninstall.exists():
                        break
                    time.sleep(0.1)
        check(not any(p.exists() for p in [exe, uninstall, app / "LICENSE", app / "README.md"])
              and keep.read_bytes() == b"preserve", "Unexpected installer ownership after removal")
        check(registry_value("Environment", "Path") == original,
              "Uninstall did not restore the original user PATH and type")
        check(not any(map(key_exists, [UNINSTALL, OWNER, SCHEME]))
              and registry_value(RUN, "Silex") is None and not shortcut.exists(),
              "Uninstall left owned registrations")
    print("Windows setup, opt-in integration, reinstall, demo search and removal passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    try:
        installer = build()
        if args.smoke:
            smoke(installer)
    except (OSError, KeyError):
        raise SystemExit("Unable to inspect Windows setup inputs or ownership") from None
