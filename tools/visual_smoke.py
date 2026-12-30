"""Render every desktop demo mode offscreen and check PNGs without saving snapshots."""

import argparse
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

WIDTH, HEIGHT = 1500, 920
STRIDE = WIDTH * 4 + 1  # One PNG filter byte per RGBA scanline.
MODES = (
    "root", "clipboard", "quicklinks", "snippets", "emoji", "file", "app",
    "weather", "translate", "schedule", "timers", "contacts", "monitor",
    "settings", "storage", "calculator", "tour", "processes", "import", "history",
    "shell", "ocr", "screenshots", "join-meeting", "create-event", "widgets", "glass",
    "tabs", "windows", "save-tab", "menus", "ai", "ai-model", "dictionary", "gif",
)


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def image_digest(path):
    """Check Silex's fixed RGBA8 format and compare uncompressed scanlines."""
    require(path.is_file(), "Missing PNG")
    require(0 < path.stat().st_size <= 8 << 20, "Unexpected PNG byte size")
    data = path.read_bytes()
    require(data[:8] == b"\x89PNG\r\n\x1a\n", "Missing PNG signature")
    cursor = 8
    compressed = bytearray()
    while True:
        require(cursor + 12 <= len(data), "Incomplete PNG")
        size, kind = struct.unpack_from(">I4s", data, cursor)
        end = cursor + 8 + size
        require(end + 4 <= len(data), "Truncated PNG chunk")
        crc = struct.unpack_from(">I", data, end)[0]
        require(zlib.crc32(data[cursor + 4:end]) == crc, "PNG checksum mismatch")
        payload = data[cursor + 8:end]
        if cursor == 8:
            expected = struct.pack(">IIBBBBB", WIDTH, HEIGHT, 8, 6, 0, 0, 0)
            require(kind == b"IHDR" and payload == expected, "Expected 1500x920 RGBA8")
        elif kind == b"IDAT":
            compressed.extend(payload)
        elif kind == b"IEND":
            require(size == 0 and end + 4 == len(data), "Invalid PNG ending")
            break
        cursor = end + 4

    stream = zlib.decompressobj()
    try:
        rows = stream.decompress(compressed, STRIDE * HEIGHT + 1)
    except zlib.error:
        raise SystemExit("Invalid PNG compression") from None
    require(stream.eof and not stream.unused_data, "Invalid PNG stream")
    require(len(rows) == STRIDE * HEIGHT, "Unexpected PNG scanline count")
    require(max(rows[::STRIDE]) <= 4, "Invalid PNG filter")
    # A uniform fill can have different filters on the first and later rows.
    view = memoryview(rows)
    unique = {view[i:i + STRIDE] for i in range(0, len(rows), STRIDE)}
    require(len(unique) >= 16, "Blank or nearly empty panel")
    return hashlib.sha256(rows).digest()


def smoke(binary, stage, fixtures_only=False):
    profile = stage / "profile"
    env = dict(os.environ, HOME=str(stage), SILEX_HOME=str(profile),
               SILEX_NO_HOTKEY="1", XDG_RUNTIME_DIR=str(stage),
               XDG_CACHE_HOME=str(stage / "cache"))

    # Bound llvmpipe worker count on shared or software-rendered runners.
    env.setdefault("LP_NUM_THREADS", "2")

    def run(label, *args):
        try:
            result = subprocess.run([binary, *args], cwd=stage, env=env,
                                    stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
        except (OSError, subprocess.TimeoutExpired):
            raise SystemExit(f"{label}: could not run Silex within 180 seconds") from None
        require(result.returncode == 0,
                f"{label}: Silex exited with {result.returncode}. Check capture support and GPU adapter.")
        return result.stdout

    require(b"--mode MODE" in run("CLI", "--help"), "Build a binary with screenshot mode support")
    shots = {mode: ("--mode", mode) for mode in MODES}
    shots["conversion"] = ("72 F to C",)
    if fixtures_only:
        shots.clear()
    seen = {}
    for label, args in shots.items():
        output = stage / f"{label}.png"
        run(label, "--demo", "--synthetic-catalog", "screenshot", output, *args)
        digest = image_digest(output)
        previous = seen.get(digest)
        require(previous is None,
                f"{label}: same image as {previous}")
        seen[digest] = label
        print(f"{label}: {WIDTH}x{HEIGHT}, {output.stat().st_size} bytes", flush=True)
        output.unlink()
    fixtures = {
        "camera": ("--headless-mode", "camera"),
        "camera-qr": ("--headless-mode", "camera", "--headless-camera-scan", "qr"),
        "camera-ean": ("--headless-mode", "camera", "--headless-camera-scan", "barcode"),
        "audio": ("--headless-mode", "audio"),
        "bluetooth": ("--headless-mode", "bluetooth"),
        "speedtest": ("--headless-mode", "speedtest"),
        "held": ("--headless-cmd-held",),
        "pin-in-flight": ("--headless-downs", "3", "--headless-pin", "--headless-ticks", "8"),
        "pin-reduced": ("--headless-downs", "3", "--headless-pin", "--headless-ticks", "8", "--reduced-motion"),
        "pin-actions": ("--headless-downs", "3", "--headless-pin", "--headless-actions-query", "Unpin"),
        "filtered": ("--headless-actions-query", "Copy"),
        "light": ("--light",),
        "celebrate": ("--headless-confetti", "500", "--confetti-seed", "12"),
        "reduced": ("--headless-confetti", "100", "--reduced-motion"),
        "timers-empty": ("--headless-mode", "timers", "--headless-timers", "empty"),
        "timers-single": ("--headless-mode", "timers", "--headless-timers", "single"),
        "monitor-empty": ("--headless-mode", "monitor", "--headless-monitor", "empty"),
        "monitor-dense": ("--headless-mode", "monitor", "--headless-monitor", "dense"),
        "quicklink": ("--headless-card", "new-quicklink"),
        "snippet": ("--headless-card", "edit-snippet"),
        "settings-search": ("--settings-tab", "search"),
    }
    for label, args in fixtures.items():
        output = stage / f"{label}.png"
        run(label, "--demo", "--synthetic-catalog", "--headless-render", output, *args)
        digest = image_digest(output)
        require(digest not in seen, f"{label}: same image as {seen.get(digest)}")
        seen[digest] = label
        print(f"{label}: {WIDTH}x{HEIGHT}, {output.stat().st_size} bytes", flush=True)
        output.unlink()
    require(not profile.exists(), "Demo created a launcher profile")
    print(f"Passed {len(shots)+len(fixtures)} captures with {len(seen)} distinct images")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="Existing capture-enabled executable")
    parser.add_argument("--fixtures-only", action="store_true", help="Run just the launch flag fixtures")
    args = parser.parse_args()
    binary = args.binary.resolve()
    require(binary.is_file() and os.access(binary, os.X_OK), "Missing executable")
    with tempfile.TemporaryDirectory(prefix="silex-visual-") as stage:
        smoke(binary, Path(stage).resolve(), args.fixtures_only)


if __name__ == "__main__":
    main()
