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

Each run creates a temporary home and renders the five modes with
`--demo --synthetic-catalog screenshot`. The tool rejects corrupt or blank PNGs and changed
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

## Paired live renders

Use a trusted Switchblade v0.1.3 Linux executable and a capture-enabled
Silex binary. Verify the upstream checksum before running either binary.
The x86-64 release used here has SHA-256
`e231ba6556ce31bb95bbc9950e1eb69e331a29b1ac29410bb63fe161dbe92b6d`.

```sh
python3 tools/live_visual.py --reference "$SWITCHBLADE_BINARY" \
  --binary target/debug/silex --tolerance 8 --report-only
```

This compares fresh 1500 × 920 RGBA frames in sequence. Each command
receives its own temporary home and profile. Only the shader cache is
shared between scenes for the same binary. The harness sets UTC, removes
desktop session variables, disables hotkeys and requests synthetic demo
data. Both launchers run with `--demo --synthetic-catalog --headless-render`.
They receive the same mode, query or overlay flags and an explicit
`--headless-ticks 16`, the Linux shell default. Text now passes through
the same headless event path on each side. Earlier Silex measurements
used positional screenshot queries and two preparation frames. Compare
those runs with care when measuring motion or typing effects.

The harness rejects creation of the designated profile on either side.
A renderer that takes over 180
seconds is killed and reaped. Images and temporary profiles are discarded
at the end of the run.

The JSON output separates matches, mismatches and rendering errors.
For each scene, `bands` partitions changed pixels into the top 112 rows,
middle 720 rows and bottom 88 rows. These are fixed regions corresponding
to a 56-point header and a 44-point footer on the common 2× layout.
Some panels use different layouts. Counts must sum to the full-frame
total and the acceptance threshold always uses the entire image.
Run `python3 -B tools/test_live_visual.py` to test both argument lists,
profile checks and pixel boundaries using mocks and synthetic images.

`--report-only` still fails if any scene has a missing or malformed PNG,
duplicate frame, GPU adapter error or unsuccessful process exit. Repeat
`--scene` to select a subset, for example `--scene root --scene discount`.
Omit `--report-only` to enforce the changed-pixel budget specified by
`--max-changed`, which defaults to zero.

The mode names `ai`, `history` and `tour` correspond to `chat`,
`calc-history` and `onboarding` upstream. The three query cases exercise
`20% off 150`, `72 F to C` and `Notes` at the root. Other panels that
require activating a command or opening a secondary dialog are outside
this comparison. The test measures all visible differences, including
sample content, clock-dependent values, typefaces, chrome and spacing.

Camera, Audio, Bluetooth, Speedtest and Studio 3D use the startup
`--headless-mode` path. Actions uses `--headless-actions` without a query.
These scenes need a build with startup flag parsing. Each runs with the
same synthetic-data guard as the base comparisons. The default list covers
33 cases. Avoid rebuilding either executable in place during a run.

### Live baseline

The first Linux software Vulkan run produced 27 valid, distinct pairs and
no rendering errors. Every pair exceeded a zero changed-pixel budget at
tolerance 8. The same metric definitions apply as above. A uniform shift
of nine channel levels alone can mark most of a screen as changed. Use
the error columns alongside the changed fraction when prioritizing work.

