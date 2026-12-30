"""Exercise Linux preview packaging with an existing binary in a temporary tree."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from unittest.mock import Mock, patch

if __package__:
    from . import package
    from .deb_smoke import check_linux_icons
    from .native_archive import (check_bundle_icon, check_handlers, check_login_status,
                                 handlers_only, install_cycle, unpack)
else:
    import package
    from deb_smoke import check_linux_icons
    from native_archive import (check_bundle_icon, check_handlers, check_login_status,
                                 handlers_only, install_cycle, unpack)

ROOT = Path(__file__).resolve().parents[1]


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check_cli(binary, expected_hash, version, env):
    require(binary.is_file() and os.access(binary, os.X_OK), "Missing executable")
    require(digest(binary) == expected_hash, "Packaged binary differs from input")

    def run(*args):
        return subprocess.check_output(
            [binary, *args], cwd=env["HOME"], env=env, text=True, timeout=15
        ).strip()

    require(run("--version") == f"silex {version}", "Version mismatch")
    reply = json.loads(run("--demo", "ctl", "search", "20% off 150"))
    require(reply["ok"] is True and reply["data"][0]["copy_text"] == "120",
            "Unexpected calculator result")
    require(not any(Path(env["HOME"]).iterdir()), "Demo wrote to the test home")


def check_mac_helper(stage):
    """Check packaging commands without a compiler, signing keys or login service."""
    root = stage / "signing" / "payload"
    bundle = root / "Silex.app"
    helper = root / package.LOGIN_HELPER
    helper.parent.mkdir(parents=True)
    helper.write_bytes(b"fixture")
    with patch.object(package, "run_private") as invoke, patch.object(
        platform, "machine", return_value="arm64"
    ):
        package.build_mac_helper(helper, "login")
        command = invoke.call_args.args[0]
        require(command[:4] == ["/usr/bin/xcrun", "--sdk", "macosx", "swiftc"]
                and "arm64-apple-macosx15.0" in command and command[-1] == helper
                and command[-3].is_file(), "Missing login helper source or build target")
        receiver = root / package.LINK_BUNDLE
        links = root / package.LINK_HELPER
        links.parent.mkdir(parents=True)
        links.write_bytes(b"fixture")
        package.build_mac_helper(links, "links")
        command = invoke.call_args.args[0]
        require(command[-1] == links and command[-3].name == "links.swift"
                and command[-3].is_file(), "Missing Swift URL receiver")
        invoke.reset_mock()
        with patch.dict(os.environ, SILEX_SIGN_IDENTITY="0" * 40):
            package.Signing("Darwin", signing=True).sign(bundle)
        calls = [call.args[0] for call in invoke.call_args_list]
        require([args[-1] for args in calls] == [helper, receiver, bundle] * 2
                and all("--sign" in args and "runtime" in args for args in calls[:3])
                and [args[-1] for args in calls if "--entitlements" in args] == [bundle]
                and all("--verify" in args and "--strict" in args for args in calls[3:]),
                "Expected inside-out signing and verification")
    with patch.object(subprocess, "run") as run:
        for status, output, valid in ((0, b"on\n", True), (0, b"off\n", True),
                                      (0, b"approval\n", True), (1, b"on\n", False),
                                      (0, b"on\noff\n", False)):
            run.return_value = subprocess.CompletedProcess([], status, stdout=output)
            try:
                check_login_status(root, {})
            except SystemExit:
                require(not valid, "Rejected a valid login status")
            else:
                require(valid, "Accepted an invalid login status")
        require(run.call_count == 5 and all(call.args[0] == [helper, "status"]
                                            for call in run.call_args_list),
                "Packaged login check must only request status")


    with patch.object(subprocess, "run") as run:
        for status, output, valid in ((0, b"ok\n", True), (1, b"ok\n", False),
                                      (0, b"ok\nok\n", False)):
            run.return_value = subprocess.CompletedProcess([], status, stdout=output)
            try:
                check_handlers(root, {})
            except SystemExit:
                require(not valid, "Rejected a valid URL receiver check")
            else:
                require(valid, "Accepted an invalid URL receiver check")
        require([call.args[0] for call in run.call_args_list] ==
                [[helper, "--check"], [links, "--check"], [helper, "--check"], [helper, "--check"]],
                "Handler smoke must never send a link or query the login service")


def check_handlers_only(archive, version):
    with patch.object(subprocess, "run") as run:
        run.return_value = subprocess.CompletedProcess([], 0, stdout=b"ok\n")
        handlers_only(archive, version, None)
        require(len(run.call_args_list) == 2, "Unexpected number of handler invocations")
        for call, helper in zip(run.call_args_list, (package.LOGIN_HELPER, package.LINK_HELPER)):
            staging = call.kwargs["cwd"]
            require(call.args[0] == [staging / helper, "--check"]
                    and call.kwargs["stdin"] == subprocess.DEVNULL
                    and Path(call.kwargs["env"]["HOME"]) == staging.parent / "test user",
                    "Handler-only check escaped the synthetic account")


def check_signature_barrier(archive, system, version):
    """An unverifiable native ZIP must stop before even the first installer preview."""
    candidate = archive.parent.parent / "rejected.zip"
    shutil.copyfile(archive, candidate)
    if system == "Darwin":
        # The signed layout adds CodeResources. No signature or credential is created.
        with zipfile.ZipFile(candidate, "a") as bundle:
            for name in (package.CODE_RESOURCES, package.LINK_RESOURCES):
                item = zipfile.ZipInfo(name)
                item.create_system = 3
                item.external_attr = 0o100644 << 16
                bundle.writestr(item, b"fixture")
    signer = Mock()
    signer.verify.side_effect = SystemExit("mock refusal")
    with patch.object(subprocess, "run", side_effect=AssertionError("Ran unverified payload")):
        if system == "Darwin":
            try:
                handlers_only(candidate, version, signer)
            except SystemExit as error:
                require(str(error) == "mock refusal", "Handler smoke skipped signature check")
            else:
                raise SystemExit("Handler smoke accepted an unauthenticated payload")
            signer.verify.assert_called_once()
            signer.verify.reset_mock()
        try:
            install_cycle(candidate, system, version, signer)
        except SystemExit as error:
            require(str(error) == "mock refusal", "Did not reach signature check")
        else:
            raise SystemExit("Accepted an unauthenticated payload")
    signer.verify.assert_called_once()
    target = signer.verify.call_args.args[0]
    require(target.name == ("Silex.app" if system == "Darwin" else "silex.exe")
            and target.parent.name == "staging", "Wrong preflight signature target")


def check_archive_metadata(stage):
    """Exercise tiny archives with one altered header field at a time."""
    for system, exe in (("Linux", "silex"), ("Windows", "silex.exe")):
        linux = system == "Linux"
        metadata = ({"mtime": 10, "uid": 5, "gid": 5, "uname": "fixture", "gname": "fixture",
                     "pax_headers": {"comment": "fixture"}} if linux else
                    {"date_time": (2001, 1, 1, 0, 0, 0), "create_system": 0,
                     "comment": b"fixture", "extra": b"\xfe\xca\x00\x00"})
        cases = ["clean", "unrunnable", "writable", "executable_data", *metadata]
        if not linux:
            cases.append("archive_comment")
        for case in cases:
            prefix = stage / f"metadata-{system}-{case}"
            candidate = prefix.with_suffix(".archive")
            with (tarfile.open(candidate, "w:gz") if linux else zipfile.ZipFile(candidate, "w")) as bundle:
                if case == "archive_comment":
                    bundle.comment = b"fixture"
                for name in [exe, "install.py", "LICENSE", "README.md", "INSTALL.md"]:
                    mode = 0o755 if name == exe else 0o644
                    if name == exe and case == "unrunnable":
                        mode = 0o644
                    if name == exe and case == "writable":
                        mode = 0o777
                    if name == "install.py" and case == "executable_data":
                        mode = 0o755
                    if linux:
                        member = tarfile.TarInfo(name)
                        member.mode = mode
                    else:
                        member = zipfile.ZipInfo(name)
                        member.create_system = 3
                        member.external_attr = (0o100000 | mode) << 16
                    if name == exe and case in metadata:
                        setattr(member, case, metadata[case])
                    if linux:
                        bundle.addfile(member)
                    else:
                        bundle.writestr(member, b"")
            try:
                unpack(candidate, prefix, system, "0.0.0")
            except SystemExit as error:
                expected = "Unexpected archive permissions"
                if case in metadata:
                    expected = "Unexpected tar metadata" if linux else "Unexpected ZIP metadata"
                elif case == "archive_comment":
                    expected = "Unexpected ZIP archive comment"
                require(case != "clean" and str(error) == expected, f"Wrong failure for {system} {case}")
            else:
                require(case == "clean", f"Accepted unexpected {system} {case}")


def check_zip_layouts(stage, version, env):
    """Exercise the real ZIP paths with placeholder bytes, without a native toolchain."""
    driver = """
