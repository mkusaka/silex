# Window positioning

Use `silex windows list` for the available commands. A direct command such as `silex windows left-half --gap 12` requests a change to the current foreground window. When launched from a terminal, that window will typically be the terminal itself.

## Preview a layout

```sh
silex windows plan left-half 0 25 1440 805 180 110 960 640 --gap 12
```

The first rectangle describes the usable display area. The second describes the window. Each uses a top-left origin, followed by width and height. The example requests x 12, y 37, width 702 and height 781. The optional gap ranges from 0 through 64. An excessive inset on a small screen collapses to zero. Plan and list never invoke a window manager.

The planner implements halves, thirds, two-thirds, quarters, maximize variants, centering, reasonable size, enlargement, shrinking and four directions of movement. Shared rounded boundaries keep adjacent grid regions aligned on odd display sizes. Gaps inset tiled regions and the maximized axes. Centering, nudging, resizing,
Almost Maximize and Reasonable Size use the full visible area. Fractional
dimensions are kept until the absolute origin and requested dimensions are
rounded separately. This also handles displays left of the primary display.
Results are constrained to the usable rectangle. Commands also accept upstream identifiers such as `window_left_half`.

## Native integration

| System | Adapter |
| --- | --- |
| macOS | JavaScript for Automation through osascript, AppKit screen geometry and System Events. Requires Accessibility permission. |
| Windows | PowerShell, Windows Forms work areas, per-monitor DPI and User32 calls to position the foreground window. |
| X11 | xdotool and wmctrl. Uses the active desktop work area and removes maximized state before positioning. |
| sway | swaymsg workspace geometry and focused container. Enables floating mode for that container. |
| Hyprland | hyprctl active window and monitor scale, rotation and reserved margins. Enables floating mode. |

Unsupported Wayland sessions return an error. An adapter can make more than one request and a compositor may constrain the result. The response describes the requested frame. The current implementation does not verify the final geometry or roll back an earlier request after a partial failure.

The automated tests exercise pure geometry, including 3,481 display widths, negative origins, gap handling and a command preview. No test moves a real window. Native adapters still need interactive validation, particularly for mixed-DPI displays. Per-monitor scaling and asynchronous compositor behavior need hardware checks.


## Restore, cycling and multiple displays

The resident launcher keeps up to 16 frames for each of 64 recently changed
windows. Restore takes the newest frame for the foreground window and clamps
it into a visible work area. A failed request leaves the history untouched.
History disappears when the process exits, so separate one-shot CLI calls
cannot share restore history. The macOS adapter uses a process and window
identifier, with a title hash fallback. Changing titles or identical titles
can affect matching when a window has no usable accessibility identifier.

Repeating the same half layout on the same window cycles between one half,
two thirds and one third. For 250 ms after a request, a subsequent operation
on that window uses the expected frame so stale compositor snapshots cannot
lose a resize or movement. Starting at 250 ms, the observed frame controls
the next operation. A difference of more than eight points in any coordinate
or dimension then restarts the cycle. Switching windows, changing the command,
restoring a frame or toggling fullscreen also resets the cycle.

On Windows, the native adapter requests a per-monitor-aware thread and gets
the effective DPI for each work area. It converts point-valued gaps, the
40-point movement and resize steps, the eight-point cycle tolerance and the
Reasonable Size caps to pixels at that display's DPI. A cross-display move
uses separate source and destination insets. The two-rectangle CLI preview
uses 96 DPI. macOS and Linux use their reported logical units directly.

Next Display and Previous Display preserve relative position and size across
different work areas. The source display is selected by greatest overlap,
then nearest center. Display order follows the OS and wraps at each end.
X11 uses xrandr for multiple monitors. A single workspace falls back to the
wmctrl work area. Reserved bars on secondary outputs can affect the result.

Toggle Fullscreen uses the compositor or WM fullscreen request on Linux,
the accessibility fullscreen attribute on macOS and F11 on Windows. F11
behavior depends on the foreground application. The JSON response records
the request because no final size is available. These four actions require
live context and cannot be simulated using the two-rectangle plan command.

Tests cover relative transfers, disconnected displays, restore history
eviction and failure handling, cycling on each axis, X11 monitor geometry
and incomplete adapter responses. No test sends a desktop command.

## Desktop activation

Select a layout by title in the launcher, then switch to the intended
foreground window within three seconds. The launcher displays the deadline.
Escape, Cancel, a focused launcher at the deadline, or a delay of more than
one second past the deadline cancels the action. Demo mode only shows a
notice. The desktop reads the typed `window_gaps` setting, which defaults to zero.
The CLI accepts an explicit `--gap` independently.

The operating system resolves the foreground window at execution time.
Another application taking focus can change the target. Use the CLI with
explicit geometry for previews. Tests cover the timing and cancellation
decision separately from actual window changes.
