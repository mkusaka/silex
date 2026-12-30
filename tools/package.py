"""Build native packages locally. Signing requires explicit opt-in."""

import argparse
from functools import lru_cache
import gzip
import hashlib
import math
import os
import re
from urllib.parse import urlsplit
from pathlib import Path
import platform
import plistlib
import shutil
import struct
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
import zlib


# Only the named account's pre-existing signing material is eligible. No
# certificate imports, ad-hoc signing, private key paths, or password flags.
PRIVACY = {
    "NSAppleEventsUsageDescription": (
        "Silex reads Calendar or Contacts when you ask and controls apps for browser, media and window commands."
    ),
    "NSCameraUsageDescription": (
        "Start preview to see the camera, scan codes locally or take a photo."
    ),
    "NSBluetoothAlwaysUsageDescription": (
        "Silex shows paired accessories and changes a connection when you ask."
    ),
    "NSAppBundlesUsageDescription": (
        "Silex moves the selected application to Trash after you confirm removal."
    ),
    "NSDownloadsFolderUsageDescription": (
        "Silex finds the most recent download when you request it."
    ),
    "NSDesktopFolderUsageDescription": (
        "Silex searches for screenshots and files on your desktop."
    ),
    "NSDocumentsFolderUsageDescription": (
        "Silex searches files in the folders you select."
    ),
}
ENTITLEMENTS = {
    "com.apple.security.automation.apple-events": True,
    "com.apple.security.device.camera": True,
}
CODE_RESOURCES = "Silex.app/Contents/_CodeSignature/CodeResources"


def run_private(command, *, timeout=180, env=None):
    """Keep tool diagnostics, signing identities and scratch paths out of CI logs."""
    try:
        return subprocess.run(
            command, check=True, timeout=timeout, env=env, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        ).stdout
    except (subprocess.SubprocessError, OSError):
        raise SystemExit(f"{Path(command[0]).name} failed. Check the local tool and identity.") from None


