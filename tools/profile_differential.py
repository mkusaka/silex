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
    for i, glass in enumerate((
        "preset\t999\nbackdrop\tinvalid\n",
        "preset\t010\nbackdrop\t MiCa \n",
        "preset\t+11\nbackdrop\tOFF\n",
        "preset\t10\r\nbackdrop\tblur\r\n",
        "preset\tsolid\nbackdrop\ttabbed\n",
        "preset\t 10 \nbackdrop\tACRYLIC\n",
        "preset\t18446744073709551616\nbackdrop\tNONE\n",
        "preset\t2\npreset\t10\textra\nbackdrop\toff\nbackdrop\t\n",
        "preset\t11\npreset\t\nbackdrop\tMiCa\nbackdrop\tBlur\n",
        "preset\t-1\nbackdrop\tunknown\n",
        "preset\t00012\nbackdrop\t\n",
        "broken\nfill_r\t100\nbackdrop\tmica\textra\n",
    )):
        yield f"glass-fields-{i}", "", glass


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


def shortcut_round_trip(reference, candidate):
    # Only exercise offline configuration and migration. Never start a desktop.
    chords = [
        "Ctrl+Alt+K", "alt+ctrl+k", "Ctrl+Alt+enter", "ctrl+opt+return",
        "Alt+left", "Opt+right", "Ctrl+up", "meta+down", "opt+home", "ctrl+end",
        "cmd+pgup", "Ctrl+PgDn", "ctrl+shift+del", "cmd+backspace",
        "f13", "F01", "shift+f20", "hyper+e", "hyper+shift+k",
        "ctrl+;", "ctrl+\\", "ctrl+,", "opt+shift+/", "auto",
    ]
    with tempfile.TemporaryDirectory() as temp:
        source, direct, target = (Path(temp) / key for key in ("source", "direct", "target"))
        for home in (source, direct, target):
            home.mkdir()
        migrated = 0
        for i, spec in enumerate(chords):
            args = ("ctl", "config", "set", "summon_hotkey", spec)
            expected = invoke(reference, source, *args)
            if invoke(candidate, direct, *args) != expected:
                raise SystemExit(f"Shortcut assignment {i} differs")
            if spec != "auto":
                previous = (source / "config/overrides.tsv").read_bytes()
                report = invoke(candidate, target, "migrate-profile", source, "--hotkeys", "--apply")
                if not report["hotkeys"]["summon"] or report["hotkeys"]["conflicts"]:
                    raise SystemExit(f"Missing migrated shortcut at step {i}")
                get = ("ctl", "config", "get", "summon_hotkey")
                if invoke(candidate, target, *get) != invoke(reference, source, *get):
                    raise SystemExit(f"Shortcut migration {i} differs")
                invoke(candidate, target, "migrate-profile", "--rollback")
                if (source / "config/overrides.tsv").read_bytes() != previous:
                    raise SystemExit("A source shortcut changed during migration")
                if (target / "config/control-settings.json").exists():
                    raise SystemExit("Rollback retained the imported shortcut")
                migrated += 1
        print(f"All {len(chords)} shortcut assignments and {migrated} migration rollbacks matched")
        hardware = [
            (8, 123, "Ctrl+Left"), (4, 116, "Alt+PageUp"), (0, 105, "F13"),
            (2, 122, "Shift+F1"), (13, 40, "Ctrl+Alt+Super+K"),
            (8, 42, "Ctrl+\\"), (8, 41, "Ctrl+;"),
        ]
        items = target / "config/item-hotkeys.json"
        get = ("ctl", "config", "get", "summon_hotkey")
        for i, (mods, code, _) in enumerate(hardware):
            alt_mods, alt_code, expected = hardware[(i + 1) % len(hardware)]
            raw = (f"# switchblade-overrides v2\nK\tcustom\t{mods}\t{code}\n"
                   f"H\tcmd:emoji\t{alt_mods}\t{alt_code}\tfixture-label\n")
            (source / "config/overrides.tsv").write_text(raw, encoding="utf-8")
            report = invoke(candidate, target, "migrate-profile", source, "--hotkeys", "--apply")
            if "fixture-label" in json.dumps(report) or report["hotkeys"]["items"] != 1:
                raise SystemExit(f"Unexpected shortcut report at hardware step {i}")
            if invoke(candidate, target, *get) != invoke(reference, source, *get):
                raise SystemExit(f"Numeric shortcut mismatch at step {i}")
            if json.loads(items.read_text(encoding="utf-8")) != {"command:emoji": expected}:
                raise SystemExit(f"Item binding mismatch at step {i}")
            invoke(candidate, target, "migrate-profile", "--rollback")
            if items.exists():
                raise SystemExit("Rollback retained imported item bindings")
        print(f"All {len(hardware)} hardware shortcut pairs passed with rollback")


