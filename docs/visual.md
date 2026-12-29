# Comparing the desktop with Switchblade

The structural smoke test checks PNG validity, content and distinct screens.
A second tool compares five actual Silex demo captures against the 1500 × 920
WebP images distributed in [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/tree/v0.1.3/site/assets).
It pins each reference by SHA-256. It never downloads or updates fixtures.

Build the default desktop binary, install Pillow with WebP support in the
Python environment and point the tool at an unpacked reference source tree.

```sh
python3 tools/visual_compare.py --reference "$SWITCHBLADE_SOURCE" \
  --binary target/debug/silex --tolerance 8 --report-only
```

Each run creates a temporary profile and renders the five modes with
`--demo screenshot`. The tool rejects corrupt or blank PNGs and changed
references even with `--report-only`. Removing that flag makes the comparison
exit unsuccessfully when any view exceeds the allowed changed fraction.
Both `--max-changed` and `--tolerance` default to zero. The JSON report contains
measurements without paths or screenshots.

## First comparison

A local Linux debug build rendered through software Vulkan gave the results
below. Every view differed. The changed fraction counts pixels where at least
one channel differs by more than 8 on a 0–255 scale. RGB MAE measures mean
absolute error over all channels. Tile MAE averages each 20 × 20 square before
comparing, reducing sensitivity to antialiasing. Alpha is composited over
black for both sources. No registration, shifting or scaling is applied to the
pixel comparison.

| View | Changed | RGB MAE | Tile MAE |
| --- | ---: | ---: | ---: |
| Root vs search | 99.72% | 18.61 | 16.62 |
| Clipboard | 72.06% | 17.67 | 13.65 |
| Schedule | 95.07% | 17.09 | 13.45 |
| Weather | 97.52% | 22.36 | 17.70 |
| Storage | 99.32% | 32.04 | 29.05 |

The WebPs are website illustrations of the upstream interface. Font rendering,
compression, background colors and demo data contribute to these differences.
The initial Storage comparison used a disabled live-data screen against an
illustration with a populated chart. The action overlay has no independent
capture mode, so the comparison omits it. These measurements establish a
baseline for visual work and do not demonstrate parity.

## Panel iteration

Isolated captures exercised the real panel widgets with the existing offscreen
renderer, default dark theme, 750 × 460 logical points, a Back button and
software Vulkan at 2×. The same reference bytes and tolerance of 8 were used.
These interim measurements omit the rest of the launcher shell. Repeat the
command above on the integrated build before comparing release binaries.

| View | Changed | RGB MAE | Tile MAE |
| --- | ---: | ---: | ---: |
| Search | 5.95% | 4.56 | 2.7 |
| Storage | 17.86% | 10.97 | 8.06 |
| Schedule | 18.67% | 9.42 | 7.26 |
| Weather | 16.55% | 13.65 | 9.93 |
| Clipboard | 23.26% | 13.23 | 9.85 |

These changes added data-driven rings for Storage, grouped appointments for
Schedule, a forecast with a temperature scale and a split Clipboard view.
The first Clipboard iteration passed the interaction tests despite most rows
falling outside the viewport. Inspecting an actual capture revealed the layout
error. A regression now requires visible list entries, metadata and the deck
action in the same viewport.
