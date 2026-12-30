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


def discovery(source):
    """Describe upstream discovery policies without registering an action."""
    links = (source / "control/deep_link.blood").read_text(encoding="utf-8")
    control = (source / "control/control.blood").read_text(encoding="utf-8")
    raw = (source / "search/commands.blood").read_text(encoding="utf-8")
    policy = links.split("pub fn deep_link_action_policy")[1].split("pub fn deep_link_cmd_id")[0]
    names = {"RunBackground": "run", "Open": "open", "Deny": "deny", "Stage": "stage"}
    by_action = {}
    for group, rule in re.findall(r'((?:SystemAction\.\w+\s*\|?\s*)+) =>\s*\{?\s*DeepLinkPolicy\.(\w+)', policy):
        for action in re.findall(r'SystemAction\.(\w+)', group):
            by_action[action] = names[rule]
    slugs = dict(re.findall(r'SystemAction\.(\w+) => "(cmd:[^"]+)"', raw))
    slugs["OpenGif"] = "cmd:gif"
    by_slug = {slug: by_action[name] for name, slug in slugs.items() if name in by_action}
    by_slug.update({"cmd:quit-all-apps": "deny", "cmd:quit-all-other-apps": "deny"})
    for slug in sorted({key for _, key, *_ in commands(source)}):
        yield "lmw", "action", slug, by_slug[slug]
    ids = dict(re.findall(r'ViewMode\.(\w+) => "([^"]+)"', control.split("fn ctl_mode_name")[1].split("fn ViewMode.parse")[0]))
    order = links.split("priv const DEEP_LINK_ALL_VIEWS")[1].split("]\n")[0]
    mode_policy = links.split("pub fn deep_link_view_policy")[1].split("fn deep_link_view_support")[0]
    mode_support = links.split("fn deep_link_view_support")[1].split("pub fn deep_link_action_policy")[0]
    flags, allowed = {}, {}
    for group, accepts_query, accepts_tab in re.findall(r'((?:ViewMode\.\w+\s*\|?\s*)+) =>\s*\{?\s*DeepLinkViewPolicy.Open \{ accepts_query: (\w+), accepts_tab: (\w+)', mode_policy):
        for mode in re.findall(r'ViewMode\.(\w+)', group):
            flags[mode] = "query" if accepts_query == "true" else "tab" if accepts_tab == "true" else "none"
    for group, support in re.findall(r'((?:ViewMode\.\w+\s*\|?\s*)+) => PlatformSupport\.(\w+)', mode_support):
        for mode in re.findall(r'ViewMode\.(\w+)', group):
            allowed[mode] = platforms("support: PlatformSupport." + support)
    for mode in re.findall(r'ViewMode\.(\w+)', order):
        if mode in flags:
            yield allowed[mode], "mode", ids[mode], flags[mode]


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

    entries = list(discovery(source))
    if len(entries) != 113 + 28:
        raise SystemExit(f"Unexpected discovery inventory ({len(entries)})")
    (directory / "discovery.tsv").write_text(
        "".join("\t".join(row) + "\n" for row in entries), encoding="utf-8")
