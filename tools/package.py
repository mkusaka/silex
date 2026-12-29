"""Create unsigned preview archives without publishing releases."""

import argparse
import gzip
import hashlib
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile


def stage_files(root, binary, version, system):
    """Copy only the release payload, excluding filesystem extended attributes."""
    executable = root / binary.name
    if system == "Darwin":
        contents = root / "Silex.app/Contents"
        executable = contents / "MacOS/silex"
        executable.parent.mkdir(parents=True)
        info = dict(
            CFBundleName="Silex",
            CFBundleIdentifier="io.github.mkusaka.silex",
            CFBundleExecutable="silex",
            CFBundlePackageType="APPL",
            CFBundleShortVersionString=version,
            CFBundleVersion=version,
            NSHighResolutionCapable=True,
            LSMinimumSystemVersion="15.0",
        )
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    shutil.copyfile(binary, executable)
    executable.chmod(0o755)
    for name in ("README.md", "LICENSE"):
        shutil.copyfile(name, root / name)
    return executable


def write_archive(base, root, executable, system):
    # Build headers from relative names. Do not carry over uid, user name,
    # host timestamps or the staging path from the build machine.
    files = sorted(p for p in root.rglob("*") if p.is_file())
    if system == "Linux":
        archive = Path(f"{base}.tar.gz")
        with (
            archive.open("wb") as out,
            gzip.GzipFile(filename="", fileobj=out, mode="wb", mtime=0, compresslevel=3) as gz,
            tarfile.open(fileobj=gz, mode="w|") as tar,
        ):
            for path in files:
                member = tarfile.TarInfo(path.relative_to(root).as_posix())
                member.mode = 0o755 if path == executable else 0o644
                member.size = path.stat().st_size
                with path.open("rb") as source:
                    tar.addfile(member, source)
    else:
        archive = Path(f"{base}.zip")
        with zipfile.ZipFile(archive, "w") as bundle:
            for path in files:
                member = zipfile.ZipInfo(path.relative_to(root).as_posix())
                member.create_system = 3  # Unix permissions, including the macOS executable bit.
                member.external_attr = (0o100755 if path == executable else 0o100644) << 16
                member.compress_type = zipfile.ZIP_DEFLATED
                with path.open("rb") as source, bundle.open(member, "w") as out:
                    shutil.copyfileobj(source, out)
        with zipfile.ZipFile(archive) as bundle:
            if bundle.testzip() is not None:
                raise SystemExit("Archive verification failed")
    return archive


def build_deb(base, pkg, executable, version):
    for folder in ("DEBIAN", "usr/bin", "usr/share/doc/silex"):
        (pkg / folder).mkdir(parents=True)
    shutil.copy(executable, pkg / "usr/bin/silex")
    shutil.copyfile("LICENSE", pkg / "usr/share/doc/silex/copyright")
    arch = subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip()
    (pkg / "DEBIAN/control").write_text(
        f"Package: silex\nVersion: {version}\nArchitecture: {arch}\n"
        "Maintainer: Silex contributors\nDescription: Native launcher preview\n",
        encoding="utf-8",
    )
    artifact = Path(f"{base}.deb")
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", pkg, artifact], check=True)
    return artifact


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive-only", action="store_true",
                        help="Skip the Linux deb or macOS disk image")
    args = parser.parse_args()
    system = platform.system()
    if system not in ("Linux", "Darwin", "Windows"):
        parser.error("Expected Linux, macOS or Windows")
    if system == "Linux" and not args.archive_only:
        if not all(shutil.which(cmd) for cmd in ("dpkg", "dpkg-deb")):
            parser.error("Install dpkg or use --archive-only")
    with Path("Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    suffix = ".exe" if system == "Windows" else ""
    binary = Path(f"target/release/silex{suffix}")
    if not binary.is_file():
        parser.error(f"Build {binary} before packaging")
    dest = Path("dist")
    dest.mkdir(exist_ok=True)
    base = dest / f"silex-{version}-{system.lower()}-{platform.machine().lower()}"
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "payload"
        root.mkdir()
        executable = stage_files(root, binary, version, system)
        artifacts = [write_archive(base, root, executable, system)]
        if system == "Darwin" and not args.archive_only:
            dmg = Path(f"{base}.dmg")
            subprocess.run(["hdiutil", "create", "-ov", "-volname", "Silex",
                            "-srcfolder", root, "-format", "UDZO", dmg], check=True)
            artifacts.append(dmg)
        if system == "Linux" and not args.archive_only:
            artifacts.append(build_deb(base, Path(tmp) / "pkg", executable, version))

    for artifact in artifacts:
        with artifact.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        Path(f"{artifact}.sha256").write_text(
            f"{digest}  {artifact.name}\n", encoding="ascii", newline="\n"
        )


if __name__ == "__main__":
    main()
