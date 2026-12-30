"""Generate read-only search metadata from a local, pinned Switchblade v0.1.3 checkout."""
from collections import defaultdict
from pathlib import Path
import re
import sys


def parse(raw):
    return dict(re.findall(r'(\w+): "([^"]*)"', raw))


def platforms(line):
    support = re.search(r'support: PlatformSupport\.(\w+)', line)[1]
    return {"All": "lmw", "MacAndWindows": "mw", "MacOnly": "m"}[support]


def commands(source):
    raw = (source / "search/commands.blood").read_text(encoding="utf-8")
    slugs = dict(re.findall(r'SystemAction\.(\w+) => "(cmd:[^"]+)"', raw))
    slugs["OpenGif"] = "cmd:gif"
    windows = raw.split("if platform.is_windows() {\n                match s.action {")[1]
    windows = windows.split("_ => ()")[0]
    changes = {}
    for part in windows.split("SystemAction.")[1:]:
        action, body = part.split(" => ", 1)
        changes[action] = dict(re.findall(r'(title|sub|kws) = "([^"]+)"', body))
    changes["KeepAwake"]["sub"] = "Your PC can sleep when idle"
    changes["OpenAudio"] = {}
    for line in raw.splitlines():
        if "CmdSpec { action:" not in line:
            continue
        action = line.split("SystemAction.")[1].split(",")[0]
        values = parse(line.replace("UPDATE_OFF_MESSAGE", '"Updates are off for local builds"')
                       .replace("KEEP_AWAKE_MAC_IDLE", '"Your Mac can sleep when idle"'))
        for platform in platforms(line):
            if platform == "w" and action == "DismissNotifications":
                continue
            overrides = changes.get(action, {}) if platform == "w" else {}
            sub = values["linux_subtitle"] if platform != "m" else ""
            kws = values["linux_keywords"] if platform != "m" else ""
            if platform == "w" and action == "OpenAudio":
                kws = ""
            yield platform, slugs[action], overrides.get("title", values["title"]), \
                overrides.get("sub", sub or values["subtitle"]), overrides.get("kws", kws or values["keywords"])
    for line in raw.splitlines():
        if "out.push(cmd_make_quit_scope" in line:
            values = parse(line)
            slug = "quit-all-other-apps" if "ExceptFrontmost" in line else "quit-all-apps"
            yield "mw", f"cmd:{slug}", values["title"], values["subtitle"], values["keywords"]


def settings(source):
    raw = (source / "settings/settings.blood").read_text(encoding="utf-8")
    order = raw.split("fn SettingRow.from_ix")[1].split("fn SettingMeta.title_on")[0]
    titles = dict(re.findall(r'\.(\w+) => "([^"]+)"', raw.split("fn SettingMeta.title_on")[1].split("fn SettingMeta.keywords_on")[0]))
    keywords = dict(re.findall(r'\.(\w+) => return "([^"]+)"', raw.split("fn SettingMeta.keywords_on")[1].split("fn SettingRow.slug")[0]))
    rows = {line.strip().split()[0][1:]: line for line in raw.splitlines() if "=> SettingMeta {" in line}
    for name in re.findall(r'=> \.(\w+)', order):
        line = rows[name]
        values = parse(line)
        section = line.split("section: SettingsSection.")[1].split(",")[0]
        for platform in platforms(line):
            if platform == "l" and section == "Permissions":
                continue
            title = values["title"]
            kws = values["linux_keywords"] if platform != "m" else ""
            kws = kws or values["keywords"]
            if platform == "w":
                title = titles.get(name, title)
                kws = keywords.get(name, kws)
            yield platform, "setting:" + values["slug"], title, section, kws


if __name__ == "__main__":
    source = Path(sys.argv[1]) / "src"
    directory = Path(__file__).resolve().parents[1] / "src/control/offline"
    for generate, count in [(commands, 113), (settings, 50)]:
        merged = defaultdict(str)
        for platform, key, title, detail, keywords in generate(source):
            merged[key, title, detail, keywords] += platform
        if len({k[0] for k in merged}) != count:
            raise SystemExit(f"Unexpected {generate.__name__} inventory")
        output = "".join("\t".join([platform, *row]) + "\n" for row, platform in merged.items())
        (directory / f"{generate.__name__}.tsv").write_text(output, encoding="utf-8")
