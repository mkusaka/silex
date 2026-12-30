# System tools

## Monitor

`silex monitor` prints a JSON snapshot. The process list contains at most 64 entries ordered by resident memory, with executable names and process IDs. No process arguments or environment variables are returned.

Linux takes two reads of CPU and network counters about 120 ms apart. The CPU figure is busy time as a percentage of total scheduler ticks. When MemAvailable is missing, reclaimable memory includes free pages, buffers, cache and reclaimable slab. Linux pressure prefers the ten-second PSI stall share, with warning at 5 percent and critical at 25 percent. Without PSI it uses the 85 and 95 percent used-memory thresholds. The memory figure uses total minus available memory. Process status reads are limited to the first 4,096 directory entries and 32 KiB per file.

The macOS implementation estimates total CPU usage from process percentages normalized to the number of logical CPUs. The system pressure level comes from `kern.memorystatus_vm_pressure_level`. The network sampler reads the link-layer rows of `netstat -ibn` once before CPU and memory sampling and again after at least 120 ms.

Linux and macOS match counters by interface name between reads. Following the v0.1.3 monitor, they skip loopback, tunnels and virtual bridges, and ignore interfaces that appeared or disappeared. An individual counter reset contributes zero for that direction. Missing readings and intervals outside 50 ms to 5 seconds produce null rates. Interface names stay inside the sampler.