| Scene | Changed | RGB MAE | Tile MAE |
| --- | ---: | ---: | ---: |
| `root` | 6.81% | 5.21 | 3.34 |
| `clipboard` | 23.14% | 13.27 | 9.91 |
| `schedule` | 18.23% | 9.00 | 7.12 |
| `weather` | 16.42% | 14.00 | 10.25 |
| `storage` | 18.28% | 11.36 | 8.36 |
| `monitor` | 21.25% | 13.24 | 11.49 |
| `quicklinks` | 78.25% | 16.25 | 13.84 |
| `snippets` | 73.95% | 13.32 | 11.41 |
| `emoji` | 23.90% | 20.99 | 19.51 |
| `translate` | 99.37% | 17.02 | 14.55 |
| `timers` | 93.74% | 17.53 | 14.48 |
| `contacts` | 95.63% | 14.55 | 13.43 |
| `settings` | 96.37% | 17.64 | 15.65 |
| `processes` | 95.16% | 18.41 | 13.91 |
| `widgets` | 99.08% | 21.60 | 17.59 |
| `tabs` | 97.25% | 24.72 | 18.95 |
| `windows` | 97.73% | 19.76 | 16.75 |
| `menus` | 98.32% | 20.33 | 16.74 |
| `dictionary` | 97.87% | 18.30 | 14.46 |
| `gif` | 80.03% | 16.61 | 14.60 |
| `plugin` | 62.18% | 13.49 | 12.41 |
| `ai` | 72.80% | 16.80 | 13.33 |
| `history` | 97.95% | 17.00 | 14.28 |
| `tour` | 99.54% | 18.87 | 17.17 |
| `discount` | 5.43% | 3.25 | 2.74 |
| `conversion` | 5.42% | 3.22 | 2.80 |
| `search` | 5.31% | 4.09 | 3.56 |

### Startup flags

A second build with the headless startup flags rendered the following four
additional pairs without errors. All four exceeded the same budget.
This build opened the Glass panel for Studio 3D. The flag has since
been redirected to the App Icon command. The Camera result has the largest mean
channel error in these measurements.

| Scene | Changed | RGB MAE | Tile MAE |
| --- | ---: | ---: | ---: |
| `camera` | 99.32% | 66.73 | 64.76 |
| `speedtest` | 99.45% | 16.54 | 14.34 |
| `studio3d` | 92.18% | 13.71 | 13.03 |
| `actions` | 32.70% | 14.60 | 13.30 |

The build with synthetic device lists also completed both additional
device scenes without rendering errors.

| Scene | Changed | RGB MAE | Tile MAE |
| --- | ---: | ---: | ---: |
| `audio` | 97.35% | 16.89 | 13.85 |
| `bluetooth` | 97.52% | 15.69 | 13.39 |

### App Icon iteration

With the corrected Studio 3D routing, an isolated render of the new
[App Icon picker](shell-prefs.md) against the live Linux reference measured
**4.15%** changed pixels, RGB MAE 2.84 and tile MAE 2.11. It used the same
Back button, background, dimensions and tolerance as the integrated shell.
The reference showed a gray placeholder in the center. Silex displays the
actual selected flint icon and Thread accent, so a visible difference is
expected even when the strip and footer align.

## Integrated rerun after the first layout pass

All 33 paired renders completed with tolerance 8. This measurement
precedes the camera, audio and Bluetooth redesign. Both executables
used isolated homes and the same software Vulkan backend.

| View | Changed | RGB MAE | Tile MAE |
|---|---:|---:|---:|
| root | 6.81% | 5.34% | 3.29 |
| clipboard | 17.40% | 8.30% | 8.07 |
| schedule | 12.51% | 5.15% | 4.81 |
| weather | 16.48% | 7.29% | 7.25 |
| storage | 13.05% | 6.95% | 6.18 |
| monitor | 15.46% | 5.40% | 4.53 |
| quicklinks | 32.17% | 4.39% | 3.67 |
| snippets | 31.85% | 3.38% | 2.86 |
| emoji | 23.90% | 8.11% | 5.72 |
| translate | 10.63% | 5.22% | 5.63 |
| timers | 21.78% | 5.72% | 4.50 |
| contacts | 4.55% | 4.55% | 4.11 |
| settings | 15.25% | 4.77% | 3.37 |
| processes | 15.03% | 5.64% | 4.68 |
| widgets | 26.09% | 6.69% | 5.49 |
| tabs | 23.52% | 7.45% | 6.53 |
| windows | 18.38% | 3.45% | 2.75 |
| menus | 20.85% | 5.19% | 3.50 |
| dictionary | 9.78% | 7.60% | 7.35 |
| gif | 69.52% | 5.04% | 3.20 |
| plugin | 43.81% | 4.14% | 4.36 |
| ai | 9.20% | 8.54% | 8.84 |
| history | 17.62% | 4.77% | 3.89 |
| tour | 22.49% | 3.15% | 3.69 |
| discount | 3.74% | 2.78% | 2.33 |
| conversion | 5.45% | 4.09% | 2.68 |
| search | 5.35% | 4.38% | 3.54 |
| camera | 99.32% | 2.58% | 1.58 |
| audio | 97.35% | 5.80% | 4.66 |
| bluetooth | 97.52% | 6.21% | 5.51 |
| speedtest | 4.18% | 4.18% | 4.56 |
| studio3d | 4.15% | 4.15% | 2.84 |
| actions | 32.70% | 7.62% | 4.69 |

