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
| X11 | x11rb and RandR with the default hotkeys feature. Builds without hotkeys use xdotool, xprop, wmctrl and optionally xrandr. |
| sway | swaymsg workspace geometry and focused container. Enables floating mode for that container. |
| Hyprland | hyprctl active window and monitor scale, rotation and reserved margins. Enables floating mode. |

Unsupported Wayland sessions return an error. An adapter can make more than one request and a compositor may constrain the result. The response describes the requested frame. The current implementation does not verify the final geometry or roll back an earlier request after a partial failure.

The automated tests exercise pure geometry, including 3,481 display widths, negative origins, gap handling and a command preview. No test moves a real window. Native adapters still need interactive validation, particularly for mixed-DPI displays. Per-monitor scaling and asynchronous compositor behavior need hardware checks.


## Restore, cycling and multiple displays

The resident launcher keeps up to 16 frames for each of 64 recently changed
windows. Restore takes the newest frame for the foreground window and clamps
it into a visible work area. A failed request leaves the history untouched.
History disappears when the process exits, so separate one-shot CLI calls
cannot share restore history. The macOS adapter uses the process ID and accessibility window number.
If that number is unavailable, the owner and observed frame must identify
exactly one standard Accessibility window and one layer-zero Core Graphics
window. The adapter never queries document titles. It rechecks identity,
position, size and foreground status before writing, and rejects ambiguous,
minimized, self-owned or unresizable targets. Exit fullscreen before moving
a macOS window.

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

Windows plans against the visible DWM frame where available. To call
SetWindowPos, it expands the requested rectangle by the invisible resize
borders. Each inset is capped at 64 pixels before and after scaling it
to the destination DPI. Fixed-size windows keep their original size.
For a minimized target, the restored rectangle includes only the top
and left work-area insets on the target's monitor. Using the primary
display's insets incorrectly shifted windows on secondary displays. A minimized or maximized window is
restored before positioning and the adapter rechecks its actual
borders. A change of foreground handle, thread, process or display
configuration during restoration aborts placement. A restore can still
have taken effect. Placement is asynchronous, skips hung or cloaked
windows and avoids activation or Z-order changes.

Next Display and Previous Display preserve relative position and size across
different work areas. The source display is selected by greatest overlap,
then nearest center. Adapters sort monitors by their left and top edges. Navigation wraps at each end.
With a single display, both commands reapply the working-area and inset
constraints on that display. An empty display list cannot accept a move.
The geometry CLI accepts the catalog ID `cmd:window_left_half`, the launcher
ID `command:window_left-half` and the short name `left-half`. The same
mapping applies to all 29 commands.
X11 intersects each monitor with the active desktop work area and keeps
the physical rectangle for disjoint monitors. Without RandR 1.5 the native
adapter uses the root screen. The fallback uses the wmctrl work area
when xrandr is missing.

Both X11 paths check membership in the managed client list and recheck
the active window, owner PID, decoration extents and fullscreen status
before dispatch. Hidden windows, docks, desktop surfaces, windows on
another workspace, missing PIDs and Silex itself are ineligible. Positioning
removes maximization and fullscreen before requesting the outer top-left
corner and client size. The window manager can still reject or adjust
requests. The native path never retries through external tools after
an error. XWayland in a Wayland session is excluded.

The ignored `x11_layout_round_trip` test runs only with
`SILEX_TEST_XVFB=1` on an isolated Xvfb server. It simulates EWMH
properties and checks outgoing messages using two private, unmapped
windows. No window manager is needed.

On sway, the active workspace of each output supplies its usable bounds,
clipped to the physical output. The internal scratchpad is excluded. One
tree snapshot supplies both displays and focus, and a second confirms the
container, PID, frame and fullscreen state. Hyprland checks the focused
address, PID and fullscreen state before each dispatch, supporting both
boolean and numeric fullscreen flags. Both adapters reject hidden or
self-owned clients and explicitly request entry or exit. Hyprland needs
the `fullscreenstate` dispatcher for these transitions. If a compositor
updates state asynchronously a subsequent operation can stop before
placement. Retry once the transition is complete.

Toggle Fullscreen uses the compositor or WM fullscreen request on Linux,
the accessibility fullscreen attribute on macOS and maximize or restore
on Windows. A borderless Windows app covering its entire monitor still
counts as restored until Windows reports it as maximized. The JSON response records
the request because no final size is available. These four actions require
live context and cannot be simulated using the two-rectangle plan command.

