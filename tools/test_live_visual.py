"""Exercise the paired capture protocol without spawning either launcher."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

import live_visual as visual


class PairProtocol(unittest.TestCase):
    def test_inputs_match_for_all_scenes_and_exclude_desktop_state(self):
        scenes = [*visual.MODES, *visual.QUERIES, *visual.OVERLAYS]
        self.assertEqual(len(set(scenes)), 33)
        with tempfile.TemporaryDirectory() as home, patch.dict(os.environ, {
            "DISPLAY": ":99", "SILEX_HOME": "ignored", "SWITCHBLADE_HOME": "ignored",
        }), patch("live_visual.subprocess.run") as run:
            run.return_value = subprocess.CompletedProcess([], 1, stderr=b"")
            for scene in scenes:
                pair = []
                for reference in [True, False]:
                    side = Path(home) / str(reference)
                    side.mkdir(exist_ok=True)
                    with self.assertRaisesRegex(ValueError, "renderer exited"):
                        visual.frame("mock", reference, scene, side)
                    args = run.call_args.args[0]
                    self.assertEqual(args[1:4], ["--demo", "--synthetic-catalog", "--headless-render"])
                    self.assertEqual(args[4], side / scene / "frame.png")
                    self.assertEqual(args[-2:], ["--headless-ticks", "16"])
                    pair.append(args[5:])
                    env = run.call_args.kwargs["env"]
                    self.assertNotIn("DISPLAY", env)
                    self.assertEqual(env["HOME"], str(side / scene))
                    self.assertEqual(env["SILEX_HOME"], str(side / scene / "profile"))
                    self.assertEqual(env["SILEX_HOME"], env["SWITCHBLADE_HOME"])
                self.assertEqual(*pair)
                if scene in visual.QUERIES:
                    self.assertEqual(pair[0][:2], ["--headless-query", visual.QUERIES[scene]])

    def test_profile_write_is_an_error_even_on_success(self):
        def writing(*args, **kwargs):
            Path(kwargs["env"]["SILEX_HOME"]).mkdir()
            return subprocess.CompletedProcess([], 0, stderr=b"")

        with tempfile.TemporaryDirectory() as home, patch("live_visual.subprocess.run", writing):
            with self.assertRaisesRegex(ValueError, "demo created a profile"):
                visual.frame("mock", False, "root", Path(home))

    def test_contact_regions_partition_list_card_and_surroundings(self):
        reference = Image.new("RGB", (1500, 920))
        actual = reference.copy()
        for xy in [(24, 128), (635, 815), (692, 128), (1461, 815),
                   (636, 128), (692, 816), (1462, 815)]:
            actual.putpixel(xy, (9, 0, 0))
        actual.putpixel((25, 129), (8, 8, 8))
        parts = visual.contact_regions(reference, actual, 8)
        self.assertEqual({k: p["changed_pixels"] for k, p in parts.items()},
                         {"list": 2, "card": 2, "outside": 3})
        self.assertEqual(sum(p["pixels"] for p in parts.values()), 1500 * 920)

    def test_threshold_and_band_boundaries(self):
        reference = Image.new("RGB", (1500, 920))
        actual = reference.copy()
        for y in [0, 111, 112, 831, 832, 919]:
            actual.putpixel((0, y), (0, 0, 9))
            actual.putpixel((1, y), (8, 0, 0))
        bands = visual.frame_bands(reference, actual, 8)
        self.assertEqual([b["changed_pixels"] for b in bands.values()], [2, 2, 2])
        self.assertEqual(sum(b["pixels"] for b in bands.values()), 1500 * 920)
        self.assertEqual(visual.metrics(reference, actual, 8)["changed_pixels"], 6)


if __name__ == "__main__":
    unittest.main()
