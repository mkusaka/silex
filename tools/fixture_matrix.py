"""Detect missing or indistinguishable Switchblade v0.1.3 headless card scenes."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from visual_smoke import image_digest

# The order and grouping follow src/cli_args.blood in v0.1.3.
GROUPS = {
    "root": (
        "ax", "ax-windows", "open-with", "uninstall", "uninstall-running",
        "uninstall-cask", "uninstall-zap", "uninstall-empty",
        "hotkey", "hotkey-hyper", "hotkey-error", "alias", "alias-new",
        "alias-hover", "alias-error", "alias-deleted",
    ),
    "emoji": ("combo", "combo-new", "combo-offer"),
    "clipboard": ("save-snippet", "ask-clip"),
    "calendar": ("create-event", "create-event-hover"),
    "snippets": ("create-snippet", "edit-snippet", "snippets-empty"),
    "quicklinks": ("new-quicklink", "edit-quicklink", "quicklink-apps", "quicklink-apps-hover"),
    "translate": ("languages", "translate-empty", "translate-edit", "translate-long",
                  "translate-hover", "translate-fallback"),
    "speedtest": ("speedtest-idle", "speedtest-start", "speedtest-running",
                  "speedtest-partial", "speedtest-ookla", "speedtest-failed"),
    "gif": ("gif-empty", "gif-long", "gif-converting", "gif-failed"),
    "quotes": ("quote-mixed", "quote-loading", "quote-unavailable"),
}
CARDS = {card: mode for mode, names in GROUPS.items() for card in names}
if len(CARDS) != sum(map(len, GROUPS.values())):
    raise SystemExit("Duplicate fixture identifier")


def review_source(source):
    """Check the ordered help vocabulary against a supplied release checkout."""
    text = source.read_text(encoding="utf-8")
    start = text.index("--headless-card NAME")
    block = text[start:text.index("--settings-tab SECTION", start)]
    # Omit help prose and CLI flags. "hotkey" and "combo" occur in both
    # prose and enumerations, so keep the first occurrence of each.
    prose = set((
        "a card clip crypto demo edit editor emoji first for frame in newest offering "
        "open or over pasted picker query recorder save search target the them to with"
    ).split())
    tokens = re.findall(r"(?<![\w-])[a-z][a-z0-9-]*(?![\w-])", block)
    found = list(dict.fromkeys(t for t in tokens if t not in prose))
    if found != list(CARDS):
        raise SystemExit("Review the fixture inventory against the supplied CLI help")


def options(mode):
    if mode == "calendar":
        return ()
    if mode == "quotes":
        return ("--headless-query", "$BTC")
    return ("--headless-mode", mode)


def render(binary, stage, cache, args, command):
    env = {key: os.environ[key] for key in (
        "VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH", "SystemRoot",
    ) if key in os.environ}
    profile = stage / "profile"
    env.update(PATH=os.defpath, HOME=str(stage), USERPROFILE=str(stage), TMPDIR=str(stage),
               TMP=str(stage), TEMP=str(stage), SILEX_HOME=str(profile), SILEX_NO_HOTKEY="1",
               XDG_RUNTIME_DIR=str(stage), XDG_CACHE_HOME=str(cache),
               XDG_DATA_HOME=str(stage / "data"), XDG_CONFIG_HOME=str(stage / "config"),
               XDG_STATE_HOME=str(stage / "state"), LP_NUM_THREADS="2", RAYON_NUM_THREADS="2",
               TZ="UTC", LANG="C.UTF-8")
    output = stage / "frame.png"
    try:
        run = subprocess.run(
            [binary, "--demo", command, output, *args], cwd=stage,
            env=env, timeout=180, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, check=False,
        )
        if run.returncode:
            raise ValueError(f"exit {run.returncode}")
        if profile.exists():
            raise ValueError("demo wrote a profile")
        return image_digest(output)
    except subprocess.TimeoutExpired:
        raise ValueError("timeout") from None
    except SystemExit as error:
        raise ValueError(str(error)) from None
    finally:
        output.unlink(missing_ok=True)


def matrix(binary, cards):
    original = binary.stat()
    result = {"distinct": [], "same_as_baseline": [], "duplicates": {}, "errors": {}}
    baselines, seen = {}, {}
    with tempfile.TemporaryDirectory(prefix="silex-cards-") as folder:
        temp = Path(folder).resolve()

        def capture(args, command="--headless-render"):
            current = binary.stat()
            if not os.path.samestat(original, current) or current.st_mtime_ns != original.st_mtime_ns:
                raise ValueError("executable changed")
            with tempfile.TemporaryDirectory(dir=temp) as scene:
                return render(binary, Path(scene), temp / "cache", args, command)

        for name in cards:
            group = CARDS[name]
            # Event creation opens over Root, with no initial mode required.
            baseline = "root" if group == "calendar" else group
            print(f"Rendering {name}", file=sys.stderr, flush=True)
            try:
                if baseline not in baselines:
                    baselines[baseline] = capture(options(baseline))
                    if baseline == "quicklinks":
                        alias = capture(("--mode", "QL"), "screenshot")
                        if alias != baselines[baseline]:
                            result["errors"]["screenshot --mode QL"] = "alias differs from quicklinks"
                digest = capture((*options(group), "--headless-card", name))
                if digest == baselines[baseline]:
                    result["same_as_baseline"].append(name)
                elif digest in seen:
                    result["duplicates"][name] = seen[digest]
                else:
                    result["distinct"].append(name)
                    seen[digest] = name
            except ValueError as error:
                result["errors"][name] = str(error)
            except OSError:
                result["errors"][name] = "filesystem or executable error"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/silex"))
    parser.add_argument("--source", type=Path, help="Optional upstream src/cli_args.blood")
    parser.add_argument("--card", choices=list(CARDS), action="append", help="Repeat to select a subset")
    parser.add_argument("--list", action="store_true", help="Check the inventory without rendering")
    parser.add_argument("--report-only", action="store_true", help="Allow identical frames, still reject errors")
    args = parser.parse_args()
    if args.source:
        review_source(args.source)
    cards = list(dict.fromkeys(args.card or CARDS))
    if args.list:
        print(json.dumps(cards, indent=2))
        return
    binary = args.binary.resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SystemExit("Missing capture executable")
    result = matrix(binary, cards)
    print(json.dumps({"total": len(cards), **result}, indent=2))
    if result["errors"] or (not args.report_only and len(result["distinct"]) != len(cards)):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
