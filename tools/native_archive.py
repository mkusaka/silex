"""Verify a trusted local dist directory and smoke test the host archive."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import stat
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

if __package__:
    from .package import CODE_RESOURCES, PRIVACY, Signing
else:
    from package import CODE_RESOURCES, PRIVACY, Signing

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


def unpack(archive, root, system, version, *, signed=False):
    exe = EXECUTABLES[system]
    expected = {exe, "README.md", "LICENSE"}
    if system == "Darwin":
        expected.add(PLIST)
        if signed:
            expected.add(CODE_RESOURCES)

    def copy(name, mode, source):
        require(name in expected, "Unexpected or duplicate archive entry")
        expected.remove(name)
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as out:
            shutil.copyfileobj(source, out)
        if name == exe and system != "Windows":
            require(mode & stat.S_IXUSR, "Missing executable mode")
            path.chmod(0o755)

    if system == "Linux":
        with tarfile.open(archive, "r|gz") as tar:
            for entry in tar:
                require(entry.isfile(), "Expected regular tar entry")
                with tar.extractfile(entry) as src:
                    copy(entry.name, entry.mode, src)
    else:
        with zipfile.ZipFile(archive) as bundle:
            for entry in bundle.infolist():
                mode = entry.external_attr >> 16
                require(stat.S_ISREG(mode), "Expected regular ZIP entry")
                with bundle.open(entry) as src:
                    copy(entry.filename, mode, src)
    require(not expected, "Incomplete archive payload")
    if system == "Darwin":
        info = plistlib.loads((root / PLIST).read_bytes())
        require(info.get("CFBundleExecutable") == "silex"
                and info.get("CFBundleShortVersionString") == version
                and info.get("CFBundleVersion") == version
                and info.get("CFBundleIdentifier") == "io.github.mkusaka.silex"
                and all(info.get(key) == value for key, value in PRIVACY.items()),
                "Wrong macOS bundle metadata")
    return root / exe


def smoke(binary, home, version):
    home.mkdir()
    env = {k: os.environ[k] for k in ("PATH", "SystemRoot", "WINDIR") if k in os.environ}
    env.update(HOME=str(home), USERPROFILE=str(home), SILEX_HOME=str(home / "profile"),
               APPDATA=str(home / "roaming"), LOCALAPPDATA=str(home / "local"))

    def run(*args):
        return subprocess.check_output(
            [binary, *args], env=env, cwd=home, stdin=subprocess.DEVNULL,
            encoding="utf-8", timeout=30,
        ).strip()

    require(run("--version") == f"silex {version}", "Wrong executable version")
    reply = json.loads(run("--demo", "ctl", "search", "20% off 150"))
    require(reply["ok"] is True and reply["data"][0]["copy_text"] == "120",
            "Unexpected demo result")
    require(len(json.loads(run("--demo", "ctl", "config", "list"))["data"]) == 43,
            "Packaged registry is incomplete")
    entries = json.loads(run("--demo", "ctl", "commands"))["data"]
    require(len({entry["key"] for entry in entries}) >= 111, "Missing launcher commands")
    require(not any(home.iterdir()), "Demo modified the synthetic home")
    # Use a disposable live profile only after the demo isolation check.
    def config(*args):
        result = json.loads(run("ctl", "config", *args))
        require(result["ok"] is True, "Packaged configuration operation failed")
        return result["data"]
    require(config("set", "window_gaps", "9")["changed"], "Could not persist a setting")
    require(config("get", "window_gaps")["value"] == 9, "Could not reopen a setting")
    require(config("reset", "window_gaps")["value"] == 0, "Could not restore a default")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path)
    parser.add_argument("--signed", action="store_true",
                        help="Require the expected native signer before smoke testing")
    args = parser.parse_args()
    system = platform.system()
    require(system in EXECUTABLES, "Unsupported host")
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
            if system == "Linux" or artifact.suffix == ".dmg":
                signer.verify(artifact)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        payload = root / "payload"
        binary = unpack(archive, payload, system, version, signed=args.signed)
        if signer and system != "Linux":
            signer.verify(payload / "Silex.app" if system == "Darwin" else binary)
        smoke(binary, root / "home", version)
    print(f"Verified {len(artifacts)} checksums and launched {archive.name}")


if __name__ == "__main__":
    main()
