# Window positioning

Use `silex windows list` for the available commands. A direct command such as `silex windows left-half --gap 12` requests a change to the current foreground window. When launched from a terminal, that window will typically be the terminal itself.

## Preview a layout

```sh
silex windows plan left-half 0 25 1440 805 180 110 960 640 --gap 12
```

The first rectangle describes the usable display area. The second describes the window. Each uses a top-left origin, followed by width and height. The example requests x 12, y 37, width 702 and height 781. The optional gap ranges from 0 through 64. An excessive inset on a small screen collapses to zero. Plan and list never invoke a window manager.

The planner implements halves, thirds, two-thirds, quarters, maximize variants, centering, reasonable size, enlargement, shrinking and four directions of movement. Shared rounded boundaries keep adjacent grid regions aligned on odd display sizes. Results are constrained to the usable rectangle. Commands also accept upstream identifiers such as `window_left_half`.

## Native integration

| System | Adapter |
| --- | --- |
| macOS | JavaScript for Automation through osascript, AppKit screen geometry and System Events. Requires Accessibility permission. |
| Windows | PowerShell, Windows Forms monitor geometry and User32 calls to position the foreground window. |
| X11 | xdotool and wmctrl. Uses the active desktop work area and removes maximized state before positioning. |
| sway | swaymsg workspace geometry and focused container. Enables floating mode for that container. |
| Hyprland | hyprctl active window and monitor scale, rotation and reserved margins. Enables floating mode. |

Unsupported Wayland sessions return an error. An adapter can make more than one request and a compositor may constrain the result. The response describes the requested frame. The current implementation does not verify the final geometry or roll back an earlier request after a partial failure.

The automated tests exercise pure geometry, including 3,481 display widths, negative origins, gap handling and a command preview. No test moves a real window. Native adapters still need interactive validation, particularly for mixed-DPI displays. Persistent restore history, repeated half cycling, display switching and fullscreen are pending.


## Desktop activation

Select a layout by title in the launcher, then switch to the intended
foreground window within three seconds. The launcher displays the deadline.
Escape, Cancel, a focused launcher at the deadline, or a delay of more than
one second past the deadline cancels the action. Demo mode only shows a
notice. The desktop uses the same adapter as the CLI with a zero gap.

The operating system resolves the foreground window at execution time.
Another application taking focus can change the target. Use the CLI with
explicit geometry for previews. Tests cover the timing and cancellation
decision separately from actual window changes.
