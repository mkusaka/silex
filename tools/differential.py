"""Compare full control rows using isolated, synthetic queries only."""
import json, os, re, subprocess, sys, tempfile
from pathlib import Path

queries = ["20% off 150", "72 F to C", "3pm pst in est", "oklch(55% 0.186 23)", "#fff", "5 km to m", "1+2"]
queries += ["2025-02-01T19:11:47.567Z", "2025-02-01T19:11:47-05:00",
            "2025-02-01T19:11:47+09", "2025-02-01 19:11",
            "2025-02-01t19:11:47.456700z", "1970-01-01T00:00:00.123456789Z"]
queries += ["0 */4 * * *", "15 9 * * 6,0", "0,30 9 * * 1,3", "0 1 2 3 4",
            "*/60 * * * *", "0 1-5/2 * * *", "0 0 *,2 * *", "0 9 */2 * 1"]
queries += ["*/15 * * * *", "0 9 * * 1-5", "0 0 * * 0", "0 0 29 2 *", "0 0 1 * *",
            "b64 hello", "url hello world", "url encode hello world", "url decode hello%20there",
            "uppercase hello", "192.0.2.12/24", "192.0.2.2/32", '{"b": 2, "a": 1}',
            "https://example.org/?q=ab&utm_source=t", "zzzzNO_MATCH"]
queries += [
    "1/0",
    "0/0",
    "sqrt(-1)",
    "2^3^2",
    "1 +",
    "2+2*5",
    "sqrt(81)",
    "99999999999+1",
    "cos(0)",
    "2(3+4)",
    "log(100)",
    "1/3",
    "15% of 45",
    "12% off 89",
    "10 kg in lbs",
    "50 mi to km",
    "0 K to C",
    "20 C to F",
    "-40 F in C",
    "3 ft to cm",
    "1 h to min",
    "32 oz to g",
    "1000 ms to s",
    "999 xyz to kg",
    "2m + 3m",
    "10 MB to KB",
    "3 GiB to MB",
    "#123",
    "#12",
    "#11223344",
    "rgb(255,0,0)",
    "rgb(300,0,0)",
    "hsl(120,100%,50%)",
    "hsv(240,100%,100%)",
    "0xFF",
    "0b1111",
    "bin 10",
    "hex 255",
    "unix 1700000000",
    "1700000000",
    "2025-02-29",
    "2024-02-29",
    "12:30 UTC in JST",
    "13:30 PST to CET",
    "13:75 UTC in JST",
    "utc to jst",
    "b64 decode dGVzdA==",
    "b64 decode !!!",
    "base64 hello",
    "url decode %GG",
    "lowercase HELLO",
    "slug hello world",
    "title case foo bar",
    "word count foo bar",
    "{\"bad\":}",
    "[1,2,3]",
    "10.0.0.1/33",
    "0.0.0.0/0",
    "::1/128",
    "61 * * * *",
    "0 0 31 2 *",
    "* * * * *",
    "*/0 * * * *",
    "* * * * * *",
    "fooZZZ",
    "mono HelloHTTP Test-12日",
    "bold HelloHTTP Test-12日",
    "italic HelloHTTP Test-12日",
    "bold italic HelloHTTP Test-12日",
    "script HelloHTTP Test-12日",
    "bold script HelloHTTP Test-12日",
    "fraktur HelloHTTP Test-12日",
    "double struck HelloHTTP Test-12日",
    "small caps HelloHTTP Test-12日",
    "fullwidth HelloHTTP Test-12日",
    "strike HelloHTTP Test-12日",
    "title HelloHTTP Test-12日",
    "camel HelloHTTP Test-12日",
    "snake HelloHTTP Test-12日",
    "kebab HelloHTTP Test-12日",
    "single line HelloHTTP Test-12日",
    "trim HelloHTTP Test-12日",
    "backticks HelloHTTP Test-12日",
    "reverse HelloHTTP Test-12日",
    "upper HelloHTTP Test-12日",
    "lower HelloHTTP Test-12日",
    "url decode HelloHTTP Test-12日",
    "pretty json {\"a\":1}",
    "clean url https://example.org/?a=1&utm_source=ad",
    "url decode %ff",
    "unurl one+two",
    "title don't STOP-now"
]

# Raw templates, exact keywords, encoded query arguments and fallback order.
queries += [
    ";date", ";standup", ";sig", ";bug", ";meet", ";due", ";DaTe",
    "map", "wiki", "yt", "npm", "mdn", "gh hello", "g a+b", "yt 100%",
    "map Kyoto", "wiki rust", "mdn html", "npm pkg", "rs chrono", "so rust",
    "x news", "gh   世界", "yt Hello {query}", "wiki\ttwo words", "g 20% off 150",
]