## Settings overview and actions overlays

The integrated Linux settings frame after adding the tab strip and typed
editors differs in 65,607 pixels out of 1,380,000 at tolerance 8 (4.75%).
RGB MAE was 3.3392 and tile MAE was 2.0483. This comparison covers the
initial General section. The isolated egui tests open all ten tab slugs and
thirty demo subpages and check that demo navigation leaves no files behind.
The tests also save and reset a currency override in a disposable live
profile. The tabs and row glyphs still differ from the reference.

The capture feature accepts the following actions overlays in demo root
mode. Use a new output filename for each render.

```sh
silex --demo --headless-render edit.png --headless-card alias
silex --demo --headless-render conflict.png --headless-card alias-error
silex --demo --headless-render chord.png --headless-card hotkey-hyper
```

- `alias`, `alias-hover`, `alias-new` and `alias-error` prepare an alias
  on the demo Terminal and use Safari for the new item. The synthetic
  catalog uses these applications on all platforms. The duplicate error
  comes from the same profile validation as a live edit.
- `alias-deleted` clears the demo Clipboard alias and reopens Actions.
- `hotkey`, `hotkey-hyper` and `hotkey-error` draw the Switch Window
  recorder with an empty prompt, a chord or a reserved shortcut message.

These overlays are capture fixtures. They never register global shortcuts
or write aliases to the live profile.

### Native panel iteration

The Linux software Vulkan rerun used the same v0.1.3 executable, channel
tolerance 8 and 1500 × 920 target. The camera starts in an idle view.
Barcode and QR detection each have a dedicated demo capture. Audio and
Bluetooth now share the dark background, grouped device rows and search
field. The basic device glyphs and volume slider still differ.

| Scene | Before | After | RGB MAE after | Tile MAE after |
|---|---:|---:|---:|---:|
| Camera | 99.3% | 2.58% | 1.58 | 1.15 |
| Audio | 97.3% | 16.31% | 9.40 | 8.62 |
| Bluetooth | 97.5% | 8.79% | 5.82 | 4.32 |

## Collection and action panels

The same pinned release, 1500 by 920 frames and per-channel tolerance
of eight were used before and after this pass. The table shows the
fraction of pixels with at least one channel outside tolerance.

| Scene | Before | After |
|---|---:|---:|
| Plugin | 43.81% | 4.14% |
| Snippets | 34.34% | 3.55% |
| Quicklinks | 33.38% | 4.59% |
| Actions | 33.09% | 11.55% |
| Storage | 13.05% | 13.05% |

The plugin and collection views now show details next to the list.
Actions appear over the results without moving the selected row.
The storage comparison uses a settled frame and does not measure
intermediate scan changes. See [motion](motion.md) for that test.
None of these comparisons matched exactly.

## Paired Linux desktop captures

Two debug builds rendered the full view inventory against the same pinned
release on software Vulkan. The later capture includes the updated monitor, clipboard,
history, launcher, agenda, widget and device layouts from the integration
build before `2d664d25`. Each percentage is the
fraction of pixels differing by more than eight levels in at least one RGB
channel. The final column is the mean absolute channel error on a 0–255 scale.
Times and dynamic sample text can vary. A lower percentage alone does not
establish interaction parity.

