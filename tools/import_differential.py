"""Compare isolated, synthetic control imports with Switchblade v0.1.3."""
import io
import json
import os
import plistlib
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile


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
    entries = [
        {"alfredsnippet": {"keyword": ";hi", "name": "Greeting", "snippet": "Hi {cursor}"}},
        {"alfredsnippet": {"keyword": ";bye", "name": "Farewell", "snippet": "Bye"}},
    ]
    archive = io.BytesIO()
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
        for index, value in enumerate(entries):
            bundle.writestr(f"{index}.json", json.dumps(value))
    yield "bundle.alfredsnippets", archive.getvalue(), []
    lines = entries + [{"keyword": "docs", "name": "Docs", "url": "https://example.invalid/"}]
    yield "stream.txt", "ALFRED\n" + "\n".join(map(json.dumps, lines)), []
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
    yield "xml.plist", ('<?xml version="1.0"?><!-- export -->'
                        "<plist version='1.0'><array><!-- entry --><dict>"
                        '<key>on</key><integer>1</integer><key>metadata</key><real>0.5</real>'
                        '<key>replace</key><string>;legacy</string><key>with</key>'
                        '<string>Snow &amp; 雪</string></dict></array></plist><!-- end -->'), []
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
        {"name": "Unicode boundary", "keyword": "🙂" * 32, "text": "Boundary"},
        {"name": "Above boundary", "keyword": "🙂" * 32 + "x", "text": "Oversized"},
        {"name": "Dash", "keyword": "-note", "text": "Notes"},
        {"name": "No-break", "keyword": "a\u00a0b", "text": "Space"},
        {"name": "Tab", "keyword": "a\tb", "text": "Tab"},
        {"name": "Comment", "keyword": "#note", "text": "Comment"},
        {"name": "#Manual", "text": "Invisible comment"},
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
    yield "flag.plist", (b"<plist><array><dict><key>shortcut</key><string>;test</string>"
                         b"<key>phrase</key><string>Disabled</string>"
                         b"<key>on</key><integer>2</integer></dict></array></plist>")
    yield "binary.plist", b"bplist00\0"
    yield "binary.tsv", b"a\0b"
    yield "broken.alfredsnippets", b"{}"
    yield "truncated.zip", b"PK\x05\x06"
    yield "oversized.json", b" " * (1024 * 1024 + 1)
    yield "encoding.json", b"\xff"
    yield "empty.json", b""
    yield "malformed.json", b"{"


