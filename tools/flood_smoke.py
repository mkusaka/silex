"""Check Flood timing and geometry on the offscreen GPU renderer."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops
from visual_smoke import HEIGHT, WIDTH, image_digest, require


def changed(base, frame):
    """Mark pixels whose largest RGB change exceeds eight intensity levels."""
    red, green, blue = ImageChops.difference(base, frame).split()[:3]
    delta = ImageChops.lighter(red, ImageChops.lighter(green, blue))
    return delta.point(lambda value: 255 if value > 8 else 0)


def count(mask):
    return mask.histogram()[255]


def main(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        env = {key: os.environ[key] for key in (
            "VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH",
        ) if key in os.environ}
        env.update(HOME=tmp, SILEX_HOME=str(profile), XDG_RUNTIME_DIR=tmp,
                   XDG_CACHE_HOME=tmp, PATH=os.defpath, SILEX_NO_HOTKEY="1",
                   LP_NUM_THREADS="2", TZ="UTC")

        def capture(label, ms=None, seed=42, reduced=False):
            target = root / f"{label}.png"
            # A fixed arithmetic query keeps clock and profile rows out of the panel.
            args = [binary, "--demo", "--synthetic-catalog", "--headless-render", target, "--headless-query", "42*2"]
            if ms is not None:
                args.extend(["--headless-confetti", str(ms), "--confetti-seed", str(seed)])
            if reduced:
                args.append("--reduced-motion")
            try:
                result = subprocess.run(args, env=env, cwd=root, stdin=subprocess.DEVNULL,
                                        capture_output=True, timeout=120)
            except (OSError, subprocess.TimeoutExpired):
                raise SystemExit(f"{label} capture failed or timed out") from None
            require(result.returncode == 0, f"{label} capture failed")
            image_digest(target)
            with Image.open(target) as image:
                return image.convert("RGBA")

        base = capture("baseline")
        # A frozen proof keeps its synthetic desktop even when all particles
        # expire. With seed 42 the first drip has a positive delay.
        backdrop = capture("proof-backdrop", 0)
        require(count(changed(base, backdrop)) > WIDTH * HEIGHT // 4,
                "Proof did not replace the launcher with a desktop backdrop")
        early = capture("early", 1000)
        drips = changed(backdrop, early)
        bounds = drips.getbbox()
        require(bounds and bounds[1] < HEIGHT // 10 and count(drips) > 100,
                "Expected visible drips near the top at 1000 ms")
        require(early == capture("repeat", 1000), "Same seed changed the rendered pixels")
        require(count(changed(early, capture("alternate", 1000, seed=1031))) > 100,
                "New seed did not change the drip pattern")

        # The reference sheet covers the panel at 2.9 seconds. By 4.7 seconds
        # most of the sheet has drained and the remaining drips are drying.
        sheet = changed(backdrop, capture("sheet", 2900))
        wet = count(sheet)
        require(wet > WIDTH * HEIGHT // 2 and wet > count(drips),
                "Flood did not widen into a sheet")
        require(count(changed(backdrop, capture("drain", 4700))) < wet // 2,
                "Flood did not drain")
        require(capture("expired", 5200) == backdrop, "Overlay survived the 5200 ms deadline")

        # Reduced motion permits a cross-fade but the drip positions must stay fixed.
        require(capture("reduced-base", 0, reduced=True) == backdrop,
                "Reduced-motion fade did not start transparent")
        first = changed(backdrop, capture("reduced-start", 350, reduced=True))
        second = changed(backdrop, capture("reduced-later", 850, reduced=True))
        bounds = first.getbbox()
        require(bounds and bounds[1] < HEIGHT // 10 and bounds[3] < HEIGHT // 2
                and bounds[2] - bounds[0] > WIDTH * 3 // 4 and count(first) > 100,
                "Reduced motion should show short drips across the top")
        overlap = count(ImageChops.darker(first, second))
        require(overlap >= 0.9 * max(count(first), count(second)),
                "Reduced-motion drips moved")
        require(capture("reduced-expired", 1400, reduced=True) == backdrop,
                "Reduced-motion overlay survived the 1400 ms deadline")
        require(not profile.exists(), "Demo wrote a profile")
        print("Flood seed, fill, drainage and reduced-motion lifetime checks passed")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Expected a capture-enabled Silex binary")
    main(Path(sys.argv[1]).resolve())