class Signing:
    def __init__(self, system, *, signing=False):
        self.system = system
        identity = os.environ.get("SILEX_SIGN_IDENTITY", "").strip()
        lengths = (40, 64) if system == "Linux" else (40,)
        if len(identity) not in lengths or not re.fullmatch("[a-fA-F0-9]+", identity):
            raise SystemExit("Set SILEX_SIGN_IDENTITY to the exact signing fingerprint")
        self.identity = identity.upper()
        if system == "Windows" and signing:
            self.timestamp = os.environ.get("SILEX_TIMESTAMP_URL", "")
            try:
                server = urlsplit(self.timestamp)
                valid = (server.scheme == "https" and server.hostname and server.username is None
                         and server.password is None and server.port != 0
                         and not any(c in "?#" or ord(c) < 33 or ord(c) > 126 for c in self.timestamp))
            except ValueError:
                valid = False
            if not valid:
                raise SystemExit("Set SILEX_TIMESTAMP_URL to a trusted HTTPS timestamp endpoint")

    def sign(self, path):
        if self.system == "Darwin":
            command = ["/usr/bin/codesign", "--force", "--timestamp", "--sign", self.identity]
            if path.suffix == ".app":
                # Sign the nested Mach-O first so the outer seal records it.
                run_private([*command, "--options", "runtime", path.parent / LOGIN_HELPER])
                run_private([*command, "--options", "runtime", path.parent / LINK_BUNDLE])
                entitlements = path.parent.parent / "entitlements.plist"
                entitlements.write_bytes(plistlib.dumps(ENTITLEMENTS))
                command.extend(["--options", "runtime", "--entitlements", entitlements])
            run_private([*command, path])
        elif self.system == "Windows":
            run_private(["signtool.exe", "sign", "/sha1", self.identity, "/fd", "SHA256",
                         "/tr", self.timestamp, "/td", "SHA256", path])
        else:
            run_private(["gpg", "--batch", "--no-tty", "--pinentry-mode", "error",
                         "--local-user", self.identity + "!", "--armor", "--output",
                         f"{path}.asc", "--detach-sign", path])
        self.verify(path)

    def verify(self, path):
        if self.system == "Darwin":
            # Require a Developer ID Application certificate and pin the
            # same leaf fingerprint that selected the keychain identity.
            requirement = ('=anchor apple generic and '
                           'certificate leaf[field.1.2.840.113635.100.6.1.13] exists and '
                           f'certificate leaf = H"{self.identity}"')
            verify = ["/usr/bin/codesign", "--verify", "--strict", "-R", requirement]
            if path.suffix == ".app":
                run_private([*verify, path.parent / LOGIN_HELPER])
                run_private([*verify, path.parent / LINK_BUNDLE])
            run_private([*verify, path])
        elif self.system == "Windows":
            run_private(["signtool.exe", "verify", "/pa", "/all", "/tw", path])
            # The store selector is a public certificate thumbprint. Only a
            # matching Authenticode signature is accepted for this payload.
            script = (
                "$ErrorActionPreference='Stop'; "
                "$s=Get-AuthenticodeSignature -LiteralPath $env:SILEX_VERIFY_FILE; "
                "if ($s.Status -ne 'Valid' -or "
                "$s.SignerCertificate.Thumbprint -ne $env:SILEX_SIGN_IDENTITY.Trim() "
                "-or !$s.TimeStamperCertificate) { exit 1 }"
            )
            powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
            run_private([powershell, "-NonInteractive", "-NoProfile", "-Command", script],
                        env={**os.environ, "SILEX_VERIFY_FILE": str(path.resolve())})
        else:
            result = run_private(["gpg", "--batch", "--no-tty", "--no-auto-key-retrieve",
                                  "--status-fd", "1", "--verify", f"{path}.asc", path])
            signatures = []
            for line in result.splitlines():
                fields = line.split()
                if not fields or fields[0] != b"[GNUPG:]":
                    continue
                if len(fields) > 1 and fields[1] in {
                    b"BADSIG", b"ERRSIG", b"EXPSIG", b"EXPKEYSIG", b"REVKEYSIG",
                    b"NO_PUBKEY", b"KEYEXPIRED", b"SIGEXPIRED",
                }:
                    raise SystemExit("OpenPGP verification refused the signing key or signature")
                if len(fields) > 2 and fields[1] == b"VALIDSIG":
                    signatures.append(fields[2])
            if signatures != [self.identity.encode("ascii")]:
                raise SystemExit("Expected one valid signature from the pinned signing key")


APP_ICON = "Silex.app/Contents/Resources/Silex.icns"
LOGIN_HELPER = "Silex.app/Contents/MacOS/silex-login"
LINK_BUNDLE = "Silex.app/Contents/Helpers/Silex Links.app"
LINK_HELPER = LINK_BUNDLE + "/Contents/MacOS/silex-links"
LINK_PLIST = LINK_BUNDLE + "/Contents/Info.plist"
LINK_RESOURCES = LINK_BUNDLE + "/Contents/_CodeSignature/CodeResources"


@lru_cache(maxsize=7)
def icon_png(edge):
    """Render the default Vamp tile from src/shell_prefs.rs at native resolution."""
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    pixels = bytearray()
    axis = [(i + 0.5) / edge for i in range(edge)]
    corners = [max(abs(t - 0.5) - 0.275, 0) for t in axis]
    for v, dy in zip(axis, corners):
        pixels.append(0)  # PNG scanline filter
        left = 0.22 + abs(v - 0.56) * 0.89
        right = 0.78 - abs(v - 0.44) * 0.70
        for u, dx in zip(axis, corners):
            if not left <= u <= right:
                shade = 1.42 - 0.48 * v - 0.34 * u
                rgb = (int(104 * shade), int(9 * shade), int(49 * shade))
            elif u < 0.6 - 0.23 * v:
                rgb = (255, 229, 215)
            elif v < 0.66 - 0.29 * u:
                rgb = (255, 123, 105)
            else:
                rgb = (214, 45, 81)
            pixels.extend(rgb)
            coverage = (0.21 - math.hypot(dx, dy)) * edge + 0.5
            pixels.append(int(255 * min(1, max(0, coverage))))
    header = struct.pack(">IIBBBBB", edge, edge, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def app_icon():
    """ICNS blocks count their own headers. Retina variants share the same pixels."""
    def block(tag, data):
        return tag + struct.pack(">I", len(data) + 8) + data

    images = {size: icon_png(size) for size in (16, 32, 64, 128, 256, 512, 1024)}
    entries = [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128),
               (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024), (b"ic11", 32),
               (b"ic12", 64), (b"ic13", 256), (b"ic14", 512)]
    return block(b"icns", b"".join(block(tag, images[size]) for tag, size in entries))


