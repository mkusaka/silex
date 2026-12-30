"""Verify a trusted local dist directory and smoke test the host archive."""

import argparse
import hashlib
import json
from pathlib import Path
import platform
import plistlib
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
import zlib

if __package__:
    from .install import destination
    from .footprint import environment, measure
    from .package import (APP_ICON, CODE_RESOURCES, LINK_HELPER, LINK_PLIST,
                          LINK_RESOURCES, LOGIN_HELPER, PRIVACY, Signing)
else:
    from install import destination
    from footprint import environment, measure
    from package import (APP_ICON, CODE_RESOURCES, LINK_HELPER, LINK_PLIST,
                          LINK_RESOURCES, LOGIN_HELPER, PRIVACY, Signing)

ROOT = Path(__file__).resolve().parents[1]
EXECUTABLES = {
    "Linux": "silex",
    "Darwin": "Silex.app/Contents/MacOS/silex",
    "Windows": "silex.exe",
}
PLIST = "Silex.app/Contents/Info.plist"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def verify_dist(dist, *, detached=False):
    require(dist.is_dir(), "Missing distribution directory")
    files = set(dist.iterdir())
    require(all(p.is_file() and not p.is_symlink() for p in files),
            "Expected only regular files in dist")
    artifacts = {p for p in files if p.suffix not in {".sha256", ".asc"}}
    expected = artifacts | {Path(f"{p}.sha256") for p in artifacts}
    if detached:
        expected |= {Path(f"{p}.asc") for p in artifacts}
    require(artifacts and files == expected, "Missing or orphaned checksum or signature sidecar")
    for path in sorted(artifacts):
        require(path.name.endswith((".tar.gz", ".zip", ".deb", ".dmg")),
                "Unexpected artifact type")
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        require(Path(f"{path}.sha256").read_bytes() == f"{digest}  {path.name}\n".encode(),
                f"Checksum mismatch for {path.name}")
    return artifacts


