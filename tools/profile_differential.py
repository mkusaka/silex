"""Compare synthetic profile migrations against the v0.1.3 Linux config CLI."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


FIXTURE = Path(__file__).resolve().parents[1] / "tests/fixtures/profile"


def invoke(binary, home, *args):
    env = dict(HOME=home, SILEX_HOME=home, SWITCHBLADE_HOME=home,
               XDG_DATA_DIRS=home, XDG_DATA_HOME=home, XDG_CONFIG_HOME=home / ".config",
               TZ="UTC", LANG="C.UTF-8", PATH=os.defpath,
               LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))
    result = subprocess.run([binary, *args], env=env, cwd=home, capture_output=True, timeout=15)
    if result.returncode:
        raise SystemExit(f"Failed isolated {args[0]} invocation (exit {result.returncode})")
    return json.loads(result.stdout)


def values(binary, home):
    rows = invoke(binary, home, "ctl", "config", "list", "--json")["data"]
    return {row["key"]: row["value"] for row in rows}


def cases():
    raw = (FIXTURE / "config/overrides.tsv").read_text(encoding="utf-8")
    yield "all", raw, (FIXTURE / "config/glass.tsv").read_text(encoding="utf-8")
    for i, fields in enumerate(("1", "0,ropt,1,caps", "1,unknown,1,unknown",
                                "1,rcmd,0,summon,extra", "1,rcmd,1,escape",
                                "1,rcmd,1,caps", "9,ropt,2,escape")):
        yield f"hyperkey-{i}", f"# switchblade-overrides v2\nHK\t{fields}\n", ""
    for i in range(16):
        backdrop = ["off", "blur", "tabbed", "auto"][i % 4]
        glass = f"preset\t{i}\nbackdrop\t{backdrop}\n"
        extra = (f"C\t{i % 4}\nAP\t{i % 3}\nM\t{i % 4}\nMB\t{i % 4}\n"
                 f"R\t{i % 5}\nE\t{i % 2}\nWG\t{i * 8}\n")
        yield f"preset-{i}", raw + extra, glass


def collection_round_trip(reference, candidate):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        source = root / "source"
        target = root / "target"
        source.mkdir()
        target.mkdir()
        fixture = root / "example.json"
        fixture.write_text(json.dumps({
            "snippets": [
                {"keyword": ";field", "name": "Field", "text": '{argument name="User"}\n{datetime}'},
                {"name": "Manual", "text": "Literal Ω\t雪 {cursor}"},
            ],
            "quicklinks": [
                {"keyword": "sample", "name": "Example", "url": "https://example.invalid/?q={query}",
                 "openWith": "Browser"},
                {"name": "Manual link", "url": 'https://docs.example.invalid/{argument name="Topic"}'},
            ],
        }), encoding="utf-8")
        applied = invoke(reference, source, "ctl", "import", fixture)["data"]
        if applied["imported"] != 4:
            raise SystemExit("Unexpected reference import count")
        invoke(reference, source, "ctl", "quicklinks", "remove", "gh")
        files = ["config/quicklinks.tsv", "config/snippets.tsv"]
        expected = [(source / file).read_bytes() for file in files]
        invoke(candidate, target, "migrate-profile", source, "--apply")
        if [(target / file).read_bytes() for file in files] != expected:
            raise SystemExit("Migration changed a collection export")
        checks = [("snippets", "list"), ("quicklinks", "list"), ("search", ";field"),
                  ("search", "sample Japan"), ("search", "Manual"), ("search", "gh")]
        for args in checks:
            left = invoke(reference, source, "ctl", *args)
            right = invoke(candidate, target, "ctl", *args)
            if left != right:
                raise SystemExit(f"Migrated collection differs for {args[0]} {args[1]}")
        invoke(candidate, target, "migrate-profile", "--rollback")
        if any((target / file).exists() for file in files):
            raise SystemExit("Rollback left migrated collections in place")
        if [(source / file).read_bytes() for file in files] != expected:
            raise SystemExit("A source collection changed during migration")
        print("Both imported collections matched byte-for-byte and across six control requests")


def main(reference, candidate):
    collection_round_trip(reference, candidate)
    count = 0
    expected = json.loads((FIXTURE / "expected.json").read_text(encoding="utf-8"))
    for name, overrides, glass in cases():
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "source"
            target = Path(temp) / "target"
            target.mkdir()
            config = source / "config"
            config.mkdir(parents=True)
            for key, data in [("overrides", overrides), ("glass", glass)]:
                if data:
                    (config / f"{key}.tsv").write_text(data, encoding="utf-8")
            before = values(reference, source)
            if len(before) != 43 or (name == "all" and before != expected):
                raise SystemExit("Unexpected reference version or platform")
            invoke(candidate, target, "migrate-profile", source, "--hotkeys", "--apply")
            after = values(candidate, target)
            changed = sorted(k for k in before.keys() | after.keys() if before.get(k) != after.get(k))
            if changed:
                raise SystemExit(f"{name} differs in {', '.join(changed)}")
            invoke(candidate, target, "migrate-profile", "--rollback")
            count += 1
    print(f"All {count} synthetic migrations matched 43 reference settings each")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("Expected REFERENCE and SILEX binaries")
    main(*(Path(path).resolve() for path in sys.argv[1:]))