macOS memory usage counts all pages other than free pages. Windows uses CIM for processor load and visible memory, and working sets for individual processes. Each OS command has a five-second timeout and one MiB output cap. Windows adds per-interface receive and transmit rates from the [formatted network counters](https://learn.microsoft.com/en-us/previous-versions/aa394293(v=vs.85)). It skips the aggregate and loopback rows, strips the temporary readings, and reports missing rates as null. The totals can include virtual adapters. These OS-specific readings can differ from Activity Monitor or Task Manager.

Optional fields report total and free space for the root volume on Linux and macOS or the system drive on Windows. Unix uses POSIX df output in KiB. Windows reads DriveInfo. Battery percentage and status come from BAT0 through BAT2 in Linux power supply data, pmset on macOS or Win32_Battery on Windows. Missing sensors are omitted or null. Each Windows or Unix command is bounded to five seconds.

When available, `battery_minutes` reports estimated time to full while
charging or remaining runtime while discharging. Linux divides remaining
energy by power or remaining charge by current. It never mixes these
two unit families. Linux also reports `battery_health_percent` from the
full and design capacities, capped at 100, and positive `battery_cycles`.
macOS accepts a time on the same line as the pmset battery status.
Windows uses EstimatedRunTime only while discharging. Estimates above 6,000
minutes, invalid rates, unsupported fields and absent sensors stay unknown.

## Storage

`silex storage DIRECTORY` prints a JSON report with totals and the largest children. Unix reports allocated file blocks and logical lengths separately. Unix hard links count only once and attribution follows the first path encountered. The scanner stays on the root device and omits symlinks. Windows reports logical lengths and omits reparse points. Directory metadata is excluded.

The default limits are 100,000 entries, depth 32 and five seconds of traversal. The time limit is checked between directory entries, so slow filesystem calls may take longer. The result lists at most 512 top-level rows and 16 children of each. Totals include visited files outside those lists. Inspect `partial`, `skipped`, `links` and `duplicate_files` before comparing totals. A scan is a best-effort view of a changing filesystem.

Both CLI commands are read-only. The storage report also counts files
and nested folders per row. The folder count excludes the row itself.
Repeated hard links do not add another file. A true `truncated` value
indicates an entry or time limit. The CLI omits cleanup identities.


## Desktop inspector

The Monitor samples while its view is displayed. CPU, memory and network charts retain up to 60 samples. CPU uses a peak scale with 25 percent headroom, bounded between 25 and 100 percent. Network directions share a peak scale with 12.5 percent headroom. Memory uses binary steps, disk and transfer rates use decimal steps. If battery information is absent, the disk meter expands across the view. Use Ctrl+K for actions including Pause and Ctrl+O to open Processes. On macOS use Command instead of Ctrl.

Use the Actions filter to narrow the menu, then select with the arrow
keys and press Enter. Selection follows the action as readings change.
If Copy Summary disappears while selected, the replacement row requires
another keypress. Changing the filter and pressing Enter in the same
frame never activates a previously hidden action.

When opened from Monitor, Processes returns to Monitor on Back or Escape,
even with a process filter. Close an action menu or a pending review first.
Opening Processes through a link clears that return destination. In this
case Escape clears a nonempty filter first and then leaves Processes.

Hover over memory, disk or battery readings for totals or battery detail.
The dashboard supplies the same descriptions to egui accessibility clients.
A missing reading interrupts its chart. A change in installed memory starts
a new memory trace. A failed monitor request removes stale readings.

**Ctrl+R** refreshes the monitor once, even when paused. **Ctrl+C** copies
a five-line summary with CPU, memory, disk, battery and network values.
These actions also appear in the menu. The summary excludes individual
processes, interface names and hardware identifiers. Demo mode never
launches a sampler or writes this summary to the clipboard.

Storage waits for an explicit directory and Scan action. The result retains its original directory label even while editing the next path. The inner ring shows each top-level entry as a share of the full measured total. The outer ring divides a directory into its largest children. Select an outer segment to explore that child directly or reveal a file. Back from a child folder restores the original chart. The hub shows the hovered name and size. The gap between rings, rounded corners and unreported shares do not select an entry. Following v0.1.3, the chart shows up to 48 parent sectors and omits tails below 1.2% for parents and 0.7% for children. Small entries remain accessible from the list. Filter the list without changing the chart denominator. Hover a row to highlight its segment. Select a directory row or sector to start a new read-only scan below the displayed location. Parent restores a cached report and filter. The view retains up to twelve parents. Press Escape to clear the filter before returning to the parent. Navigating back while a job runs drops its receiver, so a late response cannot replace the restored snapshot. Storage labels use decimal GB for large values. Hover for binary units.

A successful scan reveals the rows and measured sectors together. The zero-bounce response times follow Switchblade v0.1.3 `storage_motion.blood` with 0.32 seconds for opacity and 0.42 seconds for angular growth. Both use elapsed presentation time. A pending worker shows no fabricated byte count. Hit testing follows the painted angles. The live scanner returns one snapshot. The separate `--motion-trace storage_scan` demo feeds the five upstream batches at frames 5, 29, 53, 75 and 87. The wheel uses discovery order and accumulates the spring response of each additional measured sector. A moving label fades out of a closing slot and into an opening slot. Both layout and hit testing use the larger current slot. The rank response is 0.52 seconds. Static screenshots retain the original Home fixture.

A Storage navigation link fills the file and folder filter. It never sets the directory or starts a scan. If no report exists yet, the filter waits for a manual scan. Leaving Storage discards marks, open reviews and action filters while retaining the last report and parent folders in memory. A pending move still receives its result before the next filter is applied.

Both views have deterministic demo data. The storage demo opens Home, Library and Developer pages with a separate Data volume root in Actions. Use the arrows to select an item and Enter to explore. Clicking a row marker or pressing Ctrl+D toggles a mark. Selecting a parent replaces marks for descendants. Open Actions with Ctrl+K and type to filter commands without changing the folder selection. Escape clears the command filter before closing Actions. Copy Path in the demo previews the synthetic path and leaves the clipboard untouched. Ctrl+L opens the demo review in marking order. Use Up, Down, Home, End or Page Up and Page Down to select a mark. Backspace or Ctrl+D unmarks it. Left, Escape or Ctrl+L restores the same folder, filter and selection. Plain Enter leaves all marks intact. In this demo only, Ctrl+Enter simulates a move by clearing the marks and retaining all entries. The demo never sends paths to the system or moves files. On macOS use Command instead of Ctrl.

The Home chart uses the nine rows and 274 GB total from the reference demo. The monitor shows synthetic 60-sample histories for CPU, memory and both network directions, a 32 GiB machine, disk usage and a charging battery. Demo views never launch a worker. Switching out of demo discards the fixtures. Tests cover the root total, bounded history, demo worker isolation, missing counters, malformed sensor output, partial scans and hard links.

Each tool owns one background job at a time. Workers return values through a channel and request a repaint when the result is available. The UI never waits for a worker to finish. Leaving a view stops further scheduling while an already-started job can complete.

## Storage navigation and review

Choose a directory and **Scan**, or click **Scan Home Folder**. macOS
also offers **Scan Data Volume**. Once a scan has finished on macOS,
click Home or Disk to scan the corresponding root. Clicking the current
root keeps its filter and cursor. Tab moves between native inputs.
In the offline sample, Tab toggles Home and Disk, and the buttons use
synthetic data only. Switching roots clears drill-down history and
preserves marked entries for review.

Hover over a row for file and folder
counts, measured space and logical size. The footer shows the accounting
method and its tooltip includes skipped and duplicate counts.

| Shortcut | Action |
| --- | --- |
| Up / Down | Select a visible row after filtering. |
| Page Up / Page Down | Move a page at a time in the list or review. |
| Right | Explore a selected folder when the filter is empty. |
| Enter | Explore a folder or reveal a file. |
| Ctrl+Enter | Reveal the selected entry. Linux opens the containing directory. |
| Ctrl+Shift+C | Copy the selected path from the displayed report. |
| Ctrl+K / Ctrl+R | Open Actions or rescan the displayed directory. |
| Left / Backspace | Restore the previous report when the filter is empty. |

Use Command on macOS. In the macOS desktop panel, **Command+D** marks
or unmarks a selected entry for Trash. A folder replaces individual marks
under it. Up to 512 items can be marked. **Command+L** opens the review.
Remove a mark with Backspace or Command+D. Escape, Left or Command+L cancels review.
Moving requires a visible, focused review followed by a separate click on
**Move to Trash** or a fresh **Command+Enter**. Plain Enter and held
keys cannot confirm. A directory move includes everything inside it,
including items outside the displayed list and any skipped links. Review
the complete path. Concurrent filesystem changes can affect a folder's
contents after the estimate.

Only complete scans allow new marks. The worker checks the reviewed
identity and change time again, rejects redirected paths, system flags
and multiply linked regular files, and requires an item owned by the
current user on the home volume. The home directory, protected top-level
folders, dot directories at the home root, Trash and app bundles are
excluded. Under Library, only descendants of Caches, Logs or Developer
qualify. Foundation rechecks the owner, type and file reference and uses
the system Trash. There is no permanent-delete fallback. Successful moves
invalidate cached reports. Unconfirmed items stay in review. Rescan to
inspect current contents before retrying. Other platforms remain read-only.

Tests use synthetic reports and a disposable file tree. Run
`node src/system/mock_storage.cjs` for the isolated Foundation mock.
Native Trash behavior and file-manager integration require manual checks
with disposable data on the relevant OS.

## Processes

The desktop Processes panel takes a separate sample of up to 256 high-resident-memory entries. Monitor and CLI snapshots keep the 64-row cap. Invalid process IDs, PID 1 and malformed names are excluded from the interactive list. Ctrl+R starts one background sample and keeps the last successful result visible while waiting. Refresh is manual. The elapsed time describes the last successful sample.

Use arrow keys to move, Ctrl+K to open actions and Enter to choose an action. Type in Actions to filter the commands without changing the selected process. Escape cancels a review or clears the action search, then closes the menu, then clears the process filter before leaving the panel. Copy a PID with Ctrl+Shift+C. The menu also supports name copying and sorting by PID. With an empty filter, Tab toggles CPU and memory ranking and the menu can reverse the order. CPU ties use descending memory then ascending PID. Missing CPU values sort last in both directions. Hover a row for its share of system memory.

Process titles include the listening port when available. The list caps each title at 220 points and reserves 198 points at the right for the PID, CPU and memory. Narrow rows hide command text first. Demo labels reproduce the six public v0.1.3 command strings without resolving the paths. Live rows use a CPU symbol and never request a command line for display. The footer offers a sort shortcut for multiple unfiltered rows and a Quit review when available. PID copying remains in Actions.

Each space-separated search term must match a name substring, PID prefix or demo field. An optional `kill ` prefix only filters. Results rank exact names, name prefixes, port matches and other substrings, favoring main macOS app processes over helpers within a tier. CPU, memory and PID break ties. Live samples omit arguments, environment variables and port ownership.

Linux derives each process percentage from changes in user plus system ticks over the same interval as aggregate CPU. A process consuming one full logical processor reports about 100%, so multiple busy threads can exceed 100%. A changed start time, decreased counters, a CPU-count change, or a missing task yields no percentage. macOS uses process percentages from ps. Windows joins formatted process performance counters to working sets by PID and can omit unavailable readings. These OS sample windows differ.

The demo uses six fixed rows with synthetic command labels. Try `port 5173`, `:30` or `kill python http`. Port queries prefer an exact match over a prefix. For a matching port, Open localhost and Copy curl come first in Actions. Both are previews in the demo. Neither launches a browser, sends a request nor writes the clipboard. These port actions are absent from live samples. Confirming a demo quit only removes the row until refresh.

### Reviewing a process

On Linux or in the demo, Enter or double-click requests a Quit review. Ctrl+Enter requests Force quit. Check the process name and PID. Cancel with Escape or confirm with the button or a fresh Ctrl+Shift+Enter after the focused review has been fully displayed. The review expires after 30 seconds. Use Command in place of Ctrl on macOS.

Quit sends SIGTERM. Force quit sends SIGKILL and can lose unsaved work. A successful request means the kernel accepted the signal. The panel requests a fresh sample to check the result. macOS and Windows remain read-only pending equivalent support for binding a reviewed task to a stable OS handle.

Linux refuses a pending or failed sample, samples older than a minute, duplicate targets, Silex and its ancestors, known session services, session leaders, children of PID 1 and ambiguous OpenCode servers. The caller and target must have matching non-root user IDs and no effective, inheritable, permitted or ambient capabilities. Identity checks also require consistent group IDs, a plain ASCII name, matching start ticks in both samples and no tracer on the target. The target must pass checks before review and again at confirmation. The reviewed Linux pidfd remains open throughout, which prevents numeric PID reuse from redirecting the signal. There is no fallback to a shell, process group or numeric PID. Policy checks cannot detect every essential service or prevent the same task changing state after the final check.

Tests drive the review with synthetic keyboard events and use fake status records and a mock delivery callback. They never send a signal to a running process.


## Monitor captures

```sh
silex --demo --headless-render monitor.png --headless-mode monitor --headless-monitor spikes
```

| Fixture | Synthetic monitor state |
| --- | --- |
| `spikes` | Seven alternating extrema, critical memory pressure and 9% battery |
| `dense` | Sixty alternating extrema on all four graph channels |
| `desktop` | Standard monitor without battery data |
| `empty` | No samples, sensors or processes |

These fixtures never start a sampling worker. Omit the override for the
standard 60-sample demo with smooth activity and a charging battery.
