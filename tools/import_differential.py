"""Compare isolated, synthetic control imports with Switchblade v0.1.3."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def examples():
    yield "mixed.json", {
        "snippets": [{"keyword": ";fresh", "name": "Fresh", "text": "New {date}"}],
        "quicklinks": [{"keyword": "tools", "name": "Docs", "link": "https://example.invalid/?q={Query}"}],
    }, []
    yield "raycast.json", [
        {"keyword": ";start", "name": "Start", "text": '{date format="yyyy-MM-dd"} {time} {cursor} {clipboard}'},
        {"name": "Manual", "text": "No keyword"},
        {"name": "Unsupported", "text": "{unknown}"},
    ], ["--format=raycast"]
    yield "templates.json", [
        {"name": "Fresh", "keyword": ";fields", "text": '{datetime} {argument name="subject"}'},
    ], []
    yield "alfred.json", {"alfredsnippet": {"keyword": ";alf", "name": "Greeting", "snippet": "Hi {cursor}"}}, []
    yield "alfred-skip.json", {"alfredsnippet": {"keyword": ";bad", "name": "Bad date", "snippet": "{date:yyyy-MM-dd}"}}, []
    yield "tiny.json", [
        {"name": "First", "url": "https://example.invalid/?q={query}"},
        {"name": "Second", "url": "https://example.invalid/about"},
        {"keyword": "info", "title": "Info", "link": "https://sample.invalid/", "openWith": "Browser"},
    ], []
    yield "plain.csv", "keyword,text\n;xy,Hello\n;xy,Conflict\n;sig,Overlap\n", []
    yield "sample.tsv", "keyword\tname\tcontent\n;foo\tGreeting\tHello\n", []
    yield "macos.json", {"NSUserReplacementItems": [
        {"replace": "hi", "with": "Hello"}, {"replace": "hey", "with": "There", "on": False}
    ]}, []
    yield "dictionary.json", {"NSUserDictionaryReplacementItems": [{"shortcut": "sig", "phrase": "See you"}]}, []
    yield "base.yml", 'matches:\n  - trigger: ":hi"\n    replace: "Hello $|$"\n', []
    yield "vars.yaml", 'matches:\n  - trigger: ":hi"\n    replace: "Hello"\n  - trigger: ":no"\n    replace: "{{custom}}"\n', []
    yield "xml.plist", ('<?xml version="1.0"?><plist version="1.0"><array><dict>'
                        '<key>replace</key><string>;legacy</string><key>with</key>'
                        '<string>Snow &amp; 雪</string></dict></array></plist>'), []
    yield "group.textexpander", ('<?xml version="1.0"?><plist version="1.0"><dict>'
                                 '<key>snippetPlists</key><array><dict>'
                                 '<key>label</key><string>Thanks</string>'
                                 '<key>abbreviation</key><string>;ty</string>'
                                 '<key>plainText</key><string>Thank you %|</string>'
                                 '</dict></array></dict></plist>'), []

    yield "arguments.json", [
        {"name": "Up", "keyword": "up", "url": "https://example.invalid/?q={QUERY}"},
        {"name": "Anon", "keyword": "anon", "url": "https://example.invalid/?s={argument}&q={Query}"},
        {"name": "Repeat", "keyword": "repeat",
         "url": 'https://example.invalid/?q={argument name="Term"}&again={argument name="term"}'},
        {"name": "Encoding", "keyword": "enc",
         "url": 'https://example.invalid/?q={argument name="Term" percent-encoded="true"}'},
        {"name": "Multi", "keyword": "ml",
         "url": 'https://example.invalid/{argument name="Owner" percent-encoded="true"}/'
                '{argument percentEncoded=true name="Repo" default="src"}?q={query}'},
        {"name": "Host", "keyword": "host",
         "url": 'https://{argument name="owner"}.example.invalid/{argument name="owner"}'},
    ], []
    yield "code.json", [
        {"name": "Literal", "text": 'fn greet() { return 3; } const {a, b} = x; {"k": 1}; {} {if flag}'},
        {"name": "Text", "text": '{date format="yyyy-MM-dd" offset="+1d"} {cursor} {selection}'},
    ], []
    yield "invalid-urls.json", [
        {"name": "Local", "keyword": "bad", "url": "file:///unsupported"},
        {"name": "No host", "url": "http:///"},
        {"name": "Spaces", "url": "https://example.invalid/a b"},
        {"name": "Valid", "keyword": "valid", "url": "https://example.invalid"},
    ], []
    yield "fields.json", [
        {"name": "Overflow", "text": '{argument name="a"} {argument name="b"} {argument name="c"} {argument name="d"}'},
        {"name": "Invalid date", "text": '{date format="w"}'},
        {"name": "Padded", "keyword": " hi ", "text": "test"},
        {"name": "Nbsp", "keyword": "\u00a0hi", "text": "test"},
    ], []
    yield "typed.json", [
        {"text": "No title", "keyword": ";test"}, {"name": "Valid", "text": "Hi"},
        {"name": "Both", "text": "Sample", "url": "https://example.invalid/"},
        {"name": "Bad type", "text": 23},
    ], []
    yield "wrapper.json", {
        "snippets": [{"name": "Wrong", "url": "https://sample.invalid/"}, {"name": "Valid", "content": "Yes"}],
        "quicklinks": [{"name": "Wrong", "text": "Hello"}],
    }, []
    yield "numeric.json", {"NSUserReplacementItems": [
        {"shortcut": "abc", "phrase": "Text", "on": 0.0},
        {"shortcut": "def", "phrase": "More", "on": 1.0},
    ]}, []

    yield "unsupported.yaml", ('matches:\n  - trigger: ":skip"\n    replace: "Text"\n'
                               '    vars:\n      - name: output\n        type: shell\n'
                               '  - trigger: ":frm"\n    form: "Name"\n'
                               '  - trigger: ":html"\n    html: "Formatted"\n'
                               '  - regex: "example"\n    replace: "Done"\n'), []
    yield "unsupported.textexpander", (
        '<plist><dict><key>snippetsTE2</key><array>'
        '<dict><key>label</key><string>Skip</string><key>abbreviation</key><string>;skip</string>'
        '<key>plainText</key><string>Hello</string><key>snippetType</key><integer>2</integer></dict>'
        '<dict><key>label</key><string>Input</string><key>plainText</key>'
        '<string>%filltext:name=Example%</string></dict></array></dict></plist>'
    ), []
    yield "missing.csv", ('keyword,name,text,url\n;hi,Hello,Hey,\n;bad,Both,Hi,https://example.invalid\n'
                          ';short,Short,Yes\n;empty,Empty,,\n'), []
    yield "aliases.json", [
        {"name": "Link", "keyword": "test", "alias": "unused", "url": "https://example.invalid/"},
        {"name": "Message", "keyword": ";m", "text": "Text", "content": "Body"},
        {"name": "Nickname", "alias": "alt", "text": "Template"},
    ], []
    yield "long.json", [
        {"name": "Long", "keyword": "x" * 34, "text": "Valid"},
        {"name": "With spaces", "keyword": "a b", "text": "Valid"},
    ], []
    yield "triggers.json", [
        {"name": f"Message {i}", "keyword": f";trigger{i}", "text": f"Entry {i}"}
        for i in range(513)
    ], []
    yield "options.json", [
        {"name": "Encoding", "url": 'https://example.invalid/?q={argument name="Topic" percent-encoded="false"}'},
        {"name": "Literal", "url": 'https://example.invalid/?q={argument name="who" | raw}'},
        {"name": "Missing field", "url": 'https://example.invalid/?q={argument name=""}'},
        {"name": "Context", "url": "https://example.invalid/{clipboard}"},
    ], []
    yield "collisions.json", [
        {"name": f"Documentation {i}", "url": f"https://example.invalid/doc/{i}"}
        for i in range(115)
    ], []


def rejected_exports():
    yield "missing.csv", b"one"
    yield "broken.csv", b'a,"b'
    yield "unquoted.csv", b'a,b"c'
    yield "trailing.csv", b'a,"b"c'
    yield "indent.yaml", b"matches:\n\t- trigger: example"
    yield "missing.yaml", b"global: example"
    yield "scalar.yml", b"matches: example"
    yield "empty.textexpander", b"<plist><dict></dict></plist>"
    yield "binary.plist", b"bplist00\0"
    yield "binary.tsv", b"a\0b"
    yield "empty.json", b""
    yield "malformed.json", b"{"


def workflow(binary, root, source, flags, *, reject=False):
    root.mkdir()
    env = dict(HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root,
               XDG_DATA_DIRS=root, XDG_DATA_HOME=root, XDG_CONFIG_HOME=root / ".config",
               TZ="UTC", LANG="C.UTF-8", PATH=os.defpath,
               LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))

    def call(*args):
        result = subprocess.run([binary, "ctl", *args], env=env, cwd=root,
                                capture_output=True, timeout=30)
        if reject:
            if result.returncode != 1 or json.loads(result.stdout)["ok"] is not False:
                raise SystemExit(f"Expected rejection of {source.name}")
            return json.loads(result.stdout)["error"]
        if result.returncode:
            raise SystemExit(f"Import fixture {source.name} failed during {args[0]}")
        return json.loads(result.stdout)["data"]

    preview = call("import", "--dry-run", source, *flags)
    if reject:
        applied = call("import", source, *flags)
        if applied != preview:
            raise SystemExit(f"Rejection changed during {source.name}")
    if any((root / "config" / name).exists() for name in ("snippets.tsv", "quicklinks.tsv")):
        raise SystemExit("A preview or rejected import wrote a collection")
    if reject:
        return [preview, applied]
    applied = call("import", source, *flags)
    if applied != dict(preview, dry_run=False):
        raise SystemExit(f"Preview changed during {source.name}")
    return [preview, applied, call("snippets", "list"), call("quicklinks", "list"),
            call("import", source, "--dry-run", *flags)]


def main(reference, candidate):
    count = 0
    for name, data, flags in examples():
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / name
            source.write_text(data if isinstance(data, str) else json.dumps(data), encoding="utf-8")
            expected = workflow(reference, root / "reference", source, flags)
            actual = workflow(candidate, root / "candidate", source, flags)
            changed = [i for i, (a, b) in enumerate(zip(expected, actual, strict=True)) if a != b]
            if changed:
                raise SystemExit(f"Import fixture {name} differs in steps {changed}")
            count += len(expected)
    print(f"All {count} control import steps matched using disposable exports")
    count = 0
    for name, data in rejected_exports():
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / name
            source.write_bytes(data)
            expected = workflow(reference, root / "reference", source, [], reject=True)
            actual = workflow(candidate, root / "candidate", source, [], reject=True)
            if actual != expected:
                raise SystemExit(f"Rejection of {name} differs")
            count += len(expected)
    print(f"All {count} rejected import steps matched without writing collections")


if __name__ == "__main__":
    main(*(Path(path).resolve() for path in sys.argv[1:]))