def format_probes():
    """Small synthetic payloads for decoder selection, limits and diagnostics."""
    snippet = [{"keyword": "smoke", "text": "Local"}]
    replacement = [{"shortcut": "smoke", "phrase": "Local"}]
    group = {"snippetsTE2": [{"abbreviation": "snip", "plainText": "Local"}]}
    bom = b"\xef\xbb\xbf"
    for suffix, payload in (
        ("plist", plistlib.dumps(replacement, fmt=plistlib.FMT_BINARY)),
        ("textexpander", plistlib.dumps(group, fmt=plistlib.FMT_BINARY)),
        ("txt", b"bplist00abc"),
        ("plist", b"  bplist00abc"),
        ("txt", bom + b"bplist00abc"),
        ("plist", plistlib.dumps(replacement)),
        ("txt", bom + plistlib.dumps(replacement)),
        ("plist", "not xml"),
        ("plist", "{}"),
        ("plist", json.dumps(snippet)),
        ("plist", json.dumps(replacement)),
        ("plist", "[]"),
        ("plist", "keyword,text\nx,ok"),
        ("plist", "<plist><array></array></plist>"),
        ("plist", "<plist><dict><key>a</key><string>Hello</string></dict></plist>"),
        ("plist", "<array></array>"),
        ("plist", "<plist><array><dict></dict></array></plist>"),
        ("textexpander", "xx"),
        ("json", bom + json.dumps(snippet).encode()),
        ("json", json.dumps(snippet * 2001)),
        ("json", json.dumps(replacement * 2001)),
        ("json", json.dumps(snippet * 513)),
        ("json", "{}"),
        ("json", "[]"),
        ("json", '"test"'),
        ("json", "null"),
        ("json", json.dumps(snippet[0])),
        ("json", '{"snippets":"oops"}'),
        ("json", '{"unrelated":[{}]}'),
        ("json", '[{"replace":"foo","with":"bar"}]'),
        ("json", '[{"shortcut":"sig","phrase":"OK","on":false}]'),
        ("data", '\ufeffmatches:\n  - trigger: hello\n    replace: world\n'),
        ("yaml", "matches: []\n"),
        ("yaml", "matches:\n- trigger: a\n  replace: okay\n"),
        ("yaml", "matches:\n  - trigger: a\n    replace: >-\n      first\n      second\n"),
        ("yaml", 'matches:\n  - trigger: a\n    replace: "a # note"\n'),
        ("yaml", "matches:\n  - trigger: a\n    replace: 1\n"),
        ("csv", "keyword,text\n"),
        ("csv", "keyword,text\na,foo,extra"),
        ("csv", "keyword,keyword,text\na,b,c"),
        ("csv", "\n"),
        ("csv", "a,b,c"),
        ("csv", "\n,\n"),
        ("csv", "keyword,text\n\n , \n;hello,world"),
        ("csv", 'keyword,text\n A,"quoted"  \n'),
        ("csv", "trigger,replace\na,ok"),
        ("csv", "name,url\nExample,https://example.invalid/"),
        ("csv", "shortcut,phrase\na,ok"),
        ("tsv", "keyword,text\nx,hello"),
        ("csv", "keyword\ttext\nx\thello"),
        ("txt", "x,hello"),
        ("txt", "keyword,text\nx,hello"),
        ("txt", 'keyword,text\nx,"hello'),
        ("json", "[{}]"),
        ("csv", "keyword,text\n" + "a,b\n" * 2001),
        ("csv", "key,template\na,ok"),
        ("json", "[" * 65 + "]" * 65),
    ):
        yield suffix, payload, []
    for size in (1 << 20, (1 << 20) + 1, 8 << 20, (8 << 20) + 1):
        yield "json", b"[]".ljust(size), []
    for depth in (16, 17):
        yield "json", "[" * depth + "]" * depth, []
    for columns in (64, 65):
        yield "csv", "keyword,text" + ",extra" * (columns - 2) + "\nitem,Local", []
    yield "csv", "keyword,text\n" + "a,b\n" * 2000, []
    yield "json", json.dumps(snippet * 2000), []
    for fmt in ("json", "raycast", "csv", "te", "alfred", "macos", "plist", "yaml"):
        yield "dat", json.dumps(snippet), ["--format", fmt]
    excess = {str(i): str(i) for i in range(64)}
    yield "json", json.dumps(dict(NSUserReplacementItems=replacement, **excess)), []
    yield "json", json.dumps([dict(replacement[0], **excess)]), []
    yield "json", json.dumps(replacement), ["--format=raycast"]
    yield "json", json.dumps(snippet), ["--dry-run"]
    yield "json", json.dumps(snippet), ["--format=csv", "--format=json"]


def compare_formats(reference, candidate):
    def preview(binary, home, source, flags):
        proc = subprocess.run([binary, "ctl", "import", source, "--dry-run", *flags],
                              env=environment(home), cwd=home, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=30)
        try:
            result = json.loads(proc.stdout)
        except ValueError:
            raise SystemExit(f"Invalid format probe reply for {source.name}") from None
        if (not isinstance(result, dict) or proc.returncode not in (0, 1)
                or result.get("ok") is not (proc.returncode == 0)):
            raise SystemExit(f"Invalid format probe status for {source.name}")
        if proc.returncode == 0 and result["data"].get("dry_run") is not True:
            raise SystemExit(f"Missing dry-run result for {source.name}")
        if any((home / "config" / file).exists() for file in ("quicklinks.tsv", "snippets.tsv")):
            raise SystemExit(f"Format probe wrote a collection for {source.name}")
        return result

    for index, (suffix, data, flags) in enumerate(format_probes(), 1):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / f"probe-{index}.{suffix}"
            payload = data.encode("utf-8") if isinstance(data, str) else data
            source.write_bytes(payload)
            expected = preview(reference, root / "reference", source, flags)
            actual = preview(candidate, root / "candidate", source, flags)
            if actual != expected or source.read_bytes() != payload:
                raise SystemExit(f"Format probe mismatch for {source.name}")
    print(f"All {index} import format and limit probes matched without writing collections")



def environment(root):
    root.mkdir()
    return dict(HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root,
                XDG_DATA_DIRS=root, XDG_DATA_HOME=root, XDG_CONFIG_HOME=root / ".config",
                TZ="UTC", LANG="C.UTF-8", PATH=os.defpath,
                LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))


def workflow(binary, root, source, flags, *, reject=False):
    env = environment(root)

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


