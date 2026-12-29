"""Exercise idle measurement and shutdown paths without a desktop session."""

from contextlib import contextmanager
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import idle
else:
    import idle


class ProbeTests(unittest.TestCase):
    def test_ticks_rss_and_context_switches(self):
        process = "432 (app (test) worker) S " + "0 " * 10 + "8 17 123"
        status = ("VmRSS:\t20 kB\nThreads:\t2\nvoluntary_ctxt_switches:\t11\n"
                  "nonvoluntary_ctxt_switches:\t3\n")
        start = idle.counters(status, process, "read_bytes: 123\nwrite_bytes: 9\n")
        self.assertEqual(start, dict(ticks=25, rss=20480, threads=2,
                                     reads=123, writes=9, switches=14))
        end = dict(start, ticks=275, switches=18, writes=89, rss=10240, threads=3)
        result = idle.summarize([start, end], 2, 100)
        self.assertEqual(result["cpu_percent_one_core"], 125.)
        self.assertEqual(result["rss_delta_bytes"], -10240)
        self.assertEqual(result["rss_median_bytes"], 15360)
        self.assertEqual(result["main_thread_context_switches"], 4)
        self.assertEqual(result["storage_written_bytes"], 80)
        self.assertEqual(result["threads_max"], 3)
        self.assertIsNone(idle.counters(status, process, "")["reads"])

    def test_virtual_display_uses_a_private_authority_and_no_tcp(self):
        @contextmanager
        def server(command, home, env, pass_fds):
            self.assertEqual(command[0], "Xvfb")
            self.assertEqual(command[command.index("-nolisten") + 1], "tcp")
            self.assertEqual(Path(env["XAUTHORITY"]), home / "authority")
            self.assertEqual((home / "authority").stat().st_mode & 0o777, 0o600)
            self.assertNotIn("DISPLAY", env)
            os.write(pass_fds[0], b"123\n")
            yield type("Server", (), {"poll": lambda self: None})()

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            env = idle.environment(home)
            with patch.object(idle.shutil, "which", return_value="fixture"), \
                    patch.object(idle, "child", server), idle.private_display(home, env):
                self.assertEqual(env["DISPLAY"], ":123")

    def test_waits_for_mapped_window(self):
        for status in (b"IsViewable", b"IsUnMapped"):
            responses = [b'  0x200002 "Silex": ("silex" "Silex") 750x460+1+1',
                         b"Width: 750\nHeight: 460\nMap State: " + status]
            with patch.object(idle.subprocess, "run", side_effect=[
                    subprocess.CompletedProcess([], 0, stdout=s) for s in responses]):
                self.assertEqual(idle.window(None, {}), (750, 460) if status == b"IsViewable" else None)

    def test_cleanup_on_early_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with self.assertRaisesRegex(ValueError, "deliberate"):
                with idle.child([sys.executable, "-c", "import time; time.sleep(30)"],
                                home, idle.environment(home)) as process:
                    raise ValueError("deliberate")
            self.assertIsNotNone(process.poll())

    def test_invalid_budget_rejected_before_launch(self):
        with patch.object(idle, "child") as spawn:
            for seconds, settle in [(0, 1), (61, 0), (1, -1), (5, 31)]:
                with self.assertRaises(SystemExit):
                    idle.measure(Path(sys.executable), seconds, settle)
            spawn.assert_not_called()


if __name__ == "__main__":
    unittest.main()
