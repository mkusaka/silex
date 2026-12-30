"""Install a trusted Silex archive for the current user. Preview first, then add --apply."""

import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat


LAYOUT = {
    "Linux": (".local/opt/Silex", "silex"),
    "Darwin": ("Applications/Silex", "Silex.app/Contents/MacOS/silex"),
    "Windows": ("AppData/Local/Programs/Silex", "silex.exe"),
}
LOGIN_HELPER = "Silex.app/Contents/MacOS/silex-login"
LINK_BUNDLE = "Silex.app/Contents/Helpers/Silex Links.app"
LINK_HELPER = LINK_BUNDLE + "/Contents/MacOS/silex-links"
LINK_PLIST = LINK_BUNDLE + "/Contents/Info.plist"
LINK_RESOURCES = LINK_BUNDLE + "/Contents/_CodeSignature/CodeResources"
APP_ICON = "Silex.app/Contents/Resources/Silex.icns"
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


def files(root, system, *, installed):
    names = [LAYOUT[system][1], "LICENSE", "README.md", "install.py"]
    # Earlier v1 receipts predate the installation guide. Removing the guide
    # from a newer installation still changes its expected receipt.
    if not installed or os.path.lexists(root / "INSTALL.md"):
        names.append("INSTALL.md")
    if system == "Darwin":
        names.append(PLIST)
        signatures = root / RESOURCES
        for parent in ("Silex.app", "Silex.app/Contents", "Silex.app/Contents/MacOS"):
            check(root / parent, True, owned=False)
        # Verify older receipts against their original file set.
        if not installed or os.path.lexists(root / LOGIN_HELPER):
            names.append(LOGIN_HELPER)
        # An earlier valid receipt can describe a bundle without Resources.
        if not installed or os.path.lexists((root / APP_ICON).parent):
            names.append(APP_ICON)
        if not installed or os.path.lexists(root / "Silex.app/Contents/Helpers"):
            names.extend((LINK_HELPER, LINK_PLIST))
            if os.path.lexists(signatures.parent):
                names.append(LINK_RESOURCES)
        if os.path.lexists(signatures.parent):
            check(signatures.parent, True, owned=False)
            names.append(RESOURCES)
    return names


def contents(root, system, *, installed=False):
    check(root, True, owned=installed)
    names = files(root, system, installed=installed)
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


def stage(source, target, system, payload):
    names, folders, receipt = payload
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
            path.chmod(0o700 if name in (LAYOUT[system][1], LOGIN_HELPER, LINK_HELPER) else 0o600)
        with (target / RECEIPT).open("xb") as stream:
            rollback.callback((target / RECEIPT).unlink)
            stream.write(receipt)
        require(contents(target, system, installed=True)[2] == receipt, "Copy verification failed.")
        rollback.pop_all()


def remove(target, payload):
    names, folders, _ = payload
    # Try the executable first. A running Windows process may hold it open.
    for name in names:
        (target / name).unlink()
    for folder in folders:
        (target / folder).rmdir()
    (target / RECEIPT).unlink()
    target.rmdir()


def fingerprint(payload):
    return hashlib.sha256(payload[2]).hexdigest()


def recover(target, work, system, apply):
    """Resolve only the three states of the two directory renames."""
    check(work, True)
    marker = work / "transaction"
    check(marker, False)
    with marker.open("rb") as stream:
        record = stream.read(256)
    match = re.fullmatch(rb"silex\.upgrade\.v1 ([0-9a-f]{64}) ([0-9a-f]{64})\n", record)
    require(match, "Unrecognized upgrade record.")
    before, after = (part.decode("ascii") for part in match.groups())
    previous, candidate = work / "previous", work / "candidate"
    entries = set(work.iterdir())
    require(entries <= {previous, candidate, marker}, "Unexpected files beside the upgrade.")
    installed = os.path.lexists(target)

    def verified(path, expected):
        payload = contents(path, system, installed=True)
        require(fingerprint(payload) == expected, "Installation changed during upgrade.")
        return payload

    if previous not in entries:
        # Staging failed, or the first rename has not happened.
        verified(target, before)
        old = None
    else:
        old = verified(previous, before)
    staged = verified(candidate, after) if candidate in entries else None
    if old and installed:
        require(not staged, "Conflicting upgrade destinations.")
        verified(target, after)
    if not apply:
        return "Verified pending upgrade. Apply recovery to finish or restore."
    if old:
        if installed:
            remove(previous, old)
        else:
            previous.rename(target)
    if staged:
        remove(candidate, staged)
    marker.unlink()
    work.rmdir()
    return "Recovered installation."


def upgrade(source, target, work, system, current, apply):
    require(source.resolve() != target.resolve(), "Use the new extracted archive for upgrades.")
    incoming = contents(source, system)
    if not apply:
        return "Would replace the verified application. User data stays in place."
    work.mkdir(mode=0o700)
    marker = work / "transaction"
    with marker.open("xb") as stream:
        stream.write(f"silex.upgrade.v1 {fingerprint(current)} {fingerprint(incoming)}\n".encode("ascii"))
        stream.flush()
        os.fsync(stream.fileno())
    try:
        candidate = work / "candidate"
        stage(source, candidate, system, incoming)
        require(contents(target, system, installed=True) == current, "Existing installation changed.")
        target.rename(work / "previous")
        require(not os.path.lexists(target), "Destination changed during upgrade.")
        candidate.rename(target)
    except (OSError, SystemExit):
        recover(target, work, system, True)
        raise
    recover(target, work, system, True)
    return "Upgraded and verified. User data stays in place."


ACTIONS = ("install", "status", "upgrade", "recover", "uninstall")


def manage(action, source, home, system, *, local=None, apply=False):
    """Never derive a deletion target from receipt data or an arbitrary prefix."""
    require(action in ACTIONS, "Unknown operation.")
    target = destination(home, system, local)
    work = target.with_name(".silex-upgrade")
    if os.path.lexists(work):
        require(action == "recover", "Pending upgrade. Inspect with recover first.")
        return recover(target, work, system, apply)
    if action == "recover":
        return "No pending upgrade."
    if os.path.lexists(target):
        require(action != "install", "Destination exists. Check status or upgrade first.")
        current = contents(target, system, installed=True)
        if action == "status":
            return "Verified installation."
        if action == "upgrade":
            return upgrade(source, target, work, system, current, apply)
        if not apply:
            return "Would remove verified application files. User data stays in place."
        remove(target, current)
        return "Removed application files. User data stays in place."
    require(action != "upgrade", "Install before upgrading.")
    if action != "install":
        return "No managed installation."
    payload = contents(source, system)
    if not apply:
        return "Would create a per-user installation. No login or PATH changes."
    target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    destination(home, system, local)
    stage(source, target, system, payload)
    return "Installed and verified. No login or PATH changes."


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Use Python 3.11 or later. Quit Silex before removal. "
               "Keep this extracted archive for uninstall and reinstall.",
    )
    parser.add_argument("action", choices=ACTIONS)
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