def check_tile_png(image, edge):
    require(image.startswith(b"\x89PNG\r\n\x1a\n"), "Expected embedded PNG")
    pos = 8
    for expected in (b"IHDR", b"IDAT", b"IEND"):
        size, kind = struct.unpack_from(">I4s", image, pos)
        payload = image[pos + 8:pos + 8 + size]
        checksum = struct.unpack_from(">I", image, pos + 8 + size)[0]
        require(kind == expected and checksum == zlib.crc32(kind + payload), "Bad PNG chunk")
        pos += size + 12
        if kind == b"IHDR":
            require(struct.unpack(">IIBBBBB", payload) == (edge, edge, 8, 6, 0, 0, 0),
                    "Wrong icon dimensions or format")
        if kind == b"IDAT":
            pixels = zlib.decompress(payload)
            stride = edge * 4 + 1
            center = (edge // 2) * stride + (edge // 2) * 4 + 1
            require(len(pixels) == stride * edge and not any(pixels[::stride])
                    and pixels[4] == 0 and pixels[center + 3] == 255, "Wrong tile opacity")
            if edge >= 128:
                require(pixels[center:center + 3] == bytes((255, 123, 105)),
                        "Unexpected default tile color")
    require(pos == len(image), "Unexpected bytes after PNG")


def check_bundle_icon(data):
    """Check the ICNS directory and independently decode each unfiltered RGBA image."""
    require(data[:8] == b"icns" + struct.pack(">I", len(data)), "Invalid icon header")
    sizes = {b"icp4": 16, b"icp5": 32, b"icp6": 64, b"ic07": 128, b"ic08": 256,
             b"ic09": 512, b"ic10": 1024, b"ic11": 32, b"ic12": 64, b"ic13": 256,
             b"ic14": 512}
    offset = 8
    while offset < len(data):
        tag, length = struct.unpack_from(">4sI", data, offset)
        edge = sizes.pop(tag, None)
        require(edge and length > 8 and offset + length <= len(data), "Bad icon entry")
        image = data[offset + 8:offset + length]
        offset += length
        check_tile_png(image, edge)
    require(not sizes, "Missing icon representation")


def unpack(archive, root, system, version, *, signed=False):
    exe = EXECUTABLES[system]
    expected = {exe, "README.md", "LICENSE", "install.py", "INSTALL.md"}
    if system == "Darwin":
        expected.update((PLIST, APP_ICON, LOGIN_HELPER, LINK_HELPER, LINK_PLIST))
        if signed:
            expected.update((CODE_RESOURCES, LINK_RESOURCES))

    def copy(name, mode, source):
        require(name in expected, "Unexpected or duplicate archive entry")
        expected.remove(name)
        runnable = name in (exe, LOGIN_HELPER, LINK_HELPER)
        require(mode == (0o755 if runnable else 0o644), "Unexpected archive permissions")
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as out:
            shutil.copyfileobj(source, out)
        if runnable and system != "Windows":
            path.chmod(0o755)

    if system == "Linux":
        with tarfile.open(archive, "r|gz") as tar:
            for entry in tar:
                require(entry.type == tarfile.REGTYPE, "Expected regular tar entry")
                require(entry.uid == entry.gid == entry.mtime == 0 and not entry.uname
                        and not entry.gname and not entry.pax_headers, "Unexpected tar metadata")
                with tar.extractfile(entry) as src:
                    copy(entry.name, entry.mode, src)
    else:
        with zipfile.ZipFile(archive) as bundle:
            require(not bundle.comment, "Unexpected ZIP archive comment")
            for entry in bundle.infolist():
                mode = entry.external_attr >> 16
                require(stat.S_ISREG(mode), "Expected regular ZIP entry")
                require(entry.create_system == 3 and entry.orig_filename == entry.filename
                        and entry.date_time == (1980, 1, 1, 0, 0, 0) and not entry.comment
                        and not entry.extra, "Unexpected ZIP metadata")
                with bundle.open(entry) as src:
                    copy(entry.filename, stat.S_IMODE(mode), src)
    require(not expected, "Incomplete archive payload")
    if system == "Darwin":
        info = plistlib.loads((root / PLIST).read_bytes())
        require(info.get("CFBundleIconFile") == Path(APP_ICON).name, "Wrong macOS icon name")
        check_bundle_icon((root / APP_ICON).read_bytes())
        links = plistlib.loads((root / LINK_PLIST).read_bytes())
        require("CFBundleURLTypes" not in info
                and links.get("CFBundlePackageType") == "APPL"
                and links.get("CFBundleIdentifier") == "io.github.mkusaka.silex.links"
                and links.get("CFBundleExecutable") == "silex-links"
                and links.get("CFBundleVersion") == version
                and links.get("LSUIElement") is True
                and links.get("CFBundleURLTypes") == [{
                    "CFBundleURLName": "io.github.mkusaka.silex.navigation",
                    "CFBundleURLSchemes": ["silex"], "CFBundleTypeRole": "Viewer",
                }], "Wrong macOS link receiver metadata")
        require(info.get("CFBundlePackageType") == "APPL"
                and info.get("CFBundleExecutable") == "silex"
                and info.get("CFBundleShortVersionString") == version
                and info.get("CFBundleVersion") == version
                and info.get("CFBundleIdentifier") == "io.github.mkusaka.silex"
                and all(info.get(key) == value for key, value in PRIVACY.items()),
                "Wrong macOS bundle metadata")
    return root / exe


def smoke(binary, home, version, *, reinstall=False, upgraded=False):
    home.mkdir(exist_ok=reinstall or upgraded)
    env = environment(home)

    def run(*args, request=None):
        try:
            return subprocess.check_output(
                [binary, *args], env=env, cwd=home, stderr=subprocess.PIPE,
                encoding="utf-8", timeout=30,
                **({"stdin": subprocess.DEVNULL} if request is None else {"input": request}),
            ).strip()
        except (OSError, subprocess.SubprocessError):
            raise SystemExit("Installed executable failed an isolated CLI check") from None

    def config(*args):
        result = json.loads(run("ctl", "config", *args))
        require(result["ok"] is True, "Packaged configuration operation failed")
        return result["data"]

    def settings(*args):
        return json.loads(run("settings", *args))

    key = "command:clipboard"
    require(run("--version") == f"silex {version}", "Wrong executable version")
    if reinstall or upgraded:
        require(config("get", "window_gaps")["value"] == 9, "Setting lost after replacement")
        require(settings("show")["aliases"].get(key) == "fixture", "Alias lost after replacement")
        if upgraded:
            return
        require(config("reset", "window_gaps")["value"] == 0, "Could not restore a default")
        settings("unalias", key)
        require(key not in settings("show")["aliases"], "Could not remove the test alias")
        require(config("get", "window_gaps")["value"] == 0, "Reset failed after restart")
        return

    reply = json.loads(run("--demo", "ctl", "search", "20% off 150"))
    require(reply["ok"] is True and reply["data"][0]["copy_text"] == "120",
            "Unexpected demo result")
    require(len(json.loads(run("--demo", "ctl", "config", "list"))["data"]) == 43,
            "Packaged registry is incomplete")
    entries = json.loads(run("--demo", "ctl", "commands"))["data"]
    require(len({entry["key"] for entry in entries}) >= 111, "Missing launcher commands")
    emoji = json.loads(run("--demo", "ctl", "search", ":fire:"))
    require(emoji["data"] and emoji["data"][0]["copy_text"] == "🔥",
            "Missing embedded emoji catalog")
    icons = json.loads(run("ext", "icons", "--json"))
    names = (ROOT / "src/extensions/icons.txt").read_text(encoding="utf-8").splitlines()
    require(icons == {"ok": True, "data": {"count": len(names), "icons": names}},
            "Missing or mismatched extension icons")
    request = '{"jsonrpc":"2.0","id":7,"method":"tools/list"}\n'
    catalog = json.loads(run("--demo", "mcp", request=request))
    require(catalog["result"] == json.loads((ROOT / "src/mcp.json").read_text(encoding="utf-8")),
            "Missing or mismatched MCP declarations")
    require(not any(home.iterdir()), "Demo modified the synthetic home")
    require(config("get", "window_gaps")["value"] == 0, "Initial profile was not clean")
    require(config("set", "window_gaps", "9")["changed"], "Could not persist a setting")
    require(config("get", "window_gaps")["value"] == 9, "Could not reopen a setting")
    require(settings("alias", key, "fixture")["changed"], "Could not create the test alias")
    require((home / "profile/config/control-settings.json").is_file(),
            "Configuration escaped the selected profile")


def check_handlers(root, env):
    # Both helpers return before acquiring a live service or application.
    for helper in (LOGIN_HELPER, LINK_HELPER):
        result = subprocess.run(
            [root / helper, "--check"], cwd=root, env=env,
            stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
        )
        require(result.returncode == 0 and result.stdout == b"ok\n",
                f"Invalid macOS handler check for {Path(helper).name}")


def handlers_only(archive, version, signer):
    with tempfile.TemporaryDirectory(prefix="silex handler test ") as tmp:
        root = Path(tmp)
        home = root / "test user"
        home.mkdir()
        staging = root / "staging"
        unpack(archive, staging, "Darwin", version, signed=signer is not None)
        if signer:
            signer.verify(staging / "Silex.app")
        check_handlers(staging, environment(home))


def check_login_status(root, env):
    # Never change the host login item in package verification.
    result = subprocess.run(
        [root / LOGIN_HELPER, "status"], cwd=root, env=env,
        stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
    )
    require(result.returncode == 0 and result.stdout in (b"off\n", b"on\n", b"approval\n"),
            "Unexpected macOS login helper status")


def install_cycle(archive, system, version, signer):
    # Install, remove and reinstall only under this temporary prefix. Keep
    # the profile outside the prefix and never invoke a package manager.
    with tempfile.TemporaryDirectory(prefix="silex installation ") as tmp:
        root = Path(tmp)
        staging = root / "staging"
        home = root / "test user"
        account = root / "installer user"
        account.mkdir()
        env = environment(account)
        installed = destination(account, system, Path(env["LOCALAPPDATA"]))

        def verify_payload(folder):
            if signer and system != "Linux":
                signer.verify(folder / ("Silex.app" if system == "Darwin" else EXECUTABLES[system]))

        if signer and system == "Linux":
            signer.verify(archive)
        unpack(archive, staging, system, version, signed=signer is not None)
        # Authenticate the extracted executables before invoking even the
        # byte-matched installer. Recheck every installed copy independently.
        verify_payload(staging)
        for name, expected in [("LICENSE", ROOT / "LICENSE"), ("README.md", ROOT / "README.md"),
                               ("INSTALL.md", ROOT / "docs/INSTALL.md")]:
            require((staging / name).read_bytes() == expected.read_bytes(),
                    "Unexpected packaged documentation")
        installer = staging / "install.py"
        require(installer.read_bytes() == Path(__file__).with_name("install.py").read_bytes(),
                "Unexpected installer source")

        def invoke(script, *args):
            result = subprocess.run(
                [sys.executable, "-I", "-B", script, *args], cwd=account, env=env,
                capture_output=True, stdin=subprocess.DEVNULL, timeout=60,
            )
            require(result.returncode == 0, "Installer operation failed")
            return result.stdout

        for reinstall in (False, True):
            invoke(installer, "install")
            require(not installed.exists(), "Install preview modified the prefix")
            invoke(installer, "install", "--apply")
            verify_payload(installed)
            require(b"Verified installation" in invoke(installed / "install.py", "status"),
                    "Installer did not recognize the installed payload")
            binary = installed / EXECUTABLES[system]
            if system == "Darwin":
                check_login_status(installed, env)
                check_handlers(installed, env)
            if not reinstall:
                report = measure(binary, 3)
            smoke(binary, home, version, reinstall=reinstall)
            if not reinstall:
                invoke(installer, "upgrade")
                require(binary.is_file(), "Upgrade preview removed the executable")
                invoke(installer, "upgrade", "--apply")
                verify_payload(installed)
                require(b"Verified installation" in invoke(installer, "status"),
                        "Upgrade did not preserve the expected application")
                if system == "Darwin":
                    check_login_status(installed, env)
                    check_handlers(installed, env)
                smoke(binary, home, version, upgraded=True)
            invoke(installer, "uninstall")
            require(binary.is_file(), "Uninstall preview removed the executable")
            invoke(installer, "uninstall", "--apply")
            require(not installed.exists(), "Temporary installation removal failed")
            require((home / "profile").is_dir(), "Installation removal lost the profile")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path)
    parser.add_argument("--signed", action="store_true",
                        help="Require the expected native signer before smoke testing")
    parser.add_argument("--macos-handlers-only", action="store_true",
                        help="Check Swift handlers with synthetic inputs only, without installation")
    args = parser.parse_args()
    system = platform.system()
    require(system in EXECUTABLES, "Unsupported host")
    require(not args.macos_handlers_only or system == "Darwin", "Handler smoke requires macOS")
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    signer = Signing(system) if args.signed else None
    dist = args.dist or ROOT / ("target/signed" if args.signed else "dist")
    artifacts = verify_dist(dist, detached=args.signed and system == "Linux")
    suffix = "tar.gz" if system == "Linux" else "zip"
    stem = f"silex-{version}-{system.lower()}-{platform.machine().lower()}"
    archive = dist / f"{stem}.{suffix}"
    require(archive in artifacts, "No archive for the current host and manifest version")
    if signer:
        allowed = {archive}
        if system in {"Darwin", "Linux"}:
            allowed.add(dist / (stem + (".dmg" if system == "Darwin" else ".deb")))
        require(artifacts <= allowed, "Unexpected artifact in the signed directory")
        for artifact in artifacts:
            if artifact != archive:
                signer.verify(artifact)
    if args.macos_handlers_only:
        handlers_only(archive, version, signer)
        print("Verified macOS login and URL handlers with synthetic inputs")
        return
    report = install_cycle(archive, system, version, signer)
    print(json.dumps(report, sort_keys=True))
    print(f"Verified {len(artifacts)} checksums, installed, upgraded, reinstalled and removed {archive.name}")


if __name__ == "__main__":
    main()