def legacy_round_trip(reference, candidate):
    inputs = [
        "C\t2\nFS\t1\n",
        "  # settings\r\n\r\n # switchblade-overrides v1 \r\nC\t1\r\nFS\t0\r\n",
        "C\t1\n# switchblade-overrides v1\nC\t2\n# switchblade-overrides v2\nC\t3\n",
    ]
    for index, prefix in enumerate(inputs):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "source"
            target = Path(temp) / "target"
            target.mkdir()
            original = source / "config/overrides.tsv"
            original.parent.mkdir(parents=True)
            raw = prefix + "A\tfind\tcmd:clipboard\nA\tFIND\tcmd:emoji\nX\tcmd:calc_history\n"
            original.write_bytes(raw.encode())
            before = values(reference, source)
            invoke(candidate, target, "migrate-profile", source, "--apply")
            if values(candidate, target) != before:
                raise SystemExit(f"Legacy settings mismatch at step {index}")
            saved = invoke(candidate, target, "settings", "show")
            if saved["aliases"] != {"command:emoji": "find"} or saved["hidden"] != ["command:history"]:
                raise SystemExit(f"Legacy item mismatch at step {index}")
            invoke(candidate, target, "migrate-profile", "--rollback")
            if original.read_bytes() != raw.encode() or (target / "config/overrides.tsv").exists():
                raise SystemExit(f"Legacy rollback mismatch at step {index}")
    print(f"All {len(inputs)} legacy profiles matched with rollback")


def scalar_cases():
    for number, scale, code, icon in [
        ("99", "tiny", "XTS", "velvet-blood-blood"),
        ("unknown", "default", "xxx", "velvet"),
        ("+2", " XLARGE ", " jpy ", "velvet-blood"),
        ("-1", "", "us", "blood"),
        ("18446744073709551616", "small", "ZZZ", "vamp"),
        (" 2 ", "large", "123", "metal"),
        ("2\t9", "small\t9", "jpy\t9", "velvet\t9"),
        ("", "small\\tmore", "gbp\\tmore", "VELVET"),
    ]:
        rows = [f"{tag}\t{number}\n" for tag in ("C", "AP", "R", "M", "MB", "E", "WG")]
        rows.append("XE\tcustom\nXE\text:\nXE\t ext:ignored\nXE\text:example/view\textra\n")
        yield "# switchblade-overrides v2\n" + "".join(rows) + f"Z\t{scale}\nDC\t{code}\nN\t{icon}\n"


def scalar_round_trip(reference, candidate):
    for index, raw in enumerate(scalar_cases(), 1):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "source"
            target = Path(temp) / "target"
            target.mkdir()
            original = source / "config/overrides.tsv"
            original.parent.mkdir(parents=True)
            original.write_bytes(raw.encode())
            expected = values(reference, source)
            invoke(candidate, target, "migrate-profile", source, "--apply")
            actual = values(candidate, target)
            changed = sorted(key for key in expected if actual.get(key) != expected[key])
            if changed:
                raise SystemExit(f"Scalar profile {index} differs in {', '.join(changed)}")
            invoke(candidate, target, "migrate-profile", "--rollback")
            if original.read_bytes() != raw.encode() or (target / "config/control-settings.json").exists():
                raise SystemExit(f"Scalar rollback mismatch at step {index}")
    print(f"All {index} scalar profiles matched with rollback")


def main(reference, candidate):
    scalar_round_trip(reference, candidate)
    legacy_round_trip(reference, candidate)
    shortcut_round_trip(reference, candidate)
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
                    (config / f"{key}.tsv").write_bytes(data.encode("utf-8"))
            before = values(reference, source)
            if len(before) != 43 or (name == "all" and before != expected):
                raise SystemExit("Unexpected reference version or platform")
            invoke(candidate, target, "migrate-profile", source, "--hotkeys", "--apply")
            after = values(candidate, target)
            changed = sorted(k for k in before.keys() | after.keys() if before.get(k) != after.get(k))
            if changed:
                raise SystemExit(f"{name} differs in {', '.join(changed)}")
            saved = target / "config/glass.tsv"
            if glass and saved.read_bytes() != glass.encode("utf-8"):
                raise SystemExit(f"{name} modified the original glass fields")
            invoke(candidate, target, "migrate-profile", "--rollback")
            if saved.exists():
                raise SystemExit(f"{name} left a glass file after rollback")
            count += 1
    print(f"All {count} synthetic migrations matched 43 reference settings each")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("Expected REFERENCE and SILEX binaries")
    main(*(Path(path).resolve() for path in sys.argv[1:]))
