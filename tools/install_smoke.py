"""Rehearse owned installation layouts with tiny, inert payloads."""

from pathlib import Path
import tempfile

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


def check(system, root):
    home = root / "test account"
    source = root / "extracted archive"
    home.mkdir()
    profile = home / "profile"
    profile.mkdir()
    sentinel = profile / "settings"
    sentinel.write_bytes(b"preserve")
    local = home / "Local AppData" if system == "Windows" else None
    binary = install.LAYOUT[system][1]
    targets = [binary, "LICENSE", "README.md", "install.py"]
    if system == "Darwin":
        targets.extend([install.PLIST, install.RESOURCES])
    for name in targets:
        path = source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"sample")
    target = install.destination(home, system, local)

    def run(action, apply=True):
        return install.manage(action, source, home, system, local=local, apply=apply)

    run("install", False)
    require(list(home.iterdir()) == [profile], "Preview wrote files")
    require(run("status") == "No managed installation.", "Unexpected clean status")
    if system == "Windows":
        refuses(lambda: install.destination(home, system, root / "other account"))
        refuses(lambda: install.destination(home, system, home / ".." / "outside"))
    target.mkdir(parents=True)
    refuses(lambda: run("install"))
    refuses(lambda: run("uninstall"))
    require(target.is_dir(), "Unmanaged directory removed")
    target.rmdir()

    run("install")
    refuses(lambda: run("install"))
    refuses(lambda: run("remove-all"))
    require(run("status") == "Verified installation.", "Status check failed")
    run("uninstall", False)
    require((target / binary).is_file(), "Preview removed the executable")
    for name in [binary, "LICENSE", install.RECEIPT]:
        path = target / name
        original = path.read_bytes()
        path.write_bytes(b"changed")
        refuses(lambda: run("uninstall"))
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
    run("uninstall")
    require(not target.exists(), "Managed directory left behind")
    run("install")
    run("uninstall")
    require(sentinel.read_bytes() == b"preserve", "Profile changed across reinstall")


def main():
    for system in install.LAYOUT:
        with tempfile.TemporaryDirectory(prefix="silex installer ") as tmp:
            check(system, Path(tmp))
    print("Passed per-user install, conflict, validation and removal checks for three layouts")


if __name__ == "__main__":
    main()
