"""Rehearse owned installation layouts with tiny, inert payloads."""

import json
import os
from pathlib import Path
import tempfile
from unittest.mock import patch

if __package__:
    from . import install
else:
    import install


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def refuses(operation):
    try:
        operation()
    except (SystemExit, OSError):
        return
    raise SystemExit("Unsafe installer operation accepted")


class Interrupted(Exception):
    """Simulate a process exiting without running upgrade error handling."""


def without_receiver(target, signed):
    """Remove only the URL receiver and return the earlier file manifest."""
    data = json.loads((target / install.RECEIPT).read_bytes())
    for name in (install.LINK_HELPER, install.LINK_PLIST):
        del data["files"][name]
        (target / name).unlink()
    if signed:
        del data["files"][install.LINK_RESOURCES]
        (target / install.LINK_RESOURCES).unlink()
        (target / install.LINK_RESOURCES).parent.rmdir()
    for name in ("Contents/MacOS", "Contents", "."):
        (target / install.LINK_BUNDLE / name).rmdir()
    (target / install.LINK_BUNDLE).parent.rmdir()
    return data


def check(system, root, *, signed=False):
    home = root / "test account"
    source = root / "extracted archive"
    home.mkdir()
    profile = home / "profile"
    profile.mkdir()
    sentinel = profile / "settings"
    sentinel.write_bytes(b"preserve")
    local = home / "Local AppData" if system == "Windows" else None
    binary = install.LAYOUT[system][1]
    targets = [binary, "LICENSE", "README.md", "install.py", "INSTALL.md"]
    if system == "Darwin":
        targets.extend([install.PLIST, install.APP_ICON, install.LOGIN_HELPER,
                        install.LINK_HELPER, install.LINK_PLIST])
        if signed:
            targets.extend([install.RESOURCES, install.LINK_RESOURCES])
    for name in targets:
        path = source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"sample")
    target = install.destination(home, system, local)

    def run(action, apply=True):
        return install.manage(action, source, home, system, local=local, apply=apply)

    refuses(lambda: run("upgrade"))
    for name in targets:
        asset = source / name
        asset.unlink()
        refuses(lambda: run("install"))
        require(not target.exists(), "Missing source asset allowed an install")
        asset.write_bytes(b"sample")
    run("install", False)
    require(list(home.iterdir()) == [profile], "Preview wrote files")
    require(run("status") == "No managed installation.", "Unexpected clean status")
    if system == "Windows":
        refuses(lambda: install.destination(home, system, root / "other account"))
        refuses(lambda: install.destination(home, system, home / ".." / "outside"))
    # A managed archive owns no shell entries, even when a user has
    # deliberately chosen names matching those of the distribution packages.
    shell_files = {}
    if system == "Linux":
        for relative in (".local/bin/silex",
                         ".local/share/applications/io.github.mkusaka.silex.desktop",
                         ".local/share/icons/hicolor/512x512/apps/silex.png",
                         ".config/autostart/io.github.mkusaka.silex.desktop",
                         ".config/mimeapps.list"):
            path = home / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            shell_files[path] = f"owned by user: {relative}".encode()
            path.write_bytes(shell_files[path])
    target.mkdir(parents=True)
    refuses(lambda: run("install"))
    refuses(lambda: run("uninstall"))
    require(target.is_dir(), "Unmanaged directory removed")
    target.rmdir()

    run("install")
    refuses(lambda: run("install"))
    refuses(lambda: run("remove-all"))
    require(run("status") == "Verified installation.", "Status check failed")
    for name in targets:
        asset = target / name
        asset.unlink()
        for action in ("status", "uninstall", "upgrade"):
            refuses(lambda: run(action))
        require((target / install.RECEIPT).is_file(), "Incomplete installation was modified")
        asset.write_bytes(b"sample")
    run("uninstall", False)
    require((target / binary).is_file(), "Preview removed the executable")
    for name in [binary, "LICENSE", install.RECEIPT]:
        path = target / name
        original = path.read_bytes()
        path.write_bytes(b"changed")
        refuses(lambda: run("uninstall"))
        refuses(lambda: run("upgrade"))
        require((target / binary).is_file(), "Uninstall removed files before validation")
        path.write_bytes(original)
    extra = target / "other data"
    extra.write_bytes(b"unrelated")
    refuses(lambda: run("uninstall"))
    require(extra.read_bytes() == b"unrelated", "Unexpected file removed")
    extra.unlink()
    # Windows may require an extra privilege for symlinks. Never request it.
    try:
        extra.symlink_to(sentinel)
    except (NotImplementedError, OSError):
        pass
    else:
        refuses(lambda: run("uninstall"))
        extra.unlink()
        path = target / "LICENSE"
        path.unlink()
        path.symlink_to(sentinel)
        refuses(lambda: run("uninstall"))
        path.unlink()
        path.write_bytes(b"sample")
    work = target.with_name(".silex-upgrade")
    (source / binary).write_bytes(b"next version")
    run("upgrade", False)
    require((target / binary).read_bytes() == b"sample" and not work.exists(),
            "Upgrade preview modified the installation")
    original = Path.rename

    def fail_activation(path, dest):
        if path.name == "candidate":
            raise OSError("simulated in-use executable")
        return original(path, dest)

    with patch.object(Path, "rename", fail_activation):
        refuses(lambda: run("upgrade"))
    require(not work.exists() and (target / binary).read_bytes() == b"sample",
            "Failed activation did not restore original installation")

    # Interrupt after each rename separately. Recovery may discard the candidate
    # only when the old version was not replaced at its installed path.
    for phase in ("Silex", "candidate"):
        def interrupt(path, dest):
            moved = original(path, dest)
            if path.name == phase:
                raise Interrupted()
            return moved

        with patch.object(Path, "rename", interrupt):
            try:
                run("upgrade")
            except Interrupted:
                pass
            else:
                raise SystemExit("Missing simulated interruption")
        refuses(lambda: run("install"))
        refuses(lambda: run("uninstall"))
        require(work.is_dir(), "Interrupted upgrade lost its journal")
        extra = work / "unrelated"
        extra.write_bytes(b"retain")
        refuses(lambda: run("recover"))
        require(extra.read_bytes() == b"retain", "Recovery changed unknown files")
        extra.unlink()
        run("recover", False)
        require(work.is_dir(), "Recovery preview changed the upgrade")
        run("recover")
        expected = b"sample" if phase == "Silex" else b"next version"
        require((target / binary).read_bytes() == expected and not work.exists(),
                "Unexpected state after recovery")
    receipt = target / install.RECEIPT
    data = json.loads(receipt.read_bytes())
    if system == "Darwin":
        # Losing the entire subtree from a new installation is different
        # from upgrading a receipt created before the URL receiver existed.
        data = without_receiver(target, signed)
        refuses(lambda: run("status"))
        refuses(lambda: run("upgrade"))
        receipt.write_bytes((json.dumps(data, sort_keys=True) + "\n").encode("ascii"))
        require(run("status") == "Verified installation.", "Rejected pre-receiver receipt")
        run("upgrade", False)
        require(not (target / install.LINK_BUNDLE).exists(), "Preview installed a receiver")
        run("upgrade")
        require((target / install.LINK_HELPER).read_bytes() == b"sample"
                and (target / install.LINK_RESOURCES).is_file() == signed
                and (target / install.RESOURCES).is_file() == signed,
                "Upgrade changed the macOS signature layout")
        require(run("status") == "Verified installation.", "Bad receiver upgrade receipt")
        # Exercise the older receipt from before the guide, icon and login helper.
        data = without_receiver(target, signed)
        del data["files"][install.LOGIN_HELPER]
        (target / install.LOGIN_HELPER).unlink()
        del data["files"][install.APP_ICON]
        old_icon = target / install.APP_ICON
        old_icon.unlink()
        old_icon.parent.rmdir()
    del data["files"]["INSTALL.md"]
    (target / "INSTALL.md").unlink()
    receipt.write_bytes((json.dumps(data, sort_keys=True) + "\n").encode("ascii"))
    (source / binary).write_bytes(b"latest")
    run("upgrade")
    require((target / binary).read_bytes() == b"latest", "Upgrade did not replace payload")
    require(run("status") == "Verified installation.", "Bad upgrade receipt")
    require((target / "INSTALL.md").is_file(), "Upgrade omitted the new guide")
    if system == "Darwin":
        require(os.access(target / install.LINK_HELPER, os.X_OK), "Missing URL receiver")
        helper = target / install.LOGIN_HELPER
        require(helper.read_bytes() == b"sample" and os.access(helper, os.X_OK),
                "Upgrade lost executable login helper")
        require((target / install.APP_ICON).read_bytes() == b"sample", "Upgrade omitted icon")
    require(run("recover") == "No pending upgrade.", "Unexpected recovery work")
    run("uninstall")
    require(not target.exists(), "Managed directory left behind")
    run("install")
    run("uninstall")
    require(sentinel.read_bytes() == b"preserve", "Profile changed across reinstall")
    require(all(path.read_bytes() == data for path, data in shell_files.items()),
            "Archive lifecycle changed an unrelated Linux shell entry")


def main():
    for system in install.LAYOUT:
        with tempfile.TemporaryDirectory(prefix="silex installer ") as tmp:
            check(system, Path(tmp))
    with tempfile.TemporaryDirectory(prefix="silex signed layout ") as tmp:
        check("Darwin", Path(tmp), signed=True)
    print("Passed per-user install, upgrade, recovery and removal checks for three layouts")


if __name__ == "__main__":
    main()
