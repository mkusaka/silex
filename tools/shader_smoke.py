"""Render the built-in preview and independently check a failed WGSL load."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops
from visual_smoke import image_digest, require


def main(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        source = Path(__file__).resolve().parents[1] / "examples/shaders"
        shaders = shutil.copytree(source, root / "shaders")
        env = {key: os.environ[key] for key in (
            "VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH"
        ) if key in os.environ}
        env.update(HOME=tmp, SILEX_HOME=tmp, XDG_CACHE_HOME=tmp, XDG_RUNTIME_DIR=tmp,
                   PATH=os.defpath, SILEX_NO_HOTKEY="1", LP_NUM_THREADS="2")

        def capture(name, *args):
            target = root / (name + ".png")
            proc = subprocess.run([binary, "--demo", "--synthetic-catalog", *args, "screenshot", target],
                                  cwd=root, env=env, capture_output=True, timeout=120)
            if name == "invalid":
                require(proc.returncode != 0 and not target.exists(), "Invalid WGSL accepted")
                require(b"Shader error" in proc.stderr, "Expected GPU validation error")
                return
            require(proc.returncode == 0, "Failed shader capture")
            image_digest(target)
            with Image.open(target) as frame:
                return frame.convert("RGB")

        base = capture("baseline")
        preview = capture("preview", "--shader-dir", shaders)
        bounds = ImageChops.difference(base, preview).getbbox()
        require(bounds and bounds[1] == 0 and 17 <= bounds[3] <= 20,
                "Unexpected area affected by the test stripe")
        (shaders / "shaders.wgsl").write_text("invalid syntax")
        capture("invalid", "--shader-dir", shaders)
        print("WGSL overlay and invalid source handling passed")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
