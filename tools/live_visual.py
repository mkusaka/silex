"""Render paired headless Switchblade and Silex demo frames in isolated homes."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageDraw

sys.dont_write_bytecode = True
from visual_compare import flatten, metrics
from visual_smoke import HEIGHT, WIDTH, image_digest, require

# Silex name -> Switchblade v0.1.3 ViewMode.parse spelling.
MODES = {name: name for name in (
    "root", "clipboard", "schedule", "weather", "storage", "monitor",
    "quicklinks", "snippets", "emoji", "translate", "timers", "contacts",
    "settings", "processes", "widgets", "tabs", "windows", "menus",
    "dictionary", "gif", "plugin",
)}
MODES.update(ai="chat", history="calc-history", tour="onboarding")
OVERLAYS = {name: ["--headless-mode", name] for name in (
    "camera", "audio", "bluetooth", "speedtest", "studio3d",
)}
OVERLAYS["actions"] = ["--headless-actions"]
QUERIES = {"discount": "20% off 150", "conversion": "72 F to C", "search": "Notes"}


TICKS = 16  # Linux headless_next_panel_event default, after all input events.


def capture_args(scene):
    """Use one event path and the same post-input clock for both binaries."""
    if scene in OVERLAYS:
        flags = OVERLAYS[scene]
    elif scene in QUERIES:
        flags = ["--headless-query", QUERIES[scene]]
    else:
        flags = ["--headless-mode", MODES[scene]]
    return [*flags, "--headless-ticks", str(TICKS)]


def frame(binary, reference, scene, stage):
    """subprocess.run kills and reaps timed-out renderers before home cleanup."""
    # Keep GPU driver discovery, drop session buses, proxies and user config.
    env = {k: os.environ[k] for k in (
        "VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH", "SystemRoot",
    ) if k in os.environ}
    cache = stage / "cache"
    stage = stage / scene
    stage.mkdir(mode=0o700)
    env.update(PATH=os.defpath, HOME=str(stage), USERPROFILE=str(stage),
               TMPDIR=str(stage), TEMP=str(stage), TMP=str(stage),
               SILEX_HOME=str(stage / "profile"), SWITCHBLADE_HOME=str(stage / "profile"),
               SILEX_NO_HOTKEY="1", XDG_RUNTIME_DIR=str(stage),
               XDG_CACHE_HOME=str(cache), XDG_CONFIG_HOME=str(stage / "config"),
               XDG_DATA_HOME=str(stage / "data"), XDG_STATE_HOME=str(stage / "state"),
               LP_NUM_THREADS="2", TZ="UTC", LANG="C.UTF-8")
    output = stage / "frame.png"
    argv = [binary, "--demo", "--synthetic-catalog", "--headless-render", output,
            *capture_args(scene)]
    try:
        result = subprocess.run(argv, cwd=stage, env=env, timeout=180,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.PIPE)
    except (OSError, subprocess.TimeoutExpired):
        raise ValueError("could not launch or timed out") from None
    if os.path.lexists(stage / "profile"):
        side = "reference" if reference else "Silex"
        raise ValueError(f"{side} demo created a profile")
    if result.returncode:
        raise ValueError(f"renderer exited with {result.returncode}")
    if b"wgpu adapter err" in result.stderr:
        raise ValueError("renderer reported unavailable GPU adapter")
    try:
        image_digest(output)
        with Image.open(output) as image:
            rgb = flatten(image)
    except (SystemExit, OSError, ValueError):
        raise ValueError("invalid, empty or incorrectly sized PNG") from None
    output.unlink()
    return rgb


def frame_bands(reference, actual, tolerance):
    """Fixed horizontal bands at 2x. Count every changed pixel exactly once."""
    peak = ImageChops.difference(reference, actual).split()
    diff = ImageChops.lighter(ImageChops.lighter(peak[0], peak[1]), peak[2])
    result = {}
    for name, top, bottom in [("top", 0, 112), ("middle", 112, HEIGHT - 88),
                              ("bottom", HEIGHT - 88, HEIGHT)]:
        histogram = diff.crop((0, top, WIDTH, bottom)).histogram()
        changed = sum(histogram[tolerance + 1:])
        pixels = sum(histogram)
        result[name] = {"pixels": pixels, "changed_pixels": changed,
                        "changed_fraction": changed / pixels}
    return result


def contact_regions(reference, actual, tolerance):
    """Measure the v0.1.3 list and card separately at two pixels per point."""
    if reference.size != (1500, 920) or actual.size != reference.size:
        raise ValueError("Unexpected contact frame dimensions")
    # ui/design.blood and contacts/view_contacts.blood. The card starts at
    # 330 + 16, ends 19 points from the right edge and is 344 points tall.
    red, green, blue = ImageChops.difference(reference, actual).split()
    peak = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    regions = {}
    remaining = peak.histogram()
    for name, box in [("list", (24, 128, 636, 816)), ("card", (692, 128, 1462, 816))]:
        counts = peak.crop(box).histogram()
        remaining = [a - b for a, b in zip(remaining, counts)]
        regions[name] = {"pixels": sum(counts), "changed_pixels": sum(counts[tolerance + 1:])}
    regions["outside"] = {"pixels": sum(remaining), "changed_pixels": sum(remaining[tolerance + 1:])}
    return regions


def timer_regions(reference, actual, tolerance):
    """Partition changed pixels without altering the full-frame comparison."""
    if reference.size != (1500, 920) or actual.size != reference.size:
        raise ValueError("Unexpected timer frame dimensions")
    mask = Image.new("L", reference.size)
    pen = ImageDraw.Draw(mask)
    # Hero remaining time and deadline, list deadlines and remaining times.
    for rect in [(28, 134, 302, 228), (316, 191, 492, 229),
                 (240, 465, 434, 511), (202, 551, 401, 596),
                 (1330, 465, 1486, 596)]:
        pen.rectangle(rect, fill=255)
    red, green, blue = ImageChops.difference(reference, actual).split()
    peak = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    def region(area):
        histogram = peak.histogram(mask=area)
        return {"pixels": sum(histogram), "changed_pixels": sum(histogram[tolerance + 1:])}
    return {"time_labels": region(mask), "outside_time_labels": region(ImageChops.invert(mask))}


def compare(args, stage):
    rows, errors = {}, {}
    binaries = {"reference": args.reference.resolve(), "silex": args.binary.resolve()}
    seen = {side: {} for side in binaries}
    originals = {}
    for side, binary in binaries.items():
        require(binary.is_file() and os.access(binary, os.X_OK), f"Missing {side} executable")
        originals[side] = binary.stat()
        (stage / side).mkdir()
    for scene in args.scene or [*MODES, *QUERIES, *OVERLAYS]:
        print(f"Rendering {scene}", file=sys.stderr, flush=True)
        images = {}
        for side, binary in binaries.items():
            try:
                rgb = frame(binary, side == "reference", scene, stage / side)
                current = binary.stat()
                original = originals[side]
                if not os.path.samestat(current, original) or current.st_mtime_ns != original.st_mtime_ns:
                    raise ValueError("renderer changed during comparison")
                digest = hashlib.sha256(rgb.tobytes()).digest()
                if digest in seen[side]:
                    raise ValueError(f"identical to {seen[side][digest]}")
                seen[side][digest] = scene
                images[side] = rgb
            except ValueError as exc:
                errors.setdefault(scene, {})[side] = str(exc)
            except OSError:
                errors.setdefault(scene, {})[side] = "filesystem error"
        if len(images) == 2:
            row = metrics(images["reference"], images["silex"], args.tolerance)
            row["bands"] = frame_bands(images["reference"], images["silex"], args.tolerance)
            require(sum(b["changed_pixels"] for b in row["bands"].values()) ==
                    row["changed_pixels"], "Bands must cover the entire frame")
            if scene == "contacts":
                row["regions"] = contact_regions(images["reference"], images["silex"], args.tolerance)
                require(sum(r["changed_pixels"] for r in row["regions"].values()) ==
                        row["changed_pixels"], "Contact regions must cover the entire frame")
            if scene == "timers":
                row["regions"] = timer_regions(images["reference"], images["silex"], args.tolerance)
                require(sum(r["changed_pixels"] for r in row["regions"].values()) ==
                        row["changed_pixels"], "Timer regions must cover the entire frame")
            rows[scene] = row
    return rows, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, required=True, help="Switchblade v0.1.3 executable")
    parser.add_argument("--binary", type=Path, default=Path("target/debug/silex"))
    parser.add_argument("--scene", choices=[*MODES, *QUERIES, *OVERLAYS], action="append",
                        help="Restrict comparison to this scene (repeatable)")
    parser.add_argument("--tolerance", type=int, default=0)
    parser.add_argument("--max-changed", type=float, default=0)
    parser.add_argument("--report-only", action="store_true")
    args = parser.parse_args()
    require(0 <= args.tolerance < 255, "Tolerance must be in [0, 254]")
    require(0 <= args.max_changed <= 1, "Expected fraction in [0, 1]")
    require(not args.scene or len(set(args.scene)) == len(args.scene), "Duplicate scene")
    with tempfile.TemporaryDirectory() as directory:
        rows, errors = compare(args, Path(directory).resolve())
    mismatches = [scene for scene, row in rows.items()
                  if row["changed_fraction"] > args.max_changed]
    matched = [scene for scene in rows if scene not in mismatches]
    print(json.dumps({"reference": "v0.1.3", "post_input_ticks": TICKS,
                      "tolerance": args.tolerance,
                      "max_changed": args.max_changed, "views": rows,
                      "matched": matched, "mismatches": mismatches, "errors": errors}, indent=2))
    if errors or (mismatches and not args.report_only):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