| Scene | Earlier | Later | Later RGB MAE |
|---|---:|---:|---:|
| root | 6.81% | 5.34% | 3.29 |
| clipboard | 13.45% | 8.30% | 8.07 |
| schedule | 10.84% | 5.15% | 4.81 |
| weather | 7.29% | 7.29% | 7.25 |
| storage | 6.95% | 6.95% | 6.18 |
| monitor | 16.33% | 5.40% | 4.53 |
| quicklinks | 4.39% | 4.39% | 3.67 |
| snippets | 3.38% | 3.38% | 2.86 |
| emoji | 8.11% | 8.11% | 5.72 |
| translate | 5.22% | 5.22% | 5.63 |
| timers | 5.69% | 5.72% | 4.50 |
| contacts | 4.55% | 4.55% | 4.11 |
| settings | 4.77% | 4.77% | 3.37 |
| processes | 5.64% | 5.64% | 4.68 |
| widgets | 7.99% | 6.69% | 5.49 |
| tabs | 7.45% | 7.45% | 6.53 |
| windows | 3.45% | 3.45% | 2.75 |
| menus | 5.19% | 5.19% | 3.50 |
| dictionary | 7.58% | 7.60% | 7.35 |
| gif | 5.04% | 5.04% | 3.20 |
| plugin | 4.14% | 4.14% | 4.36 |
| ai | 9.20% | 8.54% | 8.84 |
| history | 14.64% | 4.77% | 3.89 |
| tour | 3.26% | 3.15% | 3.69 |
| discount | 3.74% | 2.78% | 2.33 |
| conversion | 5.45% | 4.09% | 2.68 |
| search | 5.35% | 4.38% | 3.54 |
| camera | 2.58% | 2.58% | 1.58 |
| audio | 9.04% | 5.80% | 4.66 |
| bluetooth | 7.49% | 6.21% | 5.51 |
| speedtest | 4.18% | 4.18% | 4.56 |
| studio3d | 4.15% | 4.15% | 2.84 |
| actions | 8.61% | 7.62% | 4.69 |

All 33 pairs rendered successfully. Every pair still contained differing
pixels. Linux CI runs the full comparison in report mode. Render errors
fail the job, while visual differences remain visible in the JSON report.

### Linux typeface experiments

At the same scale, scene and per-channel tolerance of eight, preferring
installed Inter increased the root changed fraction from 5.34% to 6.26%
and the dictionary fraction from 7.60% to 8.46%. A narrower trial used
Noto Serif Bold for the dictionary heading and Italic for examples only.
Tile error fell from 2.18 to 2.09 but changed pixels increased from 104,838
to 106,727 and RGB mean absolute error increased from 7.35 to 7.41.
Keep the bundled UI font with system fallback for missing glyphs.
Revisit the text metrics alongside baseline and line spacing changes.

Separate redraws reduced schedule differences from 10.85% to 5.14%,
audio from 9.04% to 5.81%, Bluetooth from 7.49% to 6.21% and widgets
from 7.99% to 6.69%. These are per-scene comparisons. They do not
establish native device behavior or pixel equivalence.

The chat transcript at `f25a770d` reduced the changing area from 117,810 to
87,737 pixels (8.54% to 6.36%). RGB mean absolute error fell from 8.8449
to 6.6725 and tile error from 3.3624 to 1.8315 after aligning list markers,
code chips and the composition area.

A 33-scene replay at tolerance 8 measured root at 4.82%, weather at 5.41%
and actions at 6.17%. A subsequent five-scene replay after the picker and
preview changes reduced emoji from 8.11% to 4.78%, clipboard from 8.30% to
7.39% and dictionary from 7.60% to 7.23%. Widgets stayed at 6.69%.
Timers moved from 5.71% to 5.76%. A direct comparison of the two Rust
captures localized the changes to the time labels. The reference countdown
also advances during rendering. Preserve raw frame metrics and review
changing time values separately from static layout.

The live comparison now reports separate timer counts for time labels and
the rest of the frame. The two counts must sum to the full-frame total.
In one run, 12,043 pixels changed inside the 72,117-pixel label regions and
67,094 changed in the other 1,307,883 pixels. These fixed rectangles are
diagnostic only and do not affect success criteria.

### Replaying the desktop after the WGSL preview