def build_mac_helper(output, name):
    machine = platform.machine()
    if machine not in ("arm64", "x86_64"):
        raise SystemExit("Expected a native macOS release host")
    project = Path(__file__).resolve().parents[1]
    source = project / "packaging/macos" / f"{name}.swift"
    run_private(["/usr/bin/xcrun", "--sdk", "macosx", "swiftc", "-parse-as-library",
                 "-module-name", f"Silex{name.title()}", "-target", f"{machine}-apple-macosx15.0",
                 "-O", "-file-prefix-map", f"{project}=.", source, "-o", output])
    output.chmod(0o755)


def stage_files(root, binary, version, system):
    """Copy only the release payload, excluding filesystem extended attributes."""
    executable = root / binary.name
    if system == "Darwin":
        contents = root / "Silex.app/Contents"
        executable = contents / "MacOS/silex"
        executable.parent.mkdir(parents=True)
        info = dict(
            CFBundleName="Silex",
            CFBundleIconFile="Silex.icns",
            CFBundleDisplayName="Silex",
            CFBundleInfoDictionaryVersion="6.0",
            CFBundleDevelopmentRegion="en",
            CFBundleIdentifier="io.github.mkusaka.silex",
            CFBundleExecutable="silex",
            CFBundlePackageType="APPL",
            CFBundleShortVersionString=version,
            CFBundleVersion=version,
            NSHighResolutionCapable=True,
            LSMinimumSystemVersion="15.0",
            **PRIVACY,
        )
        (root / APP_ICON).parent.mkdir()
        (root / APP_ICON).write_bytes(app_icon())
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        build_mac_helper(root / LOGIN_HELPER, "login")
        # Only the separate receiver handles Apple Events. Keep the primary
        # executable and SMAppService identity unchanged.
        (root / LINK_HELPER).parent.mkdir(parents=True)
        receiver = dict(
            CFBundleName="Silex Links",
            CFBundleIdentifier="io.github.mkusaka.silex.links",
            CFBundleExecutable="silex-links",
            CFBundlePackageType="APPL",
            CFBundleInfoDictionaryVersion="6.0",
            CFBundleShortVersionString=version,
            CFBundleVersion=version,
            LSMinimumSystemVersion="15.0",
            LSUIElement=True,
            CFBundleURLTypes=[dict(
                CFBundleURLName="io.github.mkusaka.silex.navigation",
                CFBundleTypeRole="Viewer",
                CFBundleURLSchemes=["silex"],
            )],
        )
        (root / LINK_PLIST).write_bytes(plistlib.dumps(receiver))
        build_mac_helper(root / LINK_HELPER, "links")
    shutil.copyfile(binary, executable)
    executable.chmod(0o755)
    for name in ("README.md", "LICENSE"):
        shutil.copyfile(name, root / name)
    shutil.copyfile(Path(__file__).with_name("install.py"), root / "install.py")
    shutil.copyfile(Path(__file__).resolve().parents[1] / "docs/INSTALL.md", root / "INSTALL.md")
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
                runnable = path == executable or path in (root / LOGIN_HELPER, root / LINK_HELPER)
                member.external_attr = (0o100755 if runnable else 0o100644) << 16
                member.compress_type = zipfile.ZIP_DEFLATED
                with path.open("rb") as source, bundle.open(member, "w") as out:
                    shutil.copyfileobj(source, out)
        with zipfile.ZipFile(archive) as bundle:
            if bundle.testzip() is not None:
                raise SystemExit("Archive verification failed")
    return archive


