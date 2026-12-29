# Motion audits

Run `silex --motion-trace` in a desktop build. Pass a scenario name for
per-frame samples. The clock steps by 1/120 second. Each frame runs the
normal panel code through egui tessellation and rejects missing meshes,
non-finite clip rectangles and invalid vertex coordinates. No window,
network request or persistent profile is needed.

The following observations compare the pinned v0.1.3 Linux release and
a Silex debug build on the same machine. The frame counts define the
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