def edit_saved_import(binary, root, source, long_trigger):
    env = environment(root)
    update = dict(keyword="docs", orig_keyword="docs", url="https://example.invalid/new/{query}")
    renamed = dict(update, keyword="handbook")
    cleared = dict(renamed, orig_keyword="handbook", name="", symbol="", app="")
    calls = [
        ("quicklinks_add", update),
        ("quicklinks_list", {}),
        ("quicklinks_add", renamed),
        ("quicklinks_list", {}),
        ("quicklinks_add", cleared),
        ("quicklinks_list", {}),
        ("quicklinks_remove", {"keyword": "HANDBOOK"}),
        ("snippets_remove", {"keyword": long_trigger}),
        ("snippets_add", {"name": "Edited", "content": "Hello {date}", "keyword": "-" + "🙂" * 17}),
    ]

    def ctl(*args):
        output = subprocess.run([binary, "ctl", *args], env=env, cwd=root,
                                capture_output=True, timeout=30)
        if output.returncode:
            raise SystemExit(f"Post-import command {args[0]} failed")
        return json.loads(output.stdout)

    steps = [ctl("import", source)]
    requests = [dict(jsonrpc="2.0", id=i, method="tools/call",
                     params=dict(name="switchblade_" + name, arguments=args))
                for i, (name, args) in enumerate(calls)]
    stream = "".join(json.dumps(item) + "\n" for item in requests)
    result = subprocess.run([binary, "mcp"], input=stream, text=True, capture_output=True,
                            env=env, cwd=root, timeout=30, check=True)
    for i, line in enumerate(result.stdout.splitlines()):
        reply = json.loads(line)
        if reply["id"] != i or reply["result"]["isError"]:
            raise SystemExit(f"Post-import edit failed in step {i}")
        steps.append(json.loads(reply["result"]["content"][0]["text"]))
    if len(steps) != 1 + len(calls):
        raise SystemExit("Missing post-import edit reply")
    return steps + [ctl("quicklinks", "list"), ctl("snippets", "list"), ctl("import", source, "--dry-run")]


def compare_edits(reference, candidate):
    long_trigger = ";" + "long" * 12
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        source = root / "edits.json"
        source.write_text(json.dumps([
            {"keyword": "docs", "name": "Docs", "url": "https://example.invalid/{query}",
             "openWith": "Browser"},
            {"keyword": "more", "name": "More", "url": "https://example.invalid/more"},
            {"keyword": long_trigger, "name": "Long", "text": "A long trigger"},
        ]), encoding="utf-8")
        expected = edit_saved_import(reference, root / "reference", source, long_trigger)
        actual = edit_saved_import(candidate, root / "candidate", source, long_trigger)
        for i, (left, right) in enumerate(zip(expected, actual, strict=True)):
            if left != right:
                raise SystemExit(f"Post-import edit differs at step {i}")
        print(f"All {len(expected)} post-import steps matched across CLI and MCP")


def compare_keywords(reference, candidate):
    cases = [
        ("search", "döcs test"), ("search", "DÖCS"), ("search", ";édition"),
        ("snippets", "add", ";édition", "Duplicate", "Rejected"),
        ("quicklinks", "add", "döcs", "https://example.invalid/duplicate"),
        ("snippets", "list"), ("quicklinks", "list"),
        ("snippets", "remove", ";ÉDITION"), ("quicklinks", "remove", "döCS"),
        ("snippets", "list"), ("quicklinks", "list"),
    ]
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        source = root / "keywords.json"
        source.write_text(json.dumps([
            {"name": "Example", "keyword": "DÖcs", "url": "https://example.invalid/?q={query}"},
            {"name": "Title", "keyword": ";Édition", "text": "Example"},
        ]), encoding="utf-8")

        def run(binary, home):
            env = environment(home)
            results = []
            for args in [("import", source), *cases]:
                command = subprocess.run([binary, "ctl", *args], cwd=home, env=env,
                                         capture_output=True, timeout=30)
                results.append((command.returncode, json.loads(command.stdout)))
            return results

        expected = run(reference, root / "reference")
        actual = run(candidate, root / "candidate")
        for i, (left, right) in enumerate(zip(expected, actual, strict=True)):
            if left != right:
                raise SystemExit(f"Unicode keyword mismatch at step {i}")
        print(f"All {len(expected)} Unicode keyword steps matched")


def main(reference, candidate):
    compare_formats(reference, candidate)
    count = 0
    for name, data, flags in examples():
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / name
            if isinstance(data, bytes):
                source.write_bytes(data)
            else:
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
    compare_edits(reference, candidate)
    compare_keywords(reference, candidate)


if __name__ == "__main__":
    main(*(Path(path).resolve() for path in sys.argv[1:]))
