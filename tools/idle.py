"""Measure a visible, untouched Silex demo window on a private Linux X server."""

import argparse
from contextlib import contextmanager, nullcontext
import json
import os
from pathlib import Path
import platform
import re
import secrets
import select
import shutil
import statistics
import struct
import subprocess
import tempfile
import time

if __package__:
    from .footprint import environment
else:
    from footprint import environment


def require(condition, message):
    if not condition:
        raise SystemExit(message)


@contextmanager
def child(command, home, env, **kwargs):
    options = dict(stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    options.update(kwargs)
    launched = time.monotonic()
    process = subprocess.Popen(command, cwd=home, env=env, **options)
    process.launch_time = launched
    try:
        yield process
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
        for pipe in (process.stdin, process.stdout):
            if pipe is not None:
                pipe.close()


@contextmanager
def private_display(home, env):
    require(shutil.which("Xvfb"), "Install Xvfb for this isolated test.")
    require(shutil.which("xwininfo"), "Install xwininfo to verify window readiness.")
    command = ["Xvfb", "-screen", "0", "1280x800x24", "-dpi", "96"]
    # One temporary Xauthority record for this private server. FamilyWild
    # and an empty number let -displayfd choose a free display atomically.
    auth = home / "authority"
    with auth.open("xb") as stream:
        stream.write(struct.pack(">H", 65535))
        for part in (b"", b"", b"MIT-MAGIC-COOKIE-1", secrets.token_bytes(16)):
            stream.write(struct.pack(">H", len(part)) + part)
    auth.chmod(0o600)
    env["XAUTHORITY"] = str(auth)
    read, write = os.pipe()
    with os.fdopen(read, "rb") as ready, os.fdopen(write, "wb") as writer:
        command += ["-displayfd", str(write), "-nolisten", "tcp", "-auth", auth, "-noreset"]
        with child(command, home, env, pass_fds=(write,)) as server:
            writer.close()
            require(select.select([ready], [], [], 15)[0], "Virtual display startup timed out.")
            number = os.read(read, 32).strip()
            require(number.isdigit() and server.poll() is None, "Virtual display startup failed.")
            env["DISPLAY"] = ":" + number.decode("ascii")
            yield server


def window(home, env):
    def info(*args):
        return subprocess.run(["xwininfo", *args], cwd=home, env=env, capture_output=True,
                              stdin=subprocess.DEVNULL, timeout=3).stdout
    matches = re.findall(rb'(0x[0-9a-fA-F]+) "Silex"', info("-root", "-tree"))
    for handle in matches:
        fields = info("-id", handle.decode("ascii"))
        if b"Map State: IsViewable" in fields:
            size = re.findall(rb"\b(?:Width|Height):\s*(\d+)", fields)
            if len(size) == 2 and min(map(int, size)) > 0:
                return tuple(map(int, size))
    return None


def counters(status, process, io):
    # The comm field can contain spaces and parentheses. After it the first
    # field is process state (#3), making utime and stime offsets 11 and 12.
    fields = process.rsplit(")", 1)[1].split()
    values = {key: int(value) for key, value in
              re.findall(r"^(\w+):\s*(\d+)", status + "\n" + io, re.MULTILINE)}
    return dict(ticks=int(fields[11]) + int(fields[12]), rss=values["VmRSS"] * 1024,
                threads=values["Threads"], reads=values.get("read_bytes"),
                writes=values.get("write_bytes"), switches=values["voluntary_ctxt_switches"]
                + values["nonvoluntary_ctxt_switches"])


def sample(pid):
    root = Path("/proc") / str(pid)
    try:
        io = (root / "io").read_text()
    except PermissionError:
        io = ""
    return counters((root / "status").read_text(), (root / "stat").read_text(), io)


def summarize(samples, elapsed, frequency):
    first, last = samples[0], samples[-1]

    def delta(key):
        if first[key] is None or last[key] is None:
            return None
        return last[key] - first[key]

    rss = [s["rss"] for s in samples]
    cpu = delta("ticks") / frequency
    return dict(samples=len(samples), elapsed_s=round(elapsed, 4), tick_hz=frequency,
                cpu_ms=round(cpu * 1000, 3), cpu_percent_one_core=round(100 * cpu / elapsed, 3),
                rss_median_bytes=int(statistics.median(rss)), rss_max_bytes=max(rss),
                rss_delta_bytes=rss[-1] - rss[0], threads_max=max(s["threads"] for s in samples),
                main_thread_context_switches=delta("switches"),
                storage_read_bytes=delta("reads"), storage_written_bytes=delta("writes"))


def ping(process, number):
    message = json.dumps({"jsonrpc": "2.0", "id": number, "method": "ping"}).encode("ascii")
    process.stdin.write(message + b"\n")
    process.stdin.flush()
    require(select.select([process.stdout], [], [], 15)[0], "MCP readiness timed out.")
    reply = os.read(process.stdout.fileno(), 4096)
    require(json.loads(reply) == {"jsonrpc": "2.0", "id": number, "result": {}},
            "Invalid idle MCP response.")


def measure(binary, seconds, settle, mcp=False):
    require(platform.system() == "Linux", "This probe requires Linux procfs.")
    require(binary.is_file() and os.access(binary, os.X_OK), "Missing executable.")
    require(1 <= seconds <= 60 and 0 <= settle <= 30, "Expected 1–60 seconds and 0–30 seconds settling.")
    with tempfile.TemporaryDirectory(prefix="silex idle ") as tmp:
        home = Path(tmp).resolve()
        env = environment(home)
        env.update(XDG_RUNTIME_DIR=str(home), XDG_STATE_HOME=str(home / "state"),
                   LP_NUM_THREADS="2", SILEX_NO_HOTKEY="1", WINIT_UNIX_BACKEND="x11")
        for key in ("VK_DRIVER_FILES", "VK_ICD_FILENAMES", "LD_LIBRARY_PATH"):
            if key in os.environ:
                env[key] = os.environ[key]
        # The disposable XDG_DATA_DIRS excludes the normal Vulkan manifest
        # directories. Prefer the system software driver when not overridden.
        if not mcp and not any(key in env for key in ("VK_DRIVER_FILES", "VK_ICD_FILENAMES")):
            drivers = sorted(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
            if drivers:
                env["VK_DRIVER_FILES"] = os.pathsep.join(map(str, drivers))
                env["VK_ICD_FILENAMES"] = env["VK_DRIVER_FILES"]
        command = [binary.resolve(), "--demo"]
        pipes = {}
        if mcp:
            command.append("mcp")
            pipes = dict(stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        display = nullcontext() if mcp else private_display(home, env)
        with display as server, child(command, home, env, **pipes) as launcher:
            def running():
                require((server is None or server.poll() is None) and launcher.poll() is None,
                        "Virtual server or demo launcher exited early.")

            size = None
            if mcp:
                ping(launcher, 1)
            else:
                deadline = time.monotonic() + 45
                while True:
                    running()
                    size = window(home, env)
                    if size:
                        break
                    require(time.monotonic() < deadline, "No mapped demo window within startup budget.")
                    time.sleep(0.01)
            ready_ms = round((time.monotonic() - launcher.launch_time) * 1000, 3)
            time.sleep(settle)
            running()
            start = time.monotonic()
            records = [sample(launcher.pid)]
            for step in range(1, seconds * 4 + 1):
                time.sleep(max(0, start + step / 4 - time.monotonic()))
                running()
                records.append(sample(launcher.pid))
            elapsed = time.monotonic() - start
            if mcp:
                ping(launcher, 2)
                launcher.stdin.close()
                require(launcher.wait(timeout=5) == 0, "MCP did not exit on EOF.")
            else:
                require(window(home, env) == size, "Demo window closed or changed size.")
            require(not (home / "profile").exists(), "Demo created a launcher profile.")
            result = summarize(records, elapsed, os.sysconf("SC_CLK_TCK"))
            result.update(schema="silex.idle.v1", server=None if mcp else "Xvfb",
                          mode="demo-mcp" if mcp else "demo-root", size_px=size, settle_s=settle,
                          executable_bytes=binary.stat().st_size)
            result["first_ping_ms" if mcp else "first_mapped_ms"] = ready_ms
            return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seconds", type=int, default=5)
    parser.add_argument("--settle", type=int, default=3)
    parser.add_argument("--mcp", action="store_true",
                        help="Measure the separate stdio MCP worker instead of the desktop")
    args = parser.parse_args()
    try:
        print(json.dumps(measure(args.binary, args.seconds, args.settle, args.mcp),
                         sort_keys=True))
    except (OSError, subprocess.SubprocessError, KeyError, ValueError, IndexError):
        raise SystemExit("Idle probe failed. Check the virtual display, renderer and procfs.") from None


if __name__ == "__main__":
    main()