Tests cover relative transfers, disconnected displays, restore history
eviction and failure handling, cycling on each axis, X11 monitor geometry
and incomplete adapter responses. Rust tests inject Windows monitor facts
and state changes. On Windows, the PowerShell test replaces both window
and screen providers with synthetic classes and invokes the production
routing functions. Its fixture shares the actual placement structure,
checks its initialized byte length and covers both monitor origins and
a cloaked target. No test sends a desktop command.

## Desktop activation

Select a layout by title in the launcher, then switch to the intended
foreground window within three seconds. The launcher displays the deadline.
Escape, Cancel, a focused launcher at the deadline, or a delay of more than
one second past the deadline cancels the action. Demo mode only shows a
notice. The desktop reads the typed `window_gaps` setting, which defaults to zero.
The CLI accepts an explicit `--gap` independently.

A background worker checks the handoff deadline again before resolving
the foreground window. Linux and macOS helper processes have a five-second
limit per invocation and a four MiB response limit.
The operating system resolves the foreground window at execution time.
Another application taking focus can change the target. Use the CLI with
explicit geometry for previews. Tests cover the timing and cancellation
decision separately from actual window changes.

## Named layouts and pairs

In **Switch Window**, choose **Load Window Layouts**, or open **Actions**
and choose **Window Layouts** after loading the window list. Live layouts
require macOS and Accessibility permission. In the demo, open Actions
with Ctrl+K or Command+K. All operations use the same three eligible
synthetic windows and a fourth minimized fixture. Demo changes stay in
memory.

- **Save Window Layout** also opens directly from Switch Window with
  Command+S on macOS or Ctrl+S in the Linux and Windows demos. It reads
  the first eight eligible windows in front-to-back order and summarizes
  the app names and display count. Type to replace the selected suggestion
  or press Enter to save it. Command+Backspace (Ctrl+Backspace on other
  platforms) clears the draft and Escape cancels. A rejected duplicate
  stays editable. The store accepts 16 names of up to 48 UTF-8 bytes.
  Names are unique after trimming and case folding.
- **Review** shows proposed positions, missing windows and fixed windows.
  Choosing **Apply positions** sends only the reviewed moves.
  Existing applications stay open. Missing applications are never launched.
- **Pair with Current** (Command+J on macOS, Ctrl+J in the other demos)
  previews the application from which the launcher was summoned on the
  left and the selected Switch Window item on the right. Pressing Enter
  does not apply the pair. Review both placements and click **Apply positions**.
  The demo uses Terminal as the original window.
- **Pair windows** lets you choose the left window explicitly and preview
  the right one on the same display. The split honors the configured
  window gap and refuses spans smaller than 120 points.
- **Restore previous group** previews the last committed group, up to 16
  groups in the current Switch Window session. It requires every window
  to remain eligible and within eight points of its verified position.
  This history is independent of the single-window Restore command.
  Removing a saved layout requires a separate confirmation.

### Identity, persistence and recovery

Pair with Current uses the running application retained by the macOS hotkey
handler before the launcher took focus. macOS supplies the original process
and bundle, not the original window ID. Automatic pairing therefore requires
the original process to have exactly one window in both the switcher and
the fresh layout scan. The two records must match on process, bundle,
window number and frame. Multiple windows, missing metadata, a changed
summon or a stale position leave the user in the manual picker. A title
or application name never selects a target. A fresh switcher load is
necessary if the launcher was summoned again. Builds without a macOS
summon target support manual selection.

The macOS worker matches the public Core Graphics on-screen list to
standard Accessibility windows using a unique owner and rectangle. An
unmatched, overlapping or incomplete identity can exclude an entire
application. The layout reader accepts up to 32 window records and 16
displays. It refuses ambiguous bundles, duplicate identities and changes
in display count. Same-app ordinals follow ascending window ID so a
focus change alone does not swap positions.

The private file `config/window-layouts.tsv` uses the upstream
`SWITCHBLADE_WIN_LAYOUTS_V1` header. It stores layout names, display
counts, app labels, bundle identifiers, ordinals, display indices and
rectangles normalized to 10,000 units. It never stores window titles,
PIDs or window IDs. The writer acquires a lock, compares the original
contents and saves atomically. A malformed file blocks edits.

A preview belongs to one session revision. The worker rechecks identities
and positions, verifies each placement and checks the final group against
a 32-point tolerance to accommodate app snap increments. If any step
fails, it tries to undo attempted moves in reverse order. A changed or
missing window can prevent recovery. The error reports incomplete
restoration. System Events cannot make the entire batch atomic, and an
application can still change windows during a request.

Rust tests use synthetic geometry, injected partial failures and temporary
profiles. Run `node src/windows/layouts/mock.cjs` to exercise the production
JavaScript helper with fake Core Graphics and System Events objects. Real
multi-monitor placement and accessibility behavior remain unverified.
