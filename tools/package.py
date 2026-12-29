"""Create unsigned preview archives without publishing releases."""
from pathlib import Path
import hashlib
import platform
import plistlib
import shutil
import subprocess
import tempfile
import tomllib

os_name = platform.system()
version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
suffix = ".exe" if os_name == "Windows" else ""
binary = Path("target/release/silex" + suffix)
dest = Path("dist")
dest.mkdir(exist_ok=True)
base = dest / f"silex-{version}-{os_name.lower()}-{platform.machine().lower()}"

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    if os_name == "Darwin":
        contents = root / "Silex.app/Contents"
        exe = contents / "MacOS"
        exe.mkdir(parents=True)
        info = dict(CFBundleName="Silex", CFBundleIdentifier="io.github.mkusaka.silex",
                    CFBundleExecutable="silex", CFBundlePackageType="APPL",
                    CFBundleShortVersionString=version, CFBundleVersion=version,
                    NSHighResolutionCapable=True, LSMinimumSystemVersion="15.0")
        (contents/"Info.plist").write_bytes(plistlib.dumps(info))
    else:
        exe = root
    shutil.copy2(binary, exe / binary.name)
    for name in ("README.md","LICENSE"):
        shutil.copy2(name,root/name)
    fmt = "gztar" if os_name == "Linux" else "zip"
    archive = Path(shutil.make_archive(str(base),fmt,tmp))
    if os_name == "Darwin":
        subprocess.run(["hdiutil","create","-volname","Silex","-srcfolder",tmp,
                        "-format","UDZO",str(base)+".dmg"],check=True)
    if os_name == "Linux":
        pkg=root/"pkg"
        (pkg/"DEBIAN").mkdir(parents=True)
        (pkg/"usr/bin").mkdir(parents=True)
        (pkg/"usr/share/doc/silex").mkdir(parents=True)
        shutil.copy2(binary,pkg/"usr/bin/silex")
        shutil.copy2("LICENSE",pkg/"usr/share/doc/silex/copyright")
        arch=subprocess.check_output(["dpkg","--print-architecture"],text=True).strip()
        (pkg/"DEBIAN/control").write_text(
            f"Package: silex\nVersion: {version}\nArchitecture: {arch}\n"
            "Maintainer: Silex contributors\nDescription: Native launcher preview\n")
        subprocess.run(["dpkg-deb","--root-owner-group","--build",str(pkg),str(base)+".deb"],check=True)

for artifact in sorted(dest.glob(base.name+".*")):
    if artifact.suffix != ".sha256":
        digest=hashlib.sha256(artifact.read_bytes()).hexdigest()
        Path(str(artifact)+".sha256").write_text(f"{digest}  {artifact.name}\n")