def linux_catalog(table, expected):
    source = Path(__file__).resolve().parents[1] / "src/control/offline" / f"{table}.tsv"
    rows = []
    for line in source.read_text(encoding="utf-8").splitlines():
        platforms, key, title, _, keywords = line.split("\t")
        if "l" in platforms:
            rows.append((key, title, keywords.split()))
    if len(rows) != expected or len({r[0] for r in rows}) != expected:
        raise ValueError(f"Unexpected pinned Linux {table} inventory")
    return rows


commands = linux_catalog("commands", 79)
settings = linux_catalog("settings", 33)
# Probe whole titles as well as weak prefixes, typos and cross-category ties.
queries += """
clip clipboard settings pref copy g gh yt rs so x m w window left right bottom
camera monitor ctrl map clipbord emji wekther weathr audio help calculator calendar
menu opt color play system history gif tool editor time code hide restart chat panel
sig todo ;s ;d ;du
""".split()
queries += ["settings search", "switchblade settings", "setting clipboard", "settings clip",
            "settings weather", "file search", "clip hist"]
queries += [title for _, title, _ in commands + settings]
queries += ["settings " + title for _, title, _ in settings]
empty_queries = {"", "!", ":", ":smile", ":smile:", ":80", " :80 ", ":65536", "port 80", "PORT 443"}
queries += sorted(empty_queries) + ["::", "host:1234", "port 65536", ":+1:"]
queries += ["aa", "  clip  ", "use  weather", "port 0", ":+1",
            "clipboard settings", "blue tooth", "calc hist", "aa bb", "usage",
            "日本語", "日本", "Straße", "éé", "Ω", "™", "ß", "á", "😊", "snip", "cal add", "snip ;sig"]
# Compare prefixes and keyword boundaries as well as full display names.
for _, title, keywords in commands + settings:
    queries.extend([title[:3].lower(), title.split()[-1].lower(), keywords[0], keywords[-1]])
random_queries = {"pw", "password", "genpass", "uuid", "guid", "uuid4"}
queries += sorted(random_queries) + ["uuid v4", "PASSWORD", "GUID"]
queries += ["define ephemeral", "SYN Sea Ice", "etym melancholy", "origin café", "thes serendipity", "dict Brief"]
# Probe decimal, negative and zero inputs across unit families.
unit_pairs = ['tb to gb', 'kib to kb', 'lb to kg', 'pt to ml', 'mph to km/h', 'm/s to mph',
 'acre to m2', 'l to gal', 'in to cm', 'mi to ft', 'bar to psi', 'weeks to days',
 'cal to kcal', 'rad to deg', 'kwh to j', 'km2 to acres', 'mm to m', 'k to f',
 'min to sec', 'ton to kg']
queries += [f"{value} {pair}" for value in ("1", "-0.5", "12.125", "0") for pair in unit_pairs]
queries += ['rgb(100% 0% 0%)', 'rgba(17,34,51,0.5)', 'hsl(360 100% 50%)', 'hwb(90 5% 10%)',
 'oklab(0.5 0.1 -0.1)', 'hsl(-60,80%,55%)', 'hsla(30,70%,60%,0.1)', '#0000', '#abcd',
 'rgb(1 2 3 / 40%)', '0xffeedd', 'hsv(315 0.75 0.5)', 'rgba(0,0,0,0)', 'rgb(255 255 255)',
 'hsb(0,100%,100%)', '1e3+2', '4!', '100-10%', '100+5%', 'ln(2)', 'log2(8)', 'abs(-5)',
 'round(3.5)', 'exp(1)', '2pi', 'sin(pi/2)', '-2^2', '2^-2', '5 mod 2', 'min(2,3)',
 'pow(2,3)', '0x10 + 0x20', '1_000+2', '2 ** 3', '5%2', '2^0.5', '1,234+56',
 '10 is what % of 40', '25% on 120', '15% tip on 80', '9 / 0', '1 / 7']
