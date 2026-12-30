# Motion audits

Run `silex --motion-trace` in a desktop build. Pass a scenario name for
per-frame samples. The clock steps by 1/120 second. Each frame runs the
normal panel code through egui tessellation and rejects missing meshes,
non-finite clip rectangles and invalid vertex coordinates. No window,
network request or persistent profile is needed.

The following historical observations compare the pinned v0.1.3 Linux release and
a Silex debug build before the pin spring change on the same machine. The frame counts define the
observation windows. They are independent of the time measured for the
last visible change. A settled transition must also reach its expected
destination. The synthetic drag presses and moves the pointer, then
releases it two rows below the original pin.

| Scenario | Frames | Reference settle (ms) | Silex settle (ms) |
|---|---:|---:|---:|
| popover_open | 9 | 75.0 | 66.7 |
| popover_close | 8 | 66.7 | 66.7 |
| mode_switch | 1 | 8.3 | 8.3 |
| scroll_down | 1 | 8.3 | 8.3 |
| pin_reorder | 38 | 316.7 | 308.3 |
| pin_drag | 70 | 583.3 | 183.3 |
| storage_scan | 213 | 1041.7 | 1350.0 |

The action strip reports opacity, pins report vertical displacement in
logical points, and storage reports normalized radial growth. The mode
and scroll scenarios check the final state after one frame. The storage fixture feeds five snapshots at frames 5, 29, 53, 75 and 87.
The final growth response still takes longer to settle than the reference. Switchblade also compares relative icon and
text coordinates, selection geometry and clipping. Silex checks mesh
validity and motion direction but does not yet reproduce those geometry
checks. Compare movement and timing separately from GPU frame pacing.

## Pinned rows in screenshots

The Linux event loop in `libs/gui2/linux/shell_linux.c` sends one event
per step at 120 Hz. Silex first lays out the panel at 2× scale so the
editor can take focus. It replays `--headless-query` in Root and in modes
with their own focused editor, including Clipboard and Dictionary. The
`screenshot` command can still prefill Root immediately. Each Down then
passes through the desktop navigation handler. This also reveals the selection when it moves below the fold.
Reduced motion disables both row glides and scroll interpolation.

The optional primary-P shortcut follows the Down events. It acts on the
selected row at that moment and preserves Root selection by key.
Clipboard and Emoji route the same shortcut to their own pin handlers. The demo
never saves favorites to disk. Primary-K then opens Actions and each
Unicode scalar in its filter takes one additional frame. The CLI accepts
up to 720 Down steps and 720 post-input ticks. As in the reference Linux
shell, `--headless-query` and `--headless-actions-query` each have 255
bytes available for text. Silex drops any incomplete trailing character.
Restored scenes and proof cards retain their own overlays and selection.

Navigation, pin and menu sequences default to 16 post-input ticks.
Use `--headless-ticks` to override that count. Static scenes retain two
preparation frames by default. Three Down steps, a pin and eight ticks
render thirteen frames including the initial layout. Opening the menu
and typing `Unpin` adds six frames. The menu snaps to its
final opacity during headless capture and under reduced motion, as in
`src/views/view_popover.blood`. This also makes a zero-tick capture
legible. The popover scenarios in `--motion-trace` exercise the interactive
fade with a simulated clock.

```sh
silex --demo --synthetic-catalog --headless-render pin.png --headless-downs 3 --headless-pin --headless-ticks 8
silex --demo --synthetic-catalog --headless-render snap.png --headless-downs 3 --headless-pin --headless-ticks 8 --reduced-motion
silex --demo --synthetic-catalog --headless-render menu.png --headless-downs 3 --headless-pin --headless-actions-query Unpin --headless-ticks 0
```

The first capture samples the pin glide. The second snaps to the destination.
The third filters the newly pinned row's actions immediately after the shortcut.
The standard response is a critically damped 240 ms spring sampled on a
half-point grid. Headers follow their sections and fade when they appear
or disappear. The selected row and its shortcut label move together above
the list. A clipped shadow and edge approximate the raised card. The pointer
still tracks directly with reduced motion enabled. The capture smoke suite
checks that pin motion, reduced motion and the post-pin menu produce
distinct frames and that no demo profile is written.

## Confetti

The v0.1.3 command renders a liquid sheet. Older Silex builds used colored
lines and one ballistic trajectory per line. The current renderer emits
drops, pools and streaks in seed order. Closed-form flight with linear drag
allows the proof renderer to sample a timestamp without playing earlier frames.

The first GPU pass adds thickness and film into a two-channel floating point
texture. The second shades the gradient, applies the theme's danger colors,
and composites premultiplied pixels. The particle buffer is shared across
frames of one burst. Reduced motion holds fourteen drips still and animates
only the opacity. The normal and reduced deadlines are 5,200 and 1,400 ms.

On Windows and macOS, Silex requests a transparent, non-activating viewport
with pointer passthrough if the launcher's monitor can be placed unambiguously.
Demo, embedded, Linux and uncertain placements use the launcher itself.
The launcher remains available and another activation restarts the burst.
The reference macOS overlay can merge consecutive bursts and hide the panel.
Native focus behavior and physical multi-monitor placement need device checks.

For deterministic captures, pass `--demo --headless-render frame.png
--headless-confetti 2900 --confetti-seed 42`. The 1500 by 920 proof retains
a synthetic backdrop after expiration. The default seed is
`0x5357424c434e4654`. The [GPU smoke test](../tools/flood_smoke.py) compares
12 frames for repeatability, changed seeds, coverage, drainage, reduced motion
and restoration of the proof backdrop. It does not establish pixel equality
with Metal or the Windows software renderer.
