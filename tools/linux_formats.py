"""Build and verify local x86-64 RPM and Type 2 AppImage previews."""

import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import subprocess
import tempfile
import tomllib

if __package__:
    from .deb_smoke import DESKTOP_FILE, EXE, GUIDE, LICENSE, check_linux_icons, digest
    from .footprint import QUERY, environment, validate
    from .native_archive import ROOT, require
    from .package import DESKTOP, HICOLOR, Signing, linux_payload
else:
    from deb_smoke import DESKTOP_FILE, EXE, GUIDE, LICENSE, check_linux_icons, digest
    from footprint import QUERY, environment, validate
    from native_archive import ROOT, require
    from package import DESKTOP, HICOLOR, Signing, linux_payload

# AppImage/type2-runtime, release 20251108, runtime-x86_64.
RUNTIME = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
ASSETS = ROOT / "packaging/linux"
FILES = {EXE, GUIDE, LICENSE, DESKTOP_FILE, *HICOLOR}


def run(*args, cwd, env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE):
    try:
        return subprocess.run(args, check=True, timeout=360, cwd=cwd, env=env,
                              stdin=stdin, stdout=stdout, stderr=subprocess.PIPE).stdout
    except (OSError, subprocess.SubprocessError):
        raise SystemExit(f"{Path(args[0]).name} failed during package verification") from None


def smoke(binary, home, version, *prefix):
    home.mkdir()
    opts = {"cwd": home, "env": environment(home)}
    require(run(binary, *prefix, "--version", **opts).strip() == f"silex {version}".encode(),
            "Wrong packaged executable version")
    validate(run(binary, *prefix, "--demo", "ctl", "search", QUERY, **opts))
    require(not (home / "profile").exists(), "Demo wrote user settings")


def verify_tree(root, source, files, links):
    expected = set(files) | set(links)
    expected.update(str(parent) for name in files for parent in Path(name).parents
                    if parent != Path("."))
    require({str(p.relative_to(root)) for p in root.rglob("*")} == expected,
            "Unexpected package contents")
    for name in expected:
        item = root / name
        mode = item.lstat().st_mode
        if name in links:
            require(stat.S_ISLNK(mode) and os.readlink(item) == links[name], "Wrong AppDir link")
        elif name in files:
            require(stat.S_ISREG(mode) and item.stat().st_nlink == 1 and
                    stat.S_IMODE(mode) == (0o755 if name == EXE else 0o644)
                    and digest(item) == digest(source / name), "Changed package file")
        else:
            require(stat.S_ISDIR(mode), "Unexpected package directory type")


def build_rpm(work, dest, binary, version):
    top = work / "rpmbuild"
    require(re.fullmatch(r"[a-zA-Z0-9_./-]+", str(top)), "Use a simple temporary path for RPM")
    source = top / "SOURCES"
    linux_payload(source, binary)
    # Keep the local RPM database, logs and build files in the disposable tree.
    env = dict(os.environ, HOME=str(work), TMPDIR=str(work), LC_ALL="C")
    opts = {"cwd": work, "env": env}
    pkg_version = version.replace("-", "~", 1).replace("-", ".")
    run("rpmbuild", "-bb", "--define", f"_topdir {top}", "--define", "_buildhost localhost",
        "--define", f"silex_version {pkg_version}", ASSETS / "silex.spec", **opts)
    packages = list((top / "RPMS").rglob("*.rpm"))
    require(len(packages) == 1, "Expected one binary RPM")
    shutil.copyfile(packages[0], dest)
    query = ("rpm", "-qp")
    fmt = "%{NAME} %{VERSION} %{RELEASE} %{ARCH} %{LICENSE} %{BUILDHOST}"
    require(run(*query, "--queryformat", fmt, dest, **opts).decode() ==
            f"silex {pkg_version} 1 x86_64 MIT localhost", "Wrong RPM metadata")
    require(not run(*query, "--scripts", dest, **opts).strip(), "Unexpected RPM scriptlet")
    requires = run(*query, "--requires", dest, **opts)
    require(b"libc.so.6(GLIBC_" in requires, "Missing versioned glibc requirements")
    rows = run(*query, "--queryformat", "[%{FILENAMES} %{FILEUSERNAME} %{FILEGROUPNAME}\\n]",
               dest, **opts).decode().splitlines()
    require(sorted(rows) == sorted(f"/{name} root root" for name in FILES), "Wrong RPM file list")
    out = work / "rpm-content"
    out.mkdir()
    with tempfile.TemporaryFile() as stream:
        run("rpm2cpio", dest, stdout=stream, **opts)
        stream.seek(0)
        run("cpio", "-id", "--no-absolute-filenames", "--no-preserve-owner",
            cwd=out, env=env, stdin=stream)
    verify_tree(out, source, FILES, {})
    check_linux_icons(out)
    smoke(out / EXE, work / "rpm-home", version)