# Compare entire lists, including fallbacks for expressions the reference rejects.
queries += [
    f"{value} {conversion}"
    for value in ("-0.005", "99999.99", "1.23456789", "0.0000001", "9007199254740993")
    for conversion in ("km to mi", "f to c", "kg to lbs", "usd to eur", "rad to deg",
                       "ml to gal", "to hex", "to bin", "to oct", "% of 50")
]
queries += [
    f"{left}{operator}{right}"
    for left, right in (("123.4", "-20%"), ("9007199254740991", "3"), ("0.1", "0.2"),
                        ("10", "(5%)"), ("2", "-2^2"), ("12.125", "5%"), ("0.5", "50%"))
    for operator in ("+", "-", "/", "*", " mod ", "^")
]
queries += [
    f"{function}({argument})"
    for function in ("sin", "cos", "tan", "log", "ln", "sqrt", "round", "exp", "abs")
    for argument in ("1.5", "-1.5", "180", "0", "pi", "0.0000001")
]
queries += [
    "2.5 to decimal", "1/3 in dec", "-0.5 to dec", "9007199254740993  in hex",
    "9,007,199,254,740,993 in hex", "0x20000000000001  in dec",
    "- 0x20_0000_0000_0001 to decimal", "18_446_744_073_709_551_615 in hex",
    "(2^53) to dec", "1,23 in hex", "1,2345 in hex", "0x10000000000000000 to dec",
    "18446744073709551616 to decimal", "2024-1", "2024/01", "2024/1", "2024-02+1",
    "2024-02.5", "2024-13-01", "1000-10%",
    "increase 150 by 10 percent", "decrease 150 by 10 percent", "percent change from 1 to 10 percent",
    "25 is what percent of 200", "25 as a percentage of 200", "percent increase from 80 to 100",
]
# Keep date operands absolute here. Current-week aliases use a frozen clock in Rust.
queries += [prefix + date for prefix in ("week number ", "iso week ", "week of ", "day of the year ")
            for date in ("2021-01-01", "2021-01-04", "2024-02-29", "2025-12-31")]
queries += ["what day will 2024-02-29 be?", "what day was 2000-02-29",
            "day of week for 2024-12-30", "what day of the week is 2024-12-31",
            "is 1900 leap year", "is 2000 a leap year", "leap year 2100", "leap year 2400"]
queries = list(dict.fromkeys(queries))


def environment(root):
    return dict(HOME=root, SILEX_HOME=root, SWITCHBLADE_HOME=root, XDG_DATA_DIRS=root,
                XDG_DATA_HOME=root, XDG_CONFIG_HOME=Path(root)/".config", TZ="UTC",
                LANG="C.UTF-8", PATH=os.defpath,
                LD_LIBRARY_PATH=os.environ.get("LD_LIBRARY_PATH", ""))


def receipts(binary, root, query):
    result = subprocess.run([Path(binary).resolve(), "--explain", query],
                            env=environment(root), cwd=root, capture_output=True,
                            check=True, text=True, timeout=15)
    rows = []
    pattern = (r"  #(\d+) (.+?) +Application +S(\d+) (\w+) +post=(-?\d+) "
               r"\(pri=(-?\d+) hlt=(-?\d+) frc=(-?\d+) lex=(-?\d+) aff=(-?\d+)\) hl=(\d+)")
    for line in (result.stdout + result.stderr).splitlines():
        if not line.startswith("  #") or " Application " not in line:
            continue
        # The reference includes a local path after the score. Silex omits it.
        match = re.fullmatch(pattern + r"(?: \[.*\])?", line)
        if not match:
            raise ValueError(f"Unexpected --explain row for fixture {query}")
        rows.append(match.groups())
    if not rows:
        raise ValueError(f"No --explain receipts for fixture {query}")
    return rows