HICOLOR = {
    f"usr/share/icons/hicolor/{name}/apps/silex.png": edge
    for name, edge in (("512x512", 512), ("512x512@2", 1024), ("1024x1024", 1024))
}
DESKTOP = """[Desktop Entry]
Type=Application
Name=Silex
Comment=Search applications, files and commands
TryExec=/usr/bin/silex
Exec=/usr/bin/silex %u
MimeType=x-scheme-handler/silex;
Icon=silex
StartupNotify=false
StartupWMClass=io.github.mkusaka.silex
Terminal=false
Categories=Utility;
"""


def deb_dependencies(executable, work):
    """Resolve ELF link requirements without executing the package."""
    if Path("/var/lib/dpkg/status").is_file():
        # Supply source metadata in a disposable tree for dpkg-shlibdeps.
        with tempfile.TemporaryDirectory(dir=work) as tmp:
            debian = Path(tmp) / "debian"
            debian.mkdir()
            (debian / "control").write_text(
                "Source: silex\nSection: utils\nPriority: optional\n"
                "Maintainer: Silex contributors\n\nPackage: silex\n"
                "Architecture: any\nDescription: Native launcher preview\n",
                encoding="ascii",
            )
            try:
                info = subprocess.check_output(
                    ["dpkg-shlibdeps", "-O", "-e" + str(executable.resolve())],
                    cwd=tmp, text=True, stdin=subprocess.DEVNULL,
                    stderr=subprocess.PIPE, timeout=90,
                )
            except (OSError, subprocess.SubprocessError):
                raise SystemExit("Cannot resolve Debian dependencies with dpkg-shlibdeps") from None
        for line in info.splitlines():
            if line.startswith("shlibs:Depends=") and line != "shlibs:Depends=":
                return line.split("=", 1)[1]
        raise SystemExit("No runtime dependencies found for the Debian binary")

    # A stripped development environment may lack a dpkg database. Accept
    # only standard glibc and libgcc ELF dependencies there and use the
    # symbol versions as conservative minimums. Unknown libraries fail.
    elf = run_private(["readelf", "--wide", "-d", "-V", executable],
                      env=dict(os.environ, LC_ALL="C")).decode("utf-8")
    needed = set(re.findall(r"\(NEEDED\).*?\[([^\]]+)\]", elf))
    known = {"libc.so.6", "libm.so.6", "libpthread.so.0", "libdl.so.2",
             "librt.so.1", "libgcc_s.so.1", "ld-linux-x86-64.so.2", "ld-linux-aarch64.so.1"}
    if not needed <= known or "libc.so.6" not in needed:
        raise SystemExit("Use a Debian build host with package metadata for this executable")

    def minimum(tag):
        refs = re.findall(r"Name: " + tag + r"_([0-9]+(?:\.[0-9]+)+)\b", elf)
        if not refs:
            raise SystemExit("Cannot identify ELF symbol version requirements")
        return max(refs, key=lambda v: tuple(map(int, v.split("."))))

    deps = [f"libc6 (>= {minimum('GLIBC')})"]
    if "libgcc_s.so.1" in needed:
        deps.append(f"libgcc-s1 (>= {minimum('GCC')})")
    return ", ".join(deps)


def linux_payload(pkg, executable):
    for folder in ("usr/bin", "usr/share/doc/silex", "usr/share/applications"):
        (pkg / folder).mkdir(parents=True)
    binary = pkg / "usr/bin/silex"
    shutil.copyfile(executable, binary)
    binary.chmod(0o755)
    shutil.copyfile("LICENSE", pkg / "usr/share/doc/silex/copyright")
    shutil.copyfile(Path(__file__).resolve().parents[1] / "docs/INSTALL.md",
                    pkg / "usr/share/doc/silex/INSTALL.md")
    (pkg / "usr/share/applications/io.github.mkusaka.silex.desktop").write_text(
        DESKTOP, encoding="utf-8")
    for name, edge in HICOLOR.items():
        icon = pkg / name
        icon.parent.mkdir(parents=True, exist_ok=True)
        icon.write_bytes(icon_png(edge))
    pkg.chmod(0o755)
    for item in pkg.rglob("*"):
        item.chmod(0o755 if item.is_dir() or item == binary else 0o644)
    return binary


