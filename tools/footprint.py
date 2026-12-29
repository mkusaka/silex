"""Measure fresh Silex CLI processes using only disposable demo profiles."""

import argparse
import json
from math import ceil
import os
from pathlib import Path
import platform
import re
from statistics import median
import subprocess
import tempfile
from time import monotonic, perf_counter_ns, sleep

QUERY = "20% off 150"
TIMEOUT = 60


def environment(home):
    """Exclude credentials, desktop sessions and real user profile locations."""
    env = {k: os.environ[k] for k in ("PATH", "SystemRoot", "WINDIR") if k in os.environ}
    env.update(HOME=str(home), USERPROFILE=str(home), SILEX_HOME=str(home / "profile"),
               APPDATA=str(home / "roaming"), LOCALAPPDATA=str(home / "local"),
               PROGRAMDATA=str(home / "program data"), XDG_DATA_HOME=str(home / "data"),
               XDG_DATA_DIRS=str(home / "system data"), XDG_CONFIG_HOME=str(home / "config"),
               XDG_CACHE_HOME=str(home / "cache"), TEMP=str(home), TMP=str(home),
               TMPDIR=str(home), LC_ALL="C", TZ="UTC")
    return env


def validate(output):
    try:
        reply = json.loads(output)
        row = reply["data"][0]
        if (reply["ok"] is True and row["kind"] == "calculator"
                and row["title"] == row["copy_text"] == "120"):
            return
    except (ValueError, KeyError, IndexError, TypeError):
        pass
    raise SystemExit("Invalid response from the measured executable")


def timed(command, options):
    start = perf_counter_ns()
    result = subprocess.run(command, capture_output=True, timeout=TIMEOUT, **options)
    elapsed = perf_counter_ns() - start
    if result.returncode:
        raise SystemExit("Measured process failed")
    validate(result.stdout)
    return elapsed


def windows_peak(command, options):
    import ctypes as c
    from ctypes import wintypes as w

    class Counters(c.Structure):
        _fields_ = [("size", w.DWORD), ("page_faults", w.DWORD),
                    ("peak_working_set", c.c_size_t), ("remaining", c.c_size_t * 7)]

    read = c.WinDLL("kernel32").K32GetProcessMemoryInfo
    read.argtypes = (w.HANDLE, c.POINTER(Counters), w.DWORD)
    read.restype = w.BOOL
    counters = Counters()
    counters.size = c.sizeof(counters)
    peak = 0
    with tempfile.TemporaryFile() as output, subprocess.Popen(
        command, stdout=output, stderr=subprocess.DEVNULL, **options
    ) as child:
        # CPython retains the original process handle until the Popen object
        # is dropped. Query that handle directly to avoid reopening a reused PID.
        deadline = monotonic() + TIMEOUT
        while True:
            done = child.poll() is not None
            if read(int(child._handle), c.byref(counters), counters.size):
                peak = max(peak, counters.peak_working_set)
            if done:
                break
            if monotonic() > deadline:
                child.kill()
                raise SystemExit("Memory measurement timed out")
            sleep(0.001)
        if child.returncode or not peak:
            raise SystemExit("Windows peak working set unavailable")
        output.seek(0)
        validate(output.read())
    return peak


def linux_wait4(command, options):
    # Minimal Linux containers can lack GNU time. The child can inherit a
    # Python-sized high-water mark during exec, so report a baseline as well.
    with tempfile.TemporaryFile() as output, subprocess.Popen(
        command, stdout=output, stderr=subprocess.DEVNULL, **options
    ) as child:
        deadline = monotonic() + TIMEOUT
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                child.returncode = os.waitstatus_to_exitcode(status)
                break
            if monotonic() > deadline:
                child.kill()
                raise SystemExit("Memory measurement timed out")
            sleep(0.002)
        if child.returncode:
            raise SystemExit("Memory probe failed")
        if len(command) > 1:
            output.seek(0)
            validate(output.read())
        return usage.ru_maxrss * 1024


def peak_memory(command, options, system):
    if system == "Windows":
        return "peak_working_set", windows_peak(command, options), None
    if system == "Linux" and not Path("/usr/bin/time").is_file():
        baseline = linux_wait4(["/bin/true"], options)
        return "wait4_maxrss", linux_wait4(command, options), baseline
    mac = system == "Darwin"
    flags = ["-l"] if mac else ["-f", "rss=%M"]
    result = subprocess.run(["/usr/bin/time", *flags, *command], capture_output=True,
                            timeout=TIMEOUT, **options)
    if result.returncode:
        raise SystemExit("Native time probe failed")
    validate(result.stdout)
    pattern = rb"^\s*(\d+)\s+maximum resident set size\s*$" if mac else rb"^rss=(\d+)$"
    matches = re.findall(pattern, result.stderr, re.MULTILINE)
    if len(matches) != 1:
        raise SystemExit("Native time did not report peak memory")
    return "time_maxrss", int(matches[0]) * (1 if mac else 1024), None


def measure(binary, samples):
    binary = binary.resolve()
    system = platform.system()
    if system not in {"Darwin", "Windows", "Linux"} or samples < 1 or not binary.is_file():
        raise SystemExit("Require a supported host, positive sample count and local executable")
    command = [binary, "--demo", "ctl", "search", QUERY]
    times = []
    try:
        for index in range(samples + 1):
            with tempfile.TemporaryDirectory(prefix="silex footprint ") as directory:
                home = Path(directory)
                options = dict(cwd=home, stdin=subprocess.DEVNULL, env=environment(home))
                if index < samples:
                    times.append(timed(command, options))
                else:
                    method, peak, floor = peak_memory(command, options, system)
                if any(home.iterdir()):
                    raise SystemExit("Measured demo changed its disposable home")
    except (OSError, subprocess.SubprocessError):
        raise SystemExit("Could not execute the footprint probe") from None
    report = dict(system=system, machine=platform.machine(), executable_bytes=binary.stat().st_size,
                  samples=samples, first_ms=round(times[0] / 1e6, 3),
                  median_ms=round(median(times) / 1e6, 3),
                  p95_ms=round(sorted(times)[ceil(samples * .95) - 1] / 1e6, 3),
                  peak_resident_bytes=peak, memory_source=method)
    if floor is not None:
        report["wait4_baseline_bytes"] = floor
        report["wait4_floor_limited"] = peak <= floor
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    exe = "silex.exe" if os.name == "nt" else "silex"
    parser.add_argument("--binary", type=Path, default=Path("target/release") / exe)
    parser.add_argument("--samples", type=int, default=10)
    args = parser.parse_args()
    print(json.dumps(measure(args.binary, args.samples), indent=2))
