"""Read and extract the local Debian preview without invoking package installation."""

import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

if __package__:
    from .footprint import QUERY, environment, validate
    from .native_archive import ROOT, check_tile_png, require, verify_dist
    from .package import DESKTOP, HICOLOR
else:
    from footprint import QUERY, environment, validate
    from native_archive import ROOT, check_tile_png, require, verify_dist
    from package import DESKTOP, HICOLOR

EXE = "usr/bin/silex"
DESKTOP_FILE = "usr/share/applications/io.github.mkusaka.silex.desktop"
GUIDE = "usr/share/doc/silex/INSTALL.md"
LICENSE = "usr/share/doc/silex/copyright"


def invoke(*argv, output=subprocess.PIPE, cwd=None, env=None):
    try:
        return subprocess.run(
            argv, check=True, stdin=subprocess.DEVNULL, stdout=output, stderr=subprocess.PIPE,
            timeout=90, cwd=cwd, env=env,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        raise SystemExit(f"{Path(argv[0]).name} failed during the Debian preview check") from None


def inspect_tar(deb, option, files):
    # Inspect the exact member list before asking dpkg-deb to extract it.
    directories = {str(p) for name in files for p in Path(name).parents}
    pending = set(files) | directories
    with tempfile.TemporaryFile() as stream:
        invoke("dpkg-deb", option, deb, output=stream)
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:") as archive:
            for item in archive:
                name = item.name.removeprefix("./")
                require(name in pending, "Unexpected or duplicate Debian archive entry")
                pending.remove(name)
                require((item.uid, item.gid) == (0, 0), "Non-root Debian archive ownership")
                directory = name in directories
                require(item.isdir() if directory else item.isreg(),
                        "Unexpected Debian archive entry type")
                expected = 0o755 if directory or name == EXE else 0o644
                require(item.mode == expected, "Incorrect Debian archive permissions")
    require(not pending, "Incomplete Debian archive")


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").digest()


def check_linux_icons(root):
    for name, edge in HICOLOR.items():
        check_tile_png((root / name).read_bytes(), edge)
    desktop = (root / DESKTOP_FILE).read_text(encoding="utf-8").splitlines()
    require("Icon=silex" in desktop and "StartupNotify=false" in desktop
            and f"StartupWMClass={Path(DESKTOP_FILE).stem}" in desktop, "Wrong shell identity")


def main():
    require(platform.system() == "Linux", "Linux required for Debian preview validation")
    version = tomllib.loads((Path.cwd() / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    dist = Path.cwd() / "dist"
    stem = f"silex-{version}-linux-{platform.machine().lower()}"
    deb = dist / f"{stem}.deb"
    require(verify_dist(dist) == {deb, dist / f"{stem}.tar.gz"},
            "Expected a Debian package and tar archive for this release")
    invoke("dpkg-deb", "--info", deb)
    expected = {
        "Package": "silex",
        "Version": version,
        "Architecture": invoke("dpkg", "--print-architecture").decode("ascii").strip(),
        "Section": "utils",
        "Priority": "optional",
        "Homepage": "https://github.com/mkusaka/silex",
        "Description": "Native launcher preview",
    }
    for key, value in expected.items():
        require(invoke("dpkg-deb", "--field", deb, key).decode().strip() == value,
                f"Incorrect Debian {key}")
    deps = invoke("dpkg-deb", "--field", deb, "Depends").decode()
    require(any(dep.strip().startswith("libc6 (>= ") for dep in deps.split(",")),
            "Expected a versioned libc dependency")
    inspect_tar(deb, "--ctrl-tarfile", {"control"})
    files = {EXE: Path.cwd() / "target/release/silex",
             GUIDE: ROOT / "docs/INSTALL.md", LICENSE: Path.cwd() / "LICENSE"}
    inspect_tar(deb, "--fsys-tarfile", {*files, DESKTOP_FILE, *HICOLOR})
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        prefix = work / "Debian Preview"
        invoke("dpkg-deb", "--extract", deb, prefix)
        for name, source in files.items():
            require(digest(prefix / name) == digest(source), "Debian payload differs from source")
        check_linux_icons(prefix)
        desktop = prefix / DESKTOP_FILE
        require(desktop.read_bytes() == DESKTOP.encode("utf-8"), "Unexpected desktop entry")
        if shutil.which("desktop-file-validate"):
            invoke("desktop-file-validate", desktop)
        home = work / "home"
        home.mkdir()
        env = environment(home)
        exe = prefix / EXE
        require(os.access(exe, os.X_OK), "Debian executable is not runnable")
        require(invoke(exe, "--version", cwd=home, env=env).strip() == f"silex {version}".encode(),
                "Wrong Debian executable version")
        validate(invoke(exe, "--demo", "ctl", "search", QUERY, cwd=home, env=env))
        require(not any(home.iterdir()), "Demo search changed the isolated profile")
    print("Verified Debian metadata, archive entries, desktop file and extracted demo")


if __name__ == "__main__":
    try:
        main()
    except (OSError, tarfile.TarError, UnicodeError):
        raise SystemExit("Debian preview inspection failed") from None