def deb_epoch():
    value = os.environ.get("SOURCE_DATE_EPOCH", "0")
    if not re.fullmatch("[0-9]{1,10}", value) or int(value) > 0xffffffff:
        raise SystemExit("SOURCE_DATE_EPOCH must be an unsigned 32-bit Unix timestamp")
    return int(value)


def build_deb(base, pkg, executable, version):
    epoch = deb_epoch()
    binary = linux_payload(pkg, executable)
    control = pkg / "DEBIAN"
    control.mkdir()
    control.chmod(0o755)
    deps = deb_dependencies(binary, pkg.parent)
    arch = run_private(["dpkg", "--print-architecture"]).decode("ascii").strip()
    (pkg / "DEBIAN/control").write_text(
        f"Package: silex\nVersion: {version}\nArchitecture: {arch}\n"
        "Section: utils\nPriority: optional\n"
        "Homepage: https://github.com/mkusaka/silex\n"
        f"Depends: {deps}\n"
        "Recommends: libvulkan1, libxkbcommon-x11-0, libx11-xcb1, libxcursor1, "
        "libxi6, libxrandr2, libxcb-xfixes0, libwayland-client0, fonts-noto-color-emoji\n"
        "Maintainer: Silex contributors\nDescription: Native launcher preview\n",
        encoding="utf-8",
    )
    (control / "control").chmod(0o644)
    artifact = Path(f"{base}.deb")
    # dpkg caps tar mtimes at the epoch. Set staged files and directories
    # explicitly as well so even an epoch newer than the inputs is stable.
    for item in (pkg, *pkg.rglob("*")):
        os.utime(item, (epoch, epoch))
    run_private(["dpkg-deb", "--root-owner-group", "--build", pkg, artifact], timeout=540,
                env=dict(os.environ, SOURCE_DATE_EPOCH=str(epoch)))
    return artifact


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive-only", action="store_true",
                        help="Skip the Linux deb or macOS disk image")
    parser.add_argument("--sign", action="store_true",
                        help="Sign and verify using SILEX_SIGN_IDENTITY in an existing local store")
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
    signer = Signing(system, signing=True) if args.sign else None
    dest = Path("target/signed") if signer else Path("dist")
    if signer and (dest.exists() or dest.is_symlink()):
        parser.error("Move the prior target/signed directory before creating signed output")
    name = f"silex-{version}-{system.lower()}-{platform.machine().lower()}"
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        root = Path(tmp) / "payload"
        root.mkdir()
        staging = Path(tmp) / "artifacts"
        staging.mkdir()
        base = staging / name
        executable = stage_files(root, binary, version, system)
        if signer and system != "Linux":
            signer.sign(root / "Silex.app" if system == "Darwin" else executable)
        artifacts = [write_archive(base, root, executable, system)]
        if system == "Darwin" and not args.archive_only:
            dmg = Path(f"{base}.dmg")
            run_private(["/usr/bin/hdiutil", "create", "-volname", "Silex",
                         "-srcfolder", root, "-format", "UDZO", dmg])
            if signer:
                signer.sign(dmg)
            artifacts.append(dmg)
        if system == "Linux" and not args.archive_only:
            artifacts.append(build_deb(base, Path(tmp) / "pkg", executable, version))
        for artifact in artifacts:
            if signer and system == "Linux":
                signer.sign(artifact)
            with artifact.open("rb") as source:
                digest = hashlib.file_digest(source, "sha256").hexdigest()
            Path(f"{artifact}.sha256").write_text(
                f"{digest}  {artifact.name}\n", encoding="ascii", newline="\n"
            )
        if signer:
            staging.rename(dest)
        else:
            dest.mkdir(exist_ok=True)
            for artifact in staging.iterdir():
                artifact.replace(dest / artifact.name)


if __name__ == "__main__":
    main()