import platform, runpy, sys
system, script = sys.argv[1:]
platform.system = lambda: system
platform.machine = lambda: "fixture"
sys.argv = [script, "--archive-only"]
entry = runpy.run_path(script)["main"]
entry.__globals__["build_mac_helper"] = lambda path, name: path.write_bytes(b"helper fixture")
entry()
"""
    check_mac_helper(stage)
    for system in ("Darwin", "Windows"):
        project = stage / system
        release = project / "target/release"
        release.mkdir(parents=True)
        for name in ("Cargo.toml", "README.md", "LICENSE"):
            shutil.copyfile(stage / name, project / name)
        exe = "silex.exe" if system == "Windows" else "silex"
        (release / exe).write_bytes(b"placeholder")
        subprocess.run([sys.executable, "-c", driver, system, ROOT / "tools/package.py"],
                       cwd=project, env=env, check=True, timeout=30)
        archive = project / "dist" / f"silex-{version}-{system.lower()}-fixture.zip"
        expected = ["INSTALL.md", "LICENSE", "README.md", "install.py"]
        with zipfile.ZipFile(archive) as bundle:
            if system == "Darwin":
                plist = "Silex.app/Contents/Info.plist"
                info = plistlib.loads(bundle.read(plist))
                require(info["CFBundleVersion"] == version, "Wrong bundle version")
                require(info["CFBundleExecutable"] == exe, "Wrong bundle executable")
                require(info["CFBundleIdentifier"] == "io.github.mkusaka.silex",
                        "Unexpected bundle ID")
                for key in ("NSCameraUsageDescription", "NSAppleEventsUsageDescription",
                            "NSBluetoothAlwaysUsageDescription", "NSAppBundlesUsageDescription",
                            "NSDownloadsFolderUsageDescription", "NSDesktopFolderUsageDescription",
                            "NSDocumentsFolderUsageDescription"):
                    require(len(info.get(key, "").strip()) > 20, f"Missing privacy purpose {key}")
                require("NSMicrophoneUsageDescription" not in info,
                        "A video-only preview should not request microphone recording")
                exe = f"Silex.app/Contents/MacOS/{exe}"
                icon = "Silex.app/Contents/Resources/Silex.icns"
                require(info["CFBundleIconFile"] == Path(icon).name, "Wrong bundle icon")
                check_bundle_icon(bundle.read(icon))
                helper = "Silex.app/Contents/MacOS/silex-login"
                require(bundle.read(helper) == b"helper fixture" and
                        bundle.getinfo(helper).external_attr >> 16 == 0o100755, "Wrong helper")
                links = plistlib.loads(bundle.read(package.LINK_PLIST))
                require("CFBundleURLTypes" not in info and
                        links["CFBundleURLTypes"][0]["CFBundleURLSchemes"] == ["silex"]
                        and links["CFBundleExecutable"] == "silex-links"
                        and bundle.getinfo(package.LINK_HELPER).external_attr >> 16 == 0o100755,
                        "Unexpected URL receiver identity or executable mode")
                expected.extend([plist, icon, helper, package.LINK_HELPER, package.LINK_PLIST])
            expected.append(exe)
            require(sorted(bundle.namelist()) == sorted(expected), "Wrong ZIP layout")
            require(bundle.getinfo(exe).external_attr >> 16 == 0o100755, "Wrong ZIP mode")
            require(bundle.read(exe) == b"placeholder", "Wrong ZIP executable")
        require(Path(f"{archive}.sha256").read_bytes()
                == f"{digest(archive)}  {archive.name}\n".encode("ascii"), "Wrong ZIP digest")
        if system == "Darwin":
            check_handlers_only(archive, version)
        check_signature_barrier(archive, system, version)
        # A signing request must stop before an OS tool is invoked when no
        # identity was supplied. Never create keys or sign placeholder bytes.
        rejected = subprocess.run(
            [sys.executable, "-c", driver.replace('"--archive-only"', '"--archive-only", "--sign"'),
             system, ROOT / "tools/package.py"],
            cwd=project, env=env, capture_output=True, timeout=15,
        )
        require(rejected.returncode != 0 and b"SILEX_SIGN_IDENTITY" in rejected.stderr,
                "Signing must require an explicit identity")
        require(not (project / "target/signed").exists(), "Signing failure left a payload")
    print("Passed synthetic Windows and macOS archive checks")


def check_deb_reproducibility(stage, version):
    """Compare independent small builds without invoking an ELF or changing the package database."""
    binary = stage / "placeholder"
    binary.write_bytes(b"fixture")
    for invalid in ("-1", "1.5", "4294967296"):
        with patch.dict(os.environ, SOURCE_DATE_EPOCH=invalid):
            try:
                package.deb_epoch()
            except SystemExit:
                continue
            raise SystemExit("Accepted invalid Debian package timestamp")
    for epoch in (None, "4000000000"):
        builds = []
        for index in range(2):
            folder = stage / f"deb-{epoch}-{index}"
            folder.mkdir()
            os.utime(binary, (index, index))
            with patch.dict(os.environ, DPKG_DEB_COMPRESSOR_TYPE="gzip"), patch.object(
                package, "deb_dependencies", return_value="libc6 (>= 2.17)"
            ):
                if epoch is None:
                    os.environ.pop("SOURCE_DATE_EPOCH", None)
                else:
                    os.environ["SOURCE_DATE_EPOCH"] = epoch
                deb = package.build_deb(folder / "fixture", folder / "root", binary, version)
            builds.append(deb.read_bytes())
        require(builds[0] == builds[1], "Non-reproducible Debian package")
        # The first ar member follows the 8-byte magic and its 16-byte name.
        require(int(builds[0][24:36]) == int(epoch or 0), "Wrong Debian ar timestamp")
        for flag in ("--ctrl-tarfile", "--fsys-tarfile"):
            raw = subprocess.check_output(["dpkg-deb", flag, deb], timeout=30)
            with tarfile.open(fileobj=io.BytesIO(raw)) as archive:
                require({entry.mtime for entry in archive} == {int(epoch or 0)},
                        "Unnormalized Debian tar timestamp")


def smoke(stage, source):
    home = stage / "home"
    home.mkdir()
    env = {
        "HOME": str(home),
        "SILEX_HOME": str(home / ".silex"),
        "TMPDIR": str(stage),
        "PATH": os.environ["PATH"],
        "DPKG_DEB_THREADS_MAX": "1",
        "DPKG_DEB_COMPRESSOR_TYPE": "gzip",
        "DPKG_DEB_COMPRESSOR_LEVEL": "1",
    }
    release = stage / "target/release"
    release.mkdir(parents=True)
    binary = release / "silex"
    shutil.copy2(source, binary)
    expected_hash = digest(binary)
    for name in ("Cargo.toml", "README.md", "LICENSE"):
        shutil.copyfile(ROOT / name, stage / name)
    version = tomllib.loads((stage / "Cargo.toml").read_text())["package"]["version"]
    subprocess.run([sys.executable, "-B", ROOT / "tools/install_smoke.py"],
                   cwd=stage, env=env, check=True, timeout=30)
    check_archive_metadata(stage)
    check_zip_layouts(stage, version, env)
    check_deb_reproducibility(stage, version)
    for script, flag in (("package.py", "--sign"), ("native_archive.py", "--signed")):
        rejected = subprocess.run(
            [sys.executable, "-B", ROOT / "tools" / script, flag],
            cwd=stage, env=env, capture_output=True, timeout=15,
        )
        require(rejected.returncode != 0 and b"SILEX_SIGN_IDENTITY" in rejected.stderr,
                f"{script} must fail closed without a signing identity")
    subprocess.run([sys.executable, ROOT / "tools/package.py"], cwd=stage, env=env,
                   check=True, timeout=600)
    dist = stage / "dist"
    stem = f"silex-{version}-linux-{platform.machine().lower()}"
    archive = dist / f"{stem}.tar.gz"
    deb = dist / f"{stem}.deb"
    expected = set()
    for artifact in (archive, deb):
        checksum = dist / f"{artifact.name}.sha256"
        expected.update((artifact, checksum))
        require(checksum.read_text() == f"{digest(artifact)}  {artifact.name}\n",
                f"Checksum mismatch for {artifact.name}")
    require(set(dist.iterdir()) == expected, "Unexpected files in dist")

    subprocess.run([sys.executable, "-B", ROOT / "tools/native_archive.py", "--dist", dist],
                   cwd=stage, env=env, check=True, timeout=120)
    extracted = stage / "archive"
    extracted.mkdir()
    with tarfile.open(archive, "r:gz") as tar:
        members = [m for m in tar if not (m.isdir() and m.name == ".")]
        require(sorted(m.name.removeprefix("./") for m in members)
                == ["INSTALL.md", "LICENSE", "README.md", "install.py", "silex"], "Unexpected archive contents")
        for member in members:
            require(not (member.uid or member.gid or member.uname or member.gname),
                    "Unexpected host ownership in archive")
            require(member.isfile(), "Expected a regular archive member")
            dest = extracted / Path(member.name).name
            with tar.extractfile(member) as src, dest.open("wb") as out:
                shutil.copyfileobj(src, out)
            dest.chmod(member.mode & 0o777)
    for name in ("README.md", "LICENSE"):
        require(digest(extracted / name) == digest(stage / name), f"Wrong {name}")
    check_cli(extracted / "silex", expected_hash, version, env)
    shutil.rmtree(extracted)

    arch = subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip()
    for field, value in (("Package", "silex"), ("Version", version), ("Architecture", arch)):
        actual = subprocess.check_output(["dpkg-deb", "--field", deb, field], text=True)
        require(actual.strip() == value, f"Incorrect Debian {field}")
    prefix = stage / "prefix"
    subprocess.run(["dpkg-deb", "--extract", deb, prefix], check=True)
    files = sorted(p.relative_to(prefix).as_posix() for p in prefix.rglob("*")
                   if p.is_symlink() or not p.is_dir())
    require(files == ["usr/bin/silex", "usr/share/applications/io.github.mkusaka.silex.desktop",
                      "usr/share/doc/silex/INSTALL.md",
                      "usr/share/doc/silex/copyright", *sorted(package.HICOLOR)],
            "Unexpected Debian payload")
    check_linux_icons(prefix)
    require(digest(prefix / "usr/share/doc/silex/INSTALL.md") == digest(ROOT / "docs/INSTALL.md"), "Wrong Debian guide")
    require(digest(prefix / "usr/share/doc/silex/copyright") == digest(stage / "LICENSE"), "Wrong Debian license")
    check_cli(prefix / "usr/bin/silex", expected_hash, version, env)
    print(f"Passed {stem} tar.gz and deb checksums, payloads and CLI smoke checks")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/silex")
    args = parser.parse_args()
    require(platform.system() == "Linux", "This smoke check requires Linux")
    require(args.binary.is_file(), "Build silex first or supply --binary")
    for tool in ("dpkg", "dpkg-deb"):
        require(shutil.which(tool), f"Missing {tool}")
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="package smoke ") as stage:
        smoke(Path(stage), args.binary)


if __name__ == "__main__":
    main()