def build_appimage(work, dest, binary, version, runtime):
    require(runtime.is_file() and not runtime.is_symlink() and runtime.stat().st_size <= 8 << 20,
            "Expected a local AppImage x86_64 runtime")
    header = runtime.read_bytes()
    require(hashlib.sha256(header).hexdigest() == RUNTIME, "AppImage runtime checksum mismatch")
    source = work / "AppDir"
    linux_payload(source, binary)
    desktop = DESKTOP.replace("TryExec=/usr/bin/silex\n", "").replace(
        "Exec=/usr/bin/silex", "Exec=silex")
    (source / DESKTOP_FILE).write_text(desktop, encoding="utf-8")
    shutil.copyfile(ASSETS / "silex.svg", source / "silex.svg")
    (source / "silex.svg").chmod(0o644)
    icon = "usr/share/icons/hicolor/1024x1024/apps/silex.png"
    links = {"AppRun": EXE, "silex.desktop": DESKTOP_FILE, ".DirIcon": icon, "silex.png": icon}
    for name, target in links.items():
        (source / name).symlink_to(target)
    if shutil.which("desktop-file-validate"):
        run("desktop-file-validate", source / DESKTOP_FILE, cwd=work, env=os.environ)
    fs = work / "payload.squashfs"
    run("mksquashfs", source, fs, "-all-root", "-noappend", "-comp", "gzip", "-no-progress",
        "-processors", "2", cwd=work, env=os.environ)
    with dest.open("xb") as output, fs.open("rb") as payload:
        output.write(header)
        shutil.copyfileobj(payload, output)
    dest.chmod(0o755)
    run(dest, "--appimage-extract", cwd=work, env=environment(work))
    verify_tree(work / "squashfs-root", source, FILES | {"silex.svg"}, links)
    check_linux_icons(work / "squashfs-root")
    smoke(dest, work / "image-home", version, "--appimage-extract-and-run")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", type=Path, help="Also build AppImage with a pinned local runtime")
    parser.add_argument("--appimage-only", action="store_true", help="Skip RPM creation")
    parser.add_argument("--sign", action="store_true", help="Add and verify detached GPG signatures")
    args = parser.parse_args()
    require(platform.system() == "Linux" and platform.machine() == "x86_64", "Linux x86-64 required")
    require(args.runtime or not args.appimage_only, "Supply --runtime for AppImage")
    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    require(re.fullmatch(r"[0-9]+(?:\.[0-9]+){2}(?:-[0-9a-zA-Z.-]+)?", version),
            "Unsupported package version")
    binary = Path("target/release/silex").resolve(strict=True)
    with binary.open("rb") as source:
        elf = source.read(20)
    require(elf[:6] == b"\x7fELF\x02\x01" and elf[18:] == b"\x3e\x00", "Expected x86-64 ELF")
    signer = Signing("Linux", signing=True) if args.sign else None
    output = Path("target/linux-formats")
    require(not os.path.lexists(output), "Move prior target/linux-formats before packaging")
    with tempfile.TemporaryDirectory() as scratch, tempfile.TemporaryDirectory(dir="target") as temp:
        work = Path(scratch).resolve()
        staging = Path(temp).resolve() / "artifacts"
        staging.mkdir()
        stem = f"silex-{version}-linux-x86_64"
        if not args.appimage_only:
            build_rpm(work, staging / f"{stem}.rpm", binary, version)
        if args.runtime:
            build_appimage(work, staging / f"{stem}.AppImage", binary, version, args.runtime)
        for path in list(staging.iterdir()):
            if signer:
                signer.sign(path)
            Path(f"{path}.sha256").write_text(f"{digest(path).hex()}  {path.name}\n", encoding="ascii")
        staging.rename(output)
    print("Verified Linux package payloads, metadata and isolated demo launches")


if __name__ == "__main__":
    try:
        main()
    except (OSError, UnicodeError):
        raise SystemExit("Linux packaging failed. Check inputs and installed tools.") from None
