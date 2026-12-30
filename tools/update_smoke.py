"""Drive the signed updater and managed installation with private, inert test files."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

from footprint import environment
from install import destination, manage
from native_archive import require, unpack


def archive(path, version):
    # Only the update CLI runs. No code from the tested package is executed.
    with tarfile.open(path, "w:gz") as out:
        for name in ["silex", "LICENSE", "README.md", "INSTALL.md", "install.py"]:
            content = f"fixture {name} version {version}".encode()
            entry = tarfile.TarInfo(name)
            entry.mode = 0o755 if name == "silex" else 0o644
            entry.size = len(content)
            out.addfile(entry, io.BytesIO(content))


def exercise(binary, root):
    env = environment(root)
    env["PATH"] = os.defpath
    key = root / "fixture"
    account = root / "installer user"
    account.mkdir(mode=0o700)

    def run(*argv, reject=False):
        try:
            result = subprocess.run(argv, cwd=root, env=env, capture_output=True,
                                    stdin=subprocess.DEVNULL, timeout=30)
        except (OSError, subprocess.TimeoutExpired):
            raise SystemExit("Update fixture process unavailable") from None
        require(result.returncode == 1 if reject else result.returncode == 0,
                "Unexpected result in " + ("signature setup" if argv[0] == "ssh-keygen" else argv[2]))
        return result.stdout.decode().strip()

    run("ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "fixture", "-f", key)
    profile = Path(run(binary, "update", "init-signed", key.with_suffix(".pub")))
    require(profile.parent == root and profile.is_dir(), "Wrong staging profile location")

    def sign(file, namespace):
        run("ssh-keygen", "-q", "-Y", "sign", "-f", key, "-n", namespace, file)
        return file.with_name(file.name + ".sig")

    def stage(sequence):
        payload = root / f"archive-{sequence}.tar.gz"
        archive(payload, sequence)
        digest = hashlib.sha256(payload.read_bytes()).hexdigest()
        version = f"1.0.{sequence}"
        doc = {"schema": 1, "artifact": "desktop", "app": "silex", "channel": "stable",
               "published_at": "2026-12-30T00:00:00Z", "sequence": sequence,
               "release": {"version": version, "rollout_percent": 100,
                           "distributions": [{"kind": "direct"}], "targets": {"linux-x64": {
                               "url": f"/release/silex/files/{digest}/silex.tar.gz",
                               "sha256": digest, "size": payload.stat().st_size}}}}
        meta = root / f"manifest-{sequence}.json"
        meta.write_text(json.dumps(doc), encoding="utf-8")
        proof = sign(meta, "silex-release-manifest-v1")
        signature = sign(payload, "silex-update-v1")
        args = [binary, "update", "stage-release", profile, "stable", "linux-x64", meta]
        run(*args, signature, payload, signature, reject=True)
        run(*args, proof, payload, signature)
        for temporary in (meta, proof, payload, signature):
            temporary.unlink()
        return digest

    def install(sequence, digest, high_water, label):
        status = json.loads(run(binary, "update", "status-json", profile))
        require(status["high_water"] == high_water and status["staged"]["sha256"] == digest
                and status["staged"]["release"]["sequence"] == sequence,
                "Release record did not survive restart")
        report = json.loads(run(binary, "update", "prepare", profile))
        prepared = (profile / report["prepared"]).resolve()
        require(prepared.is_relative_to(profile) and prepared.name == "silex.tar.gz"
                and hashlib.sha256(prepared.read_bytes()).hexdigest() == digest,
                "Archive copy failed verification")
        extracted = root / label
        unpack(prepared, extracted, "Linux", f"1.0.{sequence}")
        action = "install" if label == "initial" else "upgrade"
        target = destination(account, "Linux")
        previous = (target / "silex").read_bytes() if target.exists() else None
        manage(action, extracted, account, "Linux")
        require(((target / "silex").read_bytes() if target.exists() else None) == previous,
                "Preview changed installed files")
        manage(action, extracted, account, "Linux", apply=True)
        require((target / "silex").read_text() == f"fixture silex version {sequence}",
                "Unexpected installed version")

    first = stage(1)
    install(1, first, 1, "initial")
    install(2, stage(2), 2, "second")
    run(binary, "update", "rollback", profile)
    install(1, first, 2, "restore")
    manage("uninstall", root / "restore", account, "Linux", apply=True)
    require(not destination(account, "Linux").exists(), "Fixture installation left behind")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        exercise(args.binary.resolve(), Path(directory).resolve())
    print("Signed release preview, install, upgrade, rollback and uninstall passed")
