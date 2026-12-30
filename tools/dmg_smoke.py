"""Inspect the local macOS preview disk image and run its relocated app in isolation."""

import argparse
from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import platform
import plistlib
import shutil
import stat
import subprocess
import tempfile
from time import sleep
import tomllib

if __package__:
    from .footprint import QUERY, environment, validate
    from .native_archive import EXECUTABLES, ROOT, require, unpack, verify_dist
else:
    from footprint import QUERY, environment, validate
    from native_archive import EXECUTABLES, ROOT, require, unpack, verify_dist

HDIUTIL = "/usr/bin/hdiutil"
EXECUTABLE = EXECUTABLES["Darwin"]
# macOS may add these volume records outside the packaged payload.
VOLUME_DIRS = {".fseventsd", ".Spotlight-V100", ".Trashes", ".TemporaryItems"}


def hdi(*args):
    try:
        return subprocess.check_output(
            [HDIUTIL, *args], stdin=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=90,
        )
    except (subprocess.SubprocessError, OSError):
        raise SystemExit(f"Disk image {args[0]} failed") from None


@contextmanager
def attached(image, mount):
    """Never detach by label or a device number from a different attachment."""
    mount.mkdir()
    try:
        raw = hdi("attach", "-readonly", "-nobrowse", "-noautoopen", "-plist",
                  "-mountpoint", mount, image)
        try:
            entities = plistlib.loads(raw)["system-entities"]
            points = [Path(d["mount-point"]).resolve() for d in entities if "mount-point" in d]
        except (ValueError, KeyError, TypeError, plistlib.InvalidFileException):
            raise SystemExit("Unexpected attachment metadata") from None
        require(points == [mount] and mount.is_mount(), "Unexpected disk image mount")
        require(os.statvfs(mount).f_flag & os.ST_RDONLY, "Disk image is writable")
        yield mount
    finally:
        # An interrupted attach can leave a mount even if there was no plist.
        for attempt in range(3):
            if not mount.is_mount():
                break
            try:
                hdi("detach", mount)
            except SystemExit:
                if attempt == 2 and mount.is_mount():
                    raise
            if mount.is_mount():
                sleep(1)
        require(not mount.is_mount(), "Disk image remained mounted")


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").digest()


def check_tree(root, expected, *, volume=False):
    """Compare entries without following links or accepting extra directories."""
    def compare(current, reference):
        actual = {p.name: p for p in current.iterdir()}
        if volume and current == root:
            for name in VOLUME_DIRS & actual.keys():
                require(stat.S_ISDIR(actual.pop(name).lstat().st_mode),
                        "Unexpected volume metadata type")
        require(actual.keys() == {p.name for p in reference.iterdir()},
                "Incomplete or extra disk image entries")
        for name, item in actual.items():
            mode = item.lstat().st_mode
            original = reference / name
            if original.is_dir():
                require(stat.S_ISDIR(mode), "Expected a directory in the bundle")
                compare(item, original)
            else:
                require(stat.S_ISREG(mode), "Expected a regular disk image file")
                require(digest(item) == digest(original), "Payload differs from preview ZIP")
                if item.relative_to(root).as_posix() == EXECUTABLE:
                    require(mode & stat.S_IXUSR, "Application executable bit is missing")
    compare(root, expected)


def smoke(binary, home, version):
    home.mkdir()
    env = environment(home)

    def run(*args):
        try:
            return subprocess.check_output(
                [binary, *args], env=env, cwd=home, stdin=subprocess.DEVNULL,
                stderr=subprocess.PIPE, timeout=30,
            )
        except (OSError, subprocess.SubprocessError):
            raise SystemExit("Relocated disk image application failed") from None

    require(run("--version").strip() == f"silex {version}".encode(), "Wrong disk image version")
    validate(run("--demo", "ctl", "search", QUERY))


