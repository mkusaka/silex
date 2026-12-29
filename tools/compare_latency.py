"""Measure fresh Linux CLI processes with disposable synthetic catalogs."""

import argparse
import json
from math import ceil
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
from time import perf_counter_ns

QUERY = "20% off 150"
APPLICATIONS = 8


def measure(binary, label):
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory)
        apps = home / "data/applications"
        apps.mkdir(parents=True)
        for i in range(APPLICATIONS):
            (apps / f"fixture-{i}.desktop").write_text(
                f"[Desktop Entry]\nType=Application\nName=Fixture {i}\nExec=true\n",
                encoding="utf-8",
            )
        (home / "empty").mkdir()
        env = {
            "HOME": home,
            "SILEX_HOME": home / "profile",
            "SWITCHBLADE_HOME": home / "profile",
            "XDG_DATA_HOME": home / "data",
            "XDG_DATA_DIRS": home / "empty",
            "XDG_CONFIG_HOME": home / "config",
            "XDG_CACHE_HOME": home / "cache",
            "TMPDIR": home,
            "PATH": "/usr/bin:/bin",
            "TZ": "UTC",
        }
        args = [binary, "ctl", "search", QUERY]
        start = perf_counter_ns()
        try:
            result = subprocess.run(args, cwd=home, env=env, capture_output=True,
                                    stdin=subprocess.DEVNULL, timeout=90)
        except subprocess.TimeoutExpired:
            raise SystemExit(f"{label} exceeded 90 seconds") from None
        elapsed = perf_counter_ns() - start
        if result.returncode:
            raise SystemExit(f"{label} exited with status {result.returncode}")
        try:
            reply = json.loads(result.stdout)
            row = reply["data"][0]
            valid = (reply["ok"] is True and row["kind"] == "calculator"
                     and row["title"] == row["copy_text"] == "120")
        except (ValueError, IndexError, KeyError, TypeError):
            valid = False
        if not valid:
            raise SystemExit(f"{label} did not return the expected calculator answer")
        return elapsed


def summary(times):
    ordered = sorted(times)
    return {
        "median_ms": round(statistics.median(ordered) / 1e6, 3),
        "p95_ms": round(ordered[ceil(len(ordered) * 0.95) - 1] / 1e6, 3),
        "p99_ms": round(ordered[ceil(len(ordered) * 0.99) - 1] / 1e6, 3),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--samples", type=int, default=100, help="Timed invocations per executable")
    parser.add_argument("--warmups", type=int, default=2, help="Discarded invocations per executable")
    args = parser.parse_args()
    if not sys.platform.startswith("linux"):
        parser.error("This catalog fixture requires Linux")
    if args.samples < 1 or args.warmups < 0:
        parser.error("Require positive samples and nonnegative warmups")
    binaries = [("reference", args.reference.resolve()), ("candidate", args.candidate.resolve())]
    if not all(p.is_file() for _, p in binaries):
        parser.error("Both executables are required")
    samples = {label: [] for label, _ in binaries}
    for iteration in range(args.warmups + args.samples):
        for label, binary in (reversed(binaries) if iteration % 2 else binaries):
            elapsed = measure(binary, label)
            if iteration >= args.warmups:
                samples[label].append(elapsed)
    print(json.dumps({
        "query": QUERY,
        "applications_seeded": APPLICATIONS,
        "samples_per_binary": args.samples,
        "warmups_per_binary": args.warmups,
        **{label: summary(times) for label, times in samples.items()},
    }, indent=2))


if __name__ == "__main__":
    main()
