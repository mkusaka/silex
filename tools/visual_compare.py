"""Compare fresh Silex demo captures with hash-pinned Switchblade v0.1.3 images."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

sys.dont_write_bytecode = True
from visual_smoke import HEIGHT, WIDTH, image_digest, require

# SHA-256 of the original files at site/assets in the v0.1.3 source archive.
REFERENCES = {
    "root": ("search", "413d1459bb1a9aa49d7e473c1d7671066cbffedd1347d516b30250c6c0db02f4"),
    "clipboard": ("clipboard", "77573ae2af1b31f846ed99e3635b855d91ae442eed768991680ce366ffd0d03c"),
    "schedule": ("schedule", "f173e54f5d68d1a3ce77d9f50b08f29dfe7339fc87aab03f37db216264c8e081"),
    "weather": ("weather", "7a3e1e69dfe47cbcf19bedc995d5434c53bcad4b4273b8895d955e0667b38ba5"),
    "storage": ("storage", "1857e6ae47f9fc781a74830e0b38694883e3b4e4750616160eabc543e8f484a5"),
}


def reference(root, mode):
    stem, expected = REFERENCES[mode]
    path = root / "site" / "assets" / (stem + ".webp")
    require(path.is_file() and path.stat().st_size <= 8 << 20, f"{mode}: missing reference")
    data = path.read_bytes()
    require(hashlib.sha256(data).hexdigest() == expected, f"{mode}: changed reference")
    return data


def flatten(image):
    require(image.size == (WIDTH, HEIGHT), "Expected 1500x920 image")
    require(getattr(image, "n_frames", 1) == 1, "Expected static image")
    canvas = Image.new("RGBA", image.size, "black")
    return Image.alpha_composite(canvas, image.convert("RGBA")).convert("RGB")


def metrics(expected, actual, tolerance):
    """Count pixels with any channel over tolerance. Include a coarse layout score."""
    diff = ImageChops.difference(expected, actual)
    red, green, blue = diff.split()
    peak = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    changed = sum(peak.histogram()[tolerance + 1:])
    small = (WIDTH // 20, HEIGHT // 20)
    tiles = ImageChops.difference(
        expected.resize(small, Image.Resampling.BOX),
        actual.resize(small, Image.Resampling.BOX),
    )
    return {
        "changed_pixels": changed,
        "changed_fraction": changed / (WIDTH * HEIGHT),
        "rgb_mae": round(sum(ImageStat.Stat(diff).mean) / 3, 4),
        "tile_mae": round(sum(ImageStat.Stat(tiles).mean) / 3, 4),
    }


def compare(args, stage):
    from io import BytesIO

    env = dict(os.environ, HOME=str(stage), SILEX_HOME=str(stage / "profile"),
               SILEX_NO_HOTKEY="1", XDG_RUNTIME_DIR=str(stage),
               XDG_CACHE_HOME=str(stage / "cache"))
    env.setdefault("LP_NUM_THREADS", "2")
    rows = {}
    for mode in REFERENCES:
        data = reference(args.reference, mode)
        with Image.open(BytesIO(data)) as source:
            expected = flatten(source)
        output = stage / f"{mode}.png"
        try:
            result = subprocess.run(
                [args.binary.resolve(), "--demo", "--synthetic-catalog", "screenshot", output, "--mode", mode],
                cwd=stage, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=180,
            )
        except (OSError, subprocess.TimeoutExpired):
            raise SystemExit(f"{mode}: unable to run demo capture") from None
        require(result.returncode == 0, f"{mode}: capture failed")
        image_digest(output)
        with Image.open(output) as source:
            actual = flatten(source)
        rows[mode] = metrics(expected, actual, args.tolerance)
        output.unlink()
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", required=True, type=Path, help="Switchblade v0.1.3 source root")
    parser.add_argument("--binary", type=Path, default=Path("target/debug/silex"))
    parser.add_argument("--tolerance", type=int, default=0, help="Allowed error per RGB channel")
    parser.add_argument("--max-changed", type=float, default=0, help="Allowed changed fraction per view")
    parser.add_argument("--report-only", action="store_true", help="Report mismatches without failing")
    args = parser.parse_args()
    require(0 <= args.tolerance < 255, "Tolerance must be in [0, 254]")
    require(0 <= args.max_changed <= 1, "Expected fraction in [0, 1]")
    with tempfile.TemporaryDirectory() as directory:
        rows = compare(args, Path(directory).resolve())
    failed = [mode for mode, row in rows.items() if row["changed_fraction"] > args.max_changed]
    print(json.dumps({"reference": "v0.1.3", "tolerance": args.tolerance,
                      "max_changed": args.max_changed, "views": rows, "mismatches": failed},
                     indent=2))
    if failed and not args.report_only:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