def inspect_image():
    require(platform.system() == "Darwin", "Disk image attachment requires macOS")
    with (ROOT / "Cargo.toml").open("rb") as source:
        version = tomllib.load(source)["package"]["version"]
    stem = f"silex-{version}-darwin-{platform.machine().lower()}"
    dist = ROOT / "dist"
    archive = dist / f"{stem}.zip"
    image = dist / f"{stem}.dmg"
    require(verify_dist(dist) == {archive, image}, "Expected the host preview ZIP and DMG")
    hdi("verify", image)
    # Never recursively clean a directory containing a mount we could not detach.
    work = Path(tempfile.mkdtemp()).resolve()
    mount = work / "volume"
    try:
        expected = work / "expected"
        exe = unpack(archive, expected, "Darwin", version)
        require(digest(exe) == digest(ROOT / "target/release/silex"),
                "Preview binary differs from the local release build")
        relocated = work / "Relocation Test"
        with attached(image, mount):
            check_tree(mount, expected, volume=True)
            shutil.copytree(mount / "Silex.app", relocated / "Silex.app",
                            symlinks=True, copy_function=shutil.copy)
        check_tree(relocated / "Silex.app", expected / "Silex.app")
        smoke(relocated / EXECUTABLE, work / "home", version)
    finally:
        if not mount.is_mount():
            shutil.rmtree(work)
    print("Verified the read-only disk image, detached it and ran the relocated app")


def self_test():
    """Exercise payload and cleanup failures on any host without mounting anything."""
    from unittest.mock import patch
    from types import SimpleNamespace

    def rejects(call):
        try:
            call()
        except SystemExit:
            return
        raise AssertionError("Expected rejection")

    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp).resolve()
        expected = base / "expected"
        source = expected / EXECUTABLE
        source.parent.mkdir(parents=True)
        source.write_bytes(b"fixture")
        source.chmod(0o755)
        root = base / "fixture"
        shutil.copytree(expected, root)
        check_tree(root, expected)
        extra = root / ".fseventsd"
        extra.mkdir()
        check_tree(root, expected, volume=True)
        rejects(lambda: check_tree(root, expected))
        extra.rmdir()
        actual = root / EXECUTABLE
        actual.write_bytes(b"changed")
        rejects(lambda: check_tree(root, expected))
        actual.unlink()
        rejects(lambda: check_tree(root, expected))
        if os.name == "posix":
            actual.symlink_to(source)
            rejects(lambda: check_tree(root, expected))
            actual.unlink()
            shutil.copyfile(source, actual)
            actual.chmod(0o644)
            rejects(lambda: check_tree(root, expected))

        for scenario in ("normal", "writable", "malformed", "interrupted", "payload"):
            mount = base / scenario
            active = False
            calls = []

            def fake(action, *args):
                nonlocal active
                calls.append(action)
                if action == "attach":
                    assert "-readonly" in args and "-nobrowse" in args and mount in args
                    active = True
                    if scenario == "interrupted":
                        raise SystemExit("Simulated interruption")
                    if scenario == "malformed":
                        return b"bad"
                    return plistlib.dumps({"system-entities": [{"mount-point": str(mount)}]})
                assert action == "detach" and args == (mount,)
                active = False

            def probe():
                with attached(base / "test.dmg", mount):
                    if scenario == "payload":
                        raise SystemExit("Simulated bad payload")

            flags = SimpleNamespace(f_flag=0 if scenario == "writable" else 1)
            with patch.dict(globals(), hdi=fake), patch.object(Path, "is_mount", lambda _: active), \
                    patch.object(os, "statvfs", return_value=flags, create=True), \
                    patch.object(os, "ST_RDONLY", 1, create=True):
                if scenario == "normal":
                    probe()
                else:
                    rejects(probe)
            assert not active and calls == ["attach", "detach"]
    print("Passed disk image payload and mocked attach/cleanup checks")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    try:
        if args.self_test:
            self_test()
        else:
            inspect_image()
    except OSError:
        raise SystemExit("Disk image filesystem operation failed") from None


if __name__ == "__main__":
    main()