With no shader directory selected, the Linux comparison at tolerance 8
rendered all 33 pairs without errors. All 33 still differed. The lowest
changed fraction was 2.31% for discount. The largest were dictionary
(7.23%), clipboard (7.14%), tabs (6.99%), widgets (6.61%) and AI (6.36%).
Root measured 4.82%. The separate shader smoke test checks the stripe
bounds and rejects malformed WGSL. It does not measure Metal compatibility.

### Dictionary typography and pinned rows

In the paired Linux render, the bundled sans serif face displaced the
syllables and changed the width of the examples. The dictionary now tries
a bold serif headword and an italic serif example face. It positions
syllables using the measured headword. These font families inherit the UI
fallbacks without changing the default UI font. Missing system faces
retain the proportional headword and synthesized italics.

During a pin reorder the row and its section label track their previous
paint positions relative to the scroll area. The drag layer is clipped to
the list. Drop slots stay fixed while painted positions move. A headless
pointer trace covers press, movement, release and settling. The shadow
approximates the native material. The interaction trace does not establish
pixel equality or native frame pacing.

### Reference smoke with identical capture arguments

The pinned Linux x86-64 reference above rendered the original 33 scenes
under Mesa with two software workers and 16 explicit post-input ticks.
All 33 images were distinct, nonblank 1500 × 920 frames. No renderer
created its designated profile. The serial run took 390.6 seconds under
concurrent load. This checks the upstream side of the harness only.
It provides no new Rust pixel scores or performance comparison.

### Clipboard and Tabs review

The nine Clipboard entries follow `src/clipboard/clipboard.blood`. The
newest code sample now carries complete HTML and RTF derived from its
plain text, as in `clip_rich.blood`. The synthetic post and video retain
inert example URLs. Their displayed titles and subtitles come from local
metadata. In `src/link_preview/view_link_card.blood` a queued link shows
its stack number in place of its kind. Both reserve a 46-point label and
a six-point gap. A regression checks that PR, Post and Video share a text
boundary 52 points left of an untagged article, including after enqueue.

The six Tabs titles, URLs, browser names and active flags matched
`tabs_demo_items` in `src/tabs/browser_tabs.blood`. The row renderer now
uses the short browser labels and measured badge padding from
`tabs_emit_row`. A tab without a URL centers its title vertically, and
a tab without a title uses the host. These source-level changes need
another paired capture to quantify the remaining visual differences.

### Contact panes

The paired report breaks the Contacts frame into list, detail card and
remaining pixels. These rectangles use the 750 × 460 layout in
`src/ui/design.blood` and the 344-point card in
`src/contacts/view_contacts.blood`. At 2× scale the list occupies
[24, 636) × [128, 816) and the card occupies [692, 1462) × [128, 816).
The three counts must add up to the full-frame difference. The comparison
does not mask the avatar, relative birthday or any other content.

The desktop previously split its available width equally. It now reserves
306 of 719 points for the list, 28 for the gap and 385 for details, scaling
the widths together. Rows use the reference 36-point stride. Synthetic
contacts use a drawn person symbol instead of loading native photos.
The geometry and region tests do not establish a pixel match.

### Root result metadata

Root rows use a 40-point stride. A type label, an assigned shortcut and
the temporary numbered shortcut can compete for space on the right. The
renderer now measures keycaps from the available right edge and clips the
title and subtitle before the first keycap. A subtitle needs six points
after the title and eight points before metadata, with more than 40 points
left for the text. Files keep their path when row types are hidden. Apps
suppress their path in that mode. Quicklinks and snippets use the first
line of their existing detail, never their expanded payload. The tests
cover width boundaries, duplicate text, hidden app paths and dragging a
row with its shortcut. The layout change needs a paired render before
claiming an improvement in the pixel metrics.

### Clipboard list marks

The paired clipboard demo showed a text approximation of the code, post,
video and globe marks. The list now draws the shapes in logical points and
keeps a pin on the trailing edge only when an image or color occupies the
leading tile. Empty OCR text no longer reserves a badge. The classifier
test covers rich link types and stale metadata on plain text. Native app
icons and new pixel measurements remain separate checks.
