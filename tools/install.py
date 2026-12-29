"""Install a trusted Silex archive for the current user. Preview first, then add --apply."""

import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import stat


LAYOUT = {
    "Linux": (".local/opt/Silex", "silex"),
    "Darwin": ("Applications/Silex", "Silex.app/Contents/MacOS/silex"),
    "Windows": ("AppData/Local/Programs/Silex", "silex.exe"),
}
PLIST = "Silex.app/Contents/Info.plist"
RESOURCES = "Silex.app/Contents/_CodeSignature/CodeResources"
RECEIPT = ".silex-receipt.json"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def check(path, directory, *, owned=True):
    info = path.lstat()
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    require(kind(info.st_mode) and not getattr(info, "st_file_attributes", 0)
            & stat.FILE_ATTRIBUTE_REPARSE_POINT, "Unexpected file type, link or junction.")
    if owned and hasattr(os, "getuid"):
        require(info.st_uid == os.getuid(), "Expected current user ownership.")
    if not directory:
        require(info.st_nlink == 1, "Unexpected linked file.")


def destination(home, system, local=None):
    require(system in LAYOUT, "Expected Linux, macOS or Windows.")
    require(home.is_absolute() and ".." not in home.parts, "Expected an absolute user home.")
    check(home, True)
    if system == "Windows" and local is not None:
        require(local.is_relative_to(home) and ".." not in local.parts and local != home,
                "Local AppData must be below the current user profile.")
        target = local / "Programs/Silex"
    else:
        target = home / LAYOUT[system][0]
    folder = home
    for part in target.relative_to(home).parts:
        folder /= part
        if os.path.lexists(folder):
            check(folder, True)
    return target


def files(root, system):
    names = [LAYOUT[system][1], "LICENSE", "README.md", "install.py"]
    if system == "Darwin":
        names.append(PLIST)
        signatures = root / RESOURCES
        for parent in ("Silex.app", "Silex.app/Contents"):
            check(root / parent, True, owned=False)
        if os.path.lexists(signatures.parent):
            check(signatures.parent, True, owned=False)
            names.append(RESOURCES)
    return names


def contents(root, system, *, installed=False):
    names = files(root, system)
    expected = {Path(name) for name in names}
    folders = {p for name in expected for p in name.parents if p != Path(".")}
    for folder in sorted(folders):
        check(root / folder, True, owned=installed)
    if installed:
        expected.add(Path(RECEIPT))
        actual = {entry.relative_to(root) for folder in [Path("."), *folders]
                  for entry in (root / folder).iterdir()}
        require(actual == expected | folders, "Unrecognized installation contents. Nothing removed.")
        check(root / RECEIPT, False)
    digests = {}
    for name in names:
        path = root / name
        check(path, False, owned=installed)
        with path.open("rb") as stream:
            digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
    receipt = {"schema": "silex.user.v1", "system": system, "files": digests}
    data = (json.dumps(receipt, sort_keys=True) + "\n").encode("ascii")
    if installed:
        with (root / RECEIPT).open("rb") as stream:
            require(stream.read(len(data) + 1) == data,
                    "Missing or modified managed files. Nothing removed.")
    return names, sorted(folders, reverse=True), data


def manage(action, source, home, system, *, local=None, apply=False):
    """Never derive a deletion target from receipt data or an arbitrary prefix."""
    require(action in ("install", "status", "uninstall"), "Unknown operation.")
    target = destination(home, system, local)
    if os.path.lexists(target):
        require(action != "install", "Destination exists. Check status or uninstall first.")
        names, folders, _ = contents(target, system, installed=True)
        if action == "status":
            return "Verified installation."
        if not apply:
            return "Would remove verified application files. User data stays in place."
        # Try the executable first. A running Windows process may hold it open.
        for name in names:
            (target / name).unlink()
        for folder in folders:
            (target / folder).rmdir()
        (target / RECEIPT).unlink()
        target.rmdir()
        return "Removed application files. User data stays in place."
    if action != "install":
        return "No managed installation."
    names, folders, receipt = contents(source, system)
    if not apply:
        return "Would create a per-user installation. No login or PATH changes."
    target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    destination(home, system, local)
    # Roll back only entries created by this invocation. Never replace a file.
    with ExitStack() as rollback:
        for path in [target, *(target / folder for folder in reversed(folders))]:
            path.mkdir(mode=0o700)
            rollback.callback(path.rmdir)
        for name in names:
            path = target / name
            with (source / name).open("rb") as src, path.open("xb") as dst:
                rollback.callback(path.unlink)
                shutil.copyfileobj(src, dst)
            path.chmod(0o700 if name == LAYOUT[system][1] else 0o600)
        with (target / RECEIPT).open("xb") as stream:
            rollback.callback((target / RECEIPT).unlink)
            stream.write(receipt)
        contents(target, system, installed=True)
        rollback.pop_all()
    return "Installed and verified. No login or PATH changes."


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Use Python 3.11 or later. Quit Silex before removal. "
               "Keep this extracted archive for uninstall and reinstall.",
    )
    parser.add_argument("action", choices=["install", "status", "uninstall"])
    parser.add_argument("--apply", action="store_true", help="Apply the selected operation")
    args = parser.parse_args()
    system = platform.system()
    local = None
    if system == "Windows":
        require(os.environ.get("LOCALAPPDATA"), "Local AppData unavailable.")
        local = Path(os.environ["LOCALAPPDATA"])
    try:
        print(manage(args.action, Path(__file__).parent, Path.home(), system,
                     local=local, apply=args.apply))
        print({
            "Linux": "Linux launcher: ~/.local/opt/Silex/silex",
            "Darwin": "macOS application: ~/Applications/Silex/Silex.app",
            "Windows": r"Windows launcher: %LOCALAPPDATA%\Programs\Silex\silex.exe",
        }[system])
    except OSError:
        raise SystemExit("Check the extracted files, permissions and running instances.") from None


if __name__ == "__main__":
    main()