def explain(binaries, root):
    # Share one read-only catalog between the two runs to preserve scan-order ties.
    apps = root/"applications"
    apps.mkdir(parents=True)
    cases = []
    for stem, icon in (("Asterwood", "Icon=terminal\n"), ("Zephyrplain", "")):
        names = [stem, f"{stem} Ed", f"{stem} Edit", f"{stem} Editor", f"{stem}Editor",
                 f"My {stem} Editor", f"{stem} Studio Pro", f"{stem} Studio",
                 f"{stem} Studio Cloud", f"The {stem} Suite"]
        for i, name in enumerate(names):
            (apps/f"{stem}{i}.desktop").write_text(
                f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{icon}")
        cases.extend([stem.lower(), stem.upper(), stem[:-2], f"{stem} edit",
                      f"{stem}studio", f"{stem} suite", f"{stem} studio pro",
                      stem[:4] + stem[5] + stem[4] + stem[6:], stem[:-1] + "z" + stem[-1]])
    # The first three allow both a swapped prefix and a loose alignment.
    # The last title has a tight alignment, which takes precedence over a swap.
    for i, name in enumerate(("Acbedxxxe", "Acbedxxxxxex", "Acbedxxxxe Studio", "Acbedxe")):
        (apps/f"swap{i}.desktop").write_text(
            f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\n")
    cases.append("acbde")
    # A dotted query disables transpositions, loose matches and edit-distance
    # fallback. Each negative case has its own positive control.
    for i, name in enumerate(("Quartz.Nimbus", "Qaurtz.Nimbus Test", "Quartz.Nimbsu Test",
                              "Quartz.Nimbux Test", "Qz.N Test", "XlphaBrxzoCharlie")):
        (apps/f"intent{i}.desktop").write_text(
            f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\n")
    cases.extend(["quartz.nimb", "qaurtz.nimbus", "quartz.nimbsu", "quartz.nimbux", "qz.n", "xz"])
    errors = checked = 0
    fields = "rank title stratum class post pri hlt frc lex aff hl".split()
    for query in cases:
        left, right = [receipts(b, root, query) for b in binaries]
        checked += len(left)
        if left != right:
            errors += 1
            changed = {k for a, b in zip(left, right)
                       for k, x, y in zip(fields, a, b, strict=True) if x != y}
            print("--explain", query, "counts", len(left), len(right), "changed", sorted(changed))
    print(f"{len(cases)-errors}/{len(cases)} --explain application lists matched ({checked} reference receipts)")
    # Offline control omits installed apps even when --explain finds them.
    name = "ZanzibarQuartz"
    (apps/"fixture.desktop").write_text(
        f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\nIcon=fixture\n")
    offline = []
    for binary in binaries:
        assert len(receipts(binary, root, name)) == 1
        result = rows(binary, root, name)
        assert all(r["kind"] not in ("app", "application") for r in result)
        offline.append(result)
    if offline[0] != offline[1]:
        print("Offline application omission fixture differs")
        errors += 1
    return errors


def rows(binary, root, q):
    Path(root).mkdir(exist_ok=True)
    env = environment(root)
    result = subprocess.check_output([binary, "ctl", "search", q], env=env, timeout=45)
    rows = json.loads(result)["data"]
    if not isinstance(rows, list) or (not rows and q not in empty_queries):
        raise ValueError(f"Unexpected control response for {q!r}")
    if q.lower() in random_queries:
        # Validate the shape without printing, persisting or comparing random values.
        first = rows[0]
        pattern = (r"[ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*_-]{20}"
                   if q.lower() in ("pw", "password", "genpass") else
                   r"[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
        if first["title"] != first["copy_text"] or not re.fullmatch(pattern, first["title"]):
            raise ValueError("Unexpected generated answer shape")
        first["title"] = first["copy_text"] = "<generated>"
    return rows


def ranked_profile(binaries, root):
    """An offline query uses neither personal ranking nor the installed catalog."""
    reference, candidate = (Path(path).resolve() for path in binaries)
    source, target, fresh = root/"reference", root/"candidate", root/"fresh"
    (source/"config").mkdir(parents=True)
    (source/"share").mkdir()
    target.mkdir()
    (source/"config/overrides.tsv").write_text(
        "# switchblade-overrides v2\nP\tcmd:weather\t0\nA\ttestkeys\tcmd:weather\n"
        "X\tcmd:clipboard\nX\tql:gh\nX\tsnip:;sig\nX\tdict:clip\nGM\t1\n")
    (source/"share/usage.tsv").write_text(
        "# switchblade-usage v2\nU\tcmd:widgets\t2000000000\n"
        "A\tweather\tcmd:widgets\t2000000000\nA\tgh\tcmd:window_right_half\t2000000000\n")
    env = environment(target)
    subprocess.run([candidate, "migrate-profile", source, "--history", "--apply"],
                   env=env, cwd=target, capture_output=True, check=True, timeout=15)
    assert "command:widgets" in (target/"share/usage.tsv").read_text()
    cases = ["", "clip", ";sig", "testkeys", "gh", "gif", "weather", "w", "window"]
    errors = 0
    for q in cases:
        baseline = rows(reference, fresh, q)
        if not (baseline == rows(reference, source, q) == rows(candidate, target, q)):
            print("Offline personal ranking differs for", repr(q))
            errors += 1
    # An explicit root sees the imported alias and hidden command. Demo must
    # instead see only its own synthetic catalog and no private profile aliases.
    def keys(flags, query):
        out = subprocess.check_output([candidate, *flags, "ctl", "search", query],
                                      env=env, cwd=target, timeout=15)
        return [r["key"] for r in json.loads(out)["data"]]
    live = ["--root", target]
    assert keys(live, "testkeys")[0] == "command:weather"
    assert "command:clipboard" not in keys(live, "clip")
    assert "command:weather" not in keys(["--demo"], "testkeys")
    assert keys(["--demo"], "clip")[0] == "command:clipboard"
    print(f"{len(cases)-errors}/{len(cases)} offline ranking cases matched with saved profiles")
    return errors


def schemas(binary, root):
    env = environment(root)
    request = {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}
    data = subprocess.check_output([binary, "mcp"], input=json.dumps(request) + "\n",
                                   text=True, env=env, timeout=15)
    tools = json.loads(data)["result"]["tools"]
    result = {tool["name"]: tool["inputSchema"] for tool in tools}
    if len(result) != len(tools) or len(result) != 24:
        raise SystemExit("Expected 24 unique MCP tools")
    return result

def discovery(binary, root):
    root.mkdir(parents=True)
    env = environment(root)

    def call(*args):
        run = subprocess.run([binary, "ctl", *args], env=env, capture_output=True, timeout=15)
        return json.loads(run.stdout)

    manifest = call("commands")["data"]
    sizes = tuple(len(manifest[k]) for k in ("views", "commands", "settings_tabs"))
    if sizes != (19, 79, 9):
        raise ValueError("Unexpected Linux command catalog")
    cases = [
        ("opencode-url",), ("opencode-url", "get"),
        ("opencode-url", "https://example.invalid/service/"),
        ("config", "get", "opencode.url"),
        ("opencode-url", "set", "https://second.invalid/service/"),
        ("opencode-url", "invalid"), ("opencode-url", "get"),
        ("opencode-url", "reset"), ("config", "get", "opencode.url"),
    ]
    return manifest, [call(*args) for args in cases]


def usage_contracts(binary, root):
    root.mkdir(parents=True)
    env = environment(root)
    link = ("quicklinks", "add", "fixture", "https://example.invalid/")
    cases = [
        (), ("help",), ("-h",), ("--help",), ("config", "--help"),
        ("opencode-url", "help"), ("import", "--help"), ("ai-model", "--help"),
        ("snippets", "--help"), ("quicklinks", "--help"),
        ("opencode-url", "set"), ("opencode-url", "reset", "other"),
        ("mode", "--reveal"), ("inspect", "--mode"),
        ("snippets", "add", "fixture"), ("snippets", "remove"), ("quicklinks", "remove"),
        (*link, "--name", "--symbol"), (*link, "--app"), (*link, "--symbol", " "),
        (*link, "--unsupported"), ("import",), ("import", "--format="),
        ("import", "--dry-run"), ("import", "first", "second"),
        ("import", "fixture", "--format", "unknown"), ("import", "--unexpected"),
    ]
    results = []
    for args in cases:
        run = subprocess.run([binary, "ctl", *args], env=env, capture_output=True, timeout=15)
        # Both applications identify themselves in help and error messages.
        # Compare exit status and the separate stdout/stderr contracts.
        results.append((run.returncode, bool(run.stdout), bool(run.stderr)))
    return results


def extension_lifecycle(binary, root):
    root.mkdir(parents=True)
    env = environment(root)
    source = root / "switchblade.toml"
    source.write_text('schema = 1\nslug = "fixture"\ntitle = "Synthetic"\n'
                      '[[commands]]\nname = "check"\ntitle = "Check"\n'
                      'url = "https://example.invalid/"\n', encoding="utf-8")
    module = root / "config/extensions/fixture/switchblade.toml"
    share = root / "share"
    share.mkdir()
    data = [share / f"plugin-{name}.{suffix}" for name in ("fixture", "fixture-next")
            for suffix in ("kv", "log", "secrets")]
    for path in data:
        path.touch()
    cases = [
        ("ext", "new", "BadSlug"),
        ("extensions", "new", "a" * 65),
        ("ext", "new", "--dir", "samples", "generated"),
        ("ext", "new", "generated", "--dir", "samples"),
        ("ext", "install", source.name),
        ("ctl", "extensions", "install", "--yes", source.name),
        ("extensions", "remove", "fixture"),
        ("ext", "install", source.name, "-y"),
        ("ctl", "ext", "remove", "--purge", "fixture"),
        ("ext", "remove", "fixture", "--purge"),
    ]
    results = []
    for args in cases:
        proc = subprocess.run([Path(binary).resolve(), *args], env=env, cwd=root, capture_output=True,
                              stdin=subprocess.DEVNULL, timeout=15)
        results.append((proc.returncode, module.is_file(), tuple(path.exists() for path in data)))
    return results


def extension_validation(binary, root):
    root.mkdir(parents=True)
    env = environment(root)
    base = ('schema = 1\nslug = "fixture"\ntitle = "Synthetic"\nicon = "waveform"\n'
            '[[commands]]\nname = "check"\ntitle = "Check"\nurl = "https://example.invalid/"\n')
    guest = base.split("url =")[0].replace("schema = 1", 'schema = 2\nabi = 1\nwasm = "plugin.wasm"')
    cases = [
        None, "", base, guest,
        base.replace("waveform", "unknown.fixture") + 'icon = "unknown.command"\n',
        base.replace("fixture", "BadSlug"), base.replace("schema = 1", "schema = 3"),
        base.replace("schema = 1", ""), base.split("[[commands]]")[0], base.split("url =")[0],
        base + 'future_field = "demo"\n', base + 'argv = ["test"]\n',
        base.replace('title = "Synthetic"\n', ""), base.replace('title = "Check"\n', ""),
        base.replace('name = "check"\n', ""), base.replace('slug = "fixture"\n', ""),
        base + "[[commands]]\n" + base.split("[[commands]]\n")[1],
    ]
    cases += [
        base + '[capabilities]\nnetwork = true\n',
        base + '[capabilities]\nnetwork = "true"\n',
        base + '[capabilities]\nfuture_field = true\n',
        base + '[capabilities]\nnotify = true\n',
        base + '[budget]\nmemory_mb = 32\n',
        base + '[[commands.arguments]]\nname = "term"\nfuture_field = true\n',
        base + '[[commands.args]]\nname = "term"\noptional = "true"\n',
        guest + '[capabilities]\nnotify = true\n',
        guest + '[capabilities]\nnotify = "true"\n',
        guest + '[capabilities]\nhttp = "example.invalid"\n',
        guest + '[budget]\nmemory_mb = 12\n',
        guest + '[budget]\nmemory_mb = 32\n',
        guest + '[[widgets]]\nname = "sample"\ntitle = "Sample"\nrefresh_s = 10\n',
        guest + '[[widgets]]\nname = "sample"\ntitle = "Sample"\nrefresh_s = 60\n',
    ]
    cases += [
        base.replace("slug =", "id =").replace('title = "Synthetic"', 'name = "Alias"')
            .replace('name = "check"', 'slug = "check"'),
        base.replace("url =", 'argument = "Term"\nopen ='),
        base + 'arg = "Term"\nargument = "Other"\n',
        base + 'argument = ""\n',
        base + '[[commands.arguments]]\nname = "query"\nrequired = false\ntitle = "Term"\n',
        base + '[[commands.arguments]]\nname = "Invalid"\nrequired = true\n',
        base + '[[commands.arguments]]\nname = "one"\n[[commands.arguments]]\nname = "two"\n',
        base + 'argument = 22\n',
        base + 'keywords = "sample"\n',
        base + 'mode = "unsupported"\n',
        base + 'tint = "pink"\n',
        base.replace("https://example.invalid/", "file:///fixture"),
        base.split("url =")[0] + 'argv = []\n',
        base.split("url =")[0] + 'command = ["printf", "sample"]\n',
        guest.replace("slug =", "id =").replace('name = "check"', 'id = "check"'),
    ]
    manifest = root / "switchblade.toml"
    results = []
    for source in cases:
        if source is not None:
            manifest.write_text(source, encoding="utf-8")
        proc = subprocess.run([Path(binary).resolve(), "ctl", "extensions", "validate",
                               manifest.name, "--json"], env=env, cwd=root, capture_output=True,
                              timeout=15)
        result = json.loads(proc.stdout)
        for issue in result.get("warnings", []):
            issue["message"] = issue["message"].replace("switchblade ext icons", "silex ext icons")
        results.append((proc.returncode, result))
    return results


def extension_listing(binary, root):
    root.mkdir(parents=True)
    env = environment(root)
    rows = subprocess.check_output([binary, "ext", "list", "--demo"], env=env, timeout=15)
    result = json.loads(subprocess.check_output(
        [binary, "ctl", "extensions", "list", "--demo", "--json"], env=env, timeout=15))
    if len(rows.splitlines()) != 9 or len(result["data"]["packs"]) != 3:
        raise ValueError("Unexpected Linux demo extension catalog")
    icons = subprocess.check_output([binary, "extensions", "icons"], env=env, timeout=15)
    catalog = json.loads(subprocess.check_output([binary, "ext", "icons", "--json"],
                                                 env=env, timeout=15))
    if len(icons.splitlines()) != 230 or catalog["data"]["count"] != 230:
        raise ValueError("Unexpected icon catalog")
    return rows, result, icons, catalog


def collections(binary, root):
    root.mkdir(parents=True, exist_ok=True)
    env = environment(root)
    cases = [
        ("snippets", "list"), ("quicklinks", "list"),
        ("snippets", "add", ";fixture", "Example", "Hello {date}\nSecond line"),
        ("snippets", "add", ";fixture", "Duplicate", "Rejected"),
        ("search", ";Fixture"),
        ("snippets", "list"), ("snippets", "remove", ";fixture"),
        ("snippets", "list"), ("snippets", "remove", ";fixture"),
        ("quicklinks", "add", "docs2", "https://example.invalid/?q={query}",
         "--symbol", "book", "--name", "Example", "--app", "Browser"),
        ("quicklinks", "list"), ("quicklinks", "add", "docs2", "https://example.invalid/"),
        ("quicklinks", "remove", "docs2"), ("quicklinks", "remove", "gh"),
        ("quicklinks", "list"), ("quicklinks", "remove", "docs2"),
        ("quicklinks", "add", "handbk", "https://example.invalid/home", "--name", "Handbook"),
        ("search", "handbk"), ("search", "handbk details"), ("search", "Handbook"),
        ("search", "Hand"), ("config", "set", "search.fallbacks", "ai,g"),
        ("search", "Zanzibar"), ("search", "clip"), ("search", "gh"),
        ("config", "set", "search.fallbacks", "none"), ("search", "Zanzibar"),
    ]
    results = []
    for args in cases:
        run = subprocess.run([binary, "ctl", *args], env=env, capture_output=True, timeout=15)
        results.append(json.loads(run.stdout))
    return results


def collection_mcp(binary, root):
    root.mkdir(parents=True, exist_ok=True)
    calls = [
        ("snippets_list", {}), ("quicklinks_list", {}),
        ("snippets_add", {"name": "Greeting", "content": "Hello World!"}),
        ("snippets_add", {"name": "Second", "content": "Hello again"}),
        ("snippets_list", {}), ("snippets_remove", {"keyword": ";hello"}),
        ("quicklinks_add", {"keyword": "docs2", "url": "https://example.invalid/{query}",
                            "symbol": "book", "app": "Browser", "name": "Example"}),
        ("quicklinks_add", {"keyword": "docs2", "orig_keyword": "docs2",
                            "url": "https://example.invalid/new"}),
        ("quicklinks_list", {}), ("quicklinks_remove", {"keyword": "docs2"}),
        ("quicklinks_list", {}), ("snippets_list", {}),
    ]
    requests = [dict(jsonrpc="2.0", id=i, method="tools/call",
                     params=dict(name="switchblade_" + name, arguments=args))
                for i, (name, args) in enumerate(calls)]
    stream = "".join(json.dumps(item) + "\n" for item in requests)
    replies = subprocess.check_output([binary, "mcp"], input=stream, text=True,
                                      env=environment(root), timeout=15)
    results = []
    for index, line in enumerate(replies.splitlines()):
        response = json.loads(line)
        if response["id"] != index:
            raise SystemExit("Unexpected MCP response order")
        result = response["result"]
        results.append((result["isError"], json.loads(result["content"][0]["text"])))
    if len(results) != len(calls):
        raise SystemExit("Missing MCP collection response")
    return results


def configuration(binary, root):
    root.mkdir(parents=True, exist_ok=True)
    env = environment(root)
    cases = [
        ("list", "--json"), ("get", "accent", "--json"),
        ("set", "accent", "copper"), ("set", "window_gaps", "7"),
        ("set", "default_currency", "eur"), ("set", "search.files", "false"),
        ("set", "search.fallbacks", "ql:gh,ql:g"), ("list", "--json"),
        ("reset", "window_gaps"), ("reset", "--all"), ("list", "--json"),
    ]
    # Each step runs in a new process with the same disposable profile.
    # Include errors to check that failed edits leave subsequent reads intact.
    settings = [
        ("window_gaps", " 12 "), ("window_gaps", "65"),
        ("accent", " TeAL "), ("appearance", "DARK"),
        ("search.files", "TrUe"), ("search.files", "on"), ("search.files", "0"),
        ("search.fallbacks", "g,ai,ask,gh"), ("search.fallbacks", "g, ,ai"),
        ("search.fallbacks", "none"), ("search.fallbacks", '["ASK","G","ql:g"]'),
        ("clipboard.ignored_apps", "Editor,editor,Sample"),
        ("clipboard.ignored_patterns", '["^start", "end$", "end$"]'),
        ("clipboard.ignored_patterns", "(?i)^$"),
        ("extensions.disabled", "ext:weather,ext:weather,ext:notes/add"),
        ("opencode.url", "https://provider.example.invalid/"),
        ("opencode.ai_model", " provider/model#test "), ("opencode.ai_model", "bad"),
        ("default_currency", " jpy "), ("snippets.auto_expand", "true"),
        ("summon_hotkey", "Shift+Ctrl+K"), ("summon_hotkey", "Ctrl+Shift+Alt+K"),
        ("clipboard.max_items", "500"), ("glass.backdrop", "mica"),
        ("glass.preset", "mist"),
    ]
    cases.extend(("set", key, value) for key, value in settings)
    cases.extend([("list", "--json"), ("reset", "--all"), ("list", "--json")])
    # Keep the profile synthetic. Compare successful writes, rejected inputs
    # and subsequent reads in the same session across both implementations.
    fixture = Path(__file__).resolve().parents[1] / "tests/fixtures/profile/expected.json"
    excluded = {"opencode.password_set", "launch_at_login", "auto_updates",
                "snippets.auto_expand", "cmd_tab_switcher", "hyperkey.enabled",
                "clipboard.enabled", "meeting_notifications"}
    for key, value in json.loads(fixture.read_text(encoding="utf-8")).items():
        if key in excluded:
            continue
        text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
        cases.extend(("set", key, raw) for raw in (text, "invalid-value", ""))
        cases.append(("reset", key))
    for key in ("extensions.disabled", "clipboard.ignored_apps", "clipboard.ignored_patterns", "search.fallbacks"):
        cases.extend(("set", key, raw) for raw in ('["a", 1]', "a,,b", "A,A", "[]", "[abc", '[""]'))
    cases.extend([
        ("get", "UNKNOWN"), ("get", " ACCENT "), ("get", " accent "), ("get", ""),
        ("reset", ""), ("reset", "unknown"), ("reset", "all"), ("get", "opencode.password_set"),
        ("reset", "opencode.password_set"), ("set", "opencode.password_set", "true"),
        ("set", "opencode.password_set", "bad"), ("set", "unknown", "true"),
        ("get", "opencode.password"), ("get", "opencode_password"), ("reset", "opencode_password"),
        ("set", "default_currency", "xxx"), ("set", "default_currency", "xts"),
        ("list", "--json"), ("reset", "--all"), ("list", "--json"),
    ])
    results = []
    for args in cases:
        run = subprocess.run([binary, "ctl", "config", *args], env=env, capture_output=True, timeout=15)
        results.append((run.returncode, json.loads(run.stdout)))
    return results

with tempfile.TemporaryDirectory() as tmp:
    mismatches = explain(sys.argv[1:], Path(tmp)/"ranking")
    mismatches += ranked_profile(sys.argv[1:], Path(tmp)/"saved")
    checked = 0
    previous = mismatches
    for query in queries:
        ref, port = [rows(binary, str(Path(tmp)/str(i)), query) for i,binary in enumerate(sys.argv[1:])]
        checked += len(ref)
        if ref != port:
            print(query, "row counts", len(ref), len(port))
            for i, (a,b) in enumerate(zip(ref,port)):
                if a != b:
                    print("row", i, "changed fields", sorted(k for k in a.keys() | b.keys() if a.get(k)!=b.get(k)))
            mismatches += 1
    print(f"{len(queries)-(mismatches-previous)}/{len(queries)} ordered result lists matched ({checked} reference rows)")
    expected, actual = [schemas(binary, str(Path(tmp)/str(i))) for i, binary in enumerate(sys.argv[1:])]
    changed = sorted(k for k in expected.keys() | actual.keys() if expected.get(k) != actual.get(k))
    if changed:
        print("Different MCP schemas", changed)
    else:
        print("24/24 MCP input schemas matched")
    manifest, port = [discovery(binary, Path(tmp)/f"discovery-{i}") for i, binary in enumerate(sys.argv[1:])]
    if manifest != port:
        print("Command discovery or OpenCode endpoint reply differs")
        mismatches += 1
    else:
        print("19 views, 79 commands, 9 settings tabs and 9 endpoint operations matched")
    baseline, candidate = [configuration(binary, Path(tmp)/f"settings-{i}") for i, binary in enumerate(sys.argv[1:])]
    for index, (left, right) in enumerate(zip(baseline, candidate, strict=True)):
        if left != right:
            print(f"Config step {index} differs")
            mismatches += 1
    if baseline == candidate:
        print(f"All {len(candidate)} configuration steps and 43 settings matched")
    for name, check in [("CLI collection", collections), ("MCP collection", collection_mcp),
                        ("demo extension listing", extension_listing), ("CLI usage", usage_contracts),
                        ("manifest validation", extension_validation),
                        ("extension lifecycle", extension_lifecycle)]:
        baseline, candidate = [check(binary, Path(tmp)/f"{check.__name__}-{i}")
                               for i, binary in enumerate(sys.argv[1:])]
        for index, (left, right) in enumerate(zip(baseline, candidate, strict=True)):
            if left != right:
                print(f"{name} step {index} differs")
                mismatches += 1
        if baseline == candidate:
            print(f"All {len(candidate)} {name} steps matched")
    if mismatches or changed:
        sys.exit(1)
    subprocess.run([sys.executable, "-B", Path(__file__).with_name("raw_control_differential.py"),
                    *sys.argv[1:]], check=True)
    subprocess.run([sys.executable, "-B", Path(__file__).with_name("mcp_differential.py"),
                    *sys.argv[1:]], check=True)
