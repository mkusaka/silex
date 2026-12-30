# Native catalog and activation

The live catalog reads application folders when the launcher starts. Demo data is supplied by the caller.

| Platform | Discovery | Open |
|---|---|---|
| Linux | XDG user and system applications directories, including nested entries | gio launch for desktop entries, xdg-open for documents and web links |
| macOS | User, local and system application directories | System open utility |
| Windows | User and common Start Menu shortcuts, plus packaged Start applications | Explorer |

Linux desktop entries use their unlocalized Name. The first desktop ID wins across XDG roots, including when a user entry hides a system entry. Entries with Hidden or NoDisplay set are omitted. The Linux scan uses
the first unlocalized name and requires a nonempty Exec field. A conflicting
Type or a D-Bus-only entry is excluded. OnlyShowIn and NotShowIn compare
case-sensitive names against the current desktop list when known. TryExec
requires an executable file at the given absolute path or in an absolute
PATH directory. Discovery checks file mode bits without executing the program. Exec values are never interpolated into a shell command. Linux indexes unlocalized GenericName alternatives and Keywords from the
same desktop entry scan. Semicolon and whitespace delimit keywords. Search
metadata does not change the title or activation target.

Linux checks TryExec again on activation and verifies that a declared
working directory is absolute and still exists before handing the entry
to GIO. A directory whose name ends in .desktop opens as a folder. External
GIO and xdg-open launches omit the AppImage runtime variables ARGV0,
APPIMAGE, APPDIR and OWD from the child environment.

macOS retains bundle filenames as display titles.

The macOS live catalog also includes Finder from CoreServices. A canonical
bundle may contribute only once, and Trash entries are excluded. A single
Foundation and AppKit query enriches app rows with display and alternate
names, MDItemKeywords, icon availability and a snapshot of running apps.
Running status matches canonical paths or bundle identifiers, except that
a `fix-` bundle name requires a path match. Icons are checked in the bundle
resources directory. Metadata affects search ranking without changing row
IDs or activation paths. Reload Applications refreshes this snapshot.

Metadata parsing skips symlinked or oversized Info.plist files (over one
MiB), limits the request to 4,096 bundles, and falls back to title-only
matching when the helper fails. No bundle code runs during lookup. Only
the current launcher keeps the enriched fields. Run
`node src/platform/mock_macos.cjs` to exercise the helper with synthetic
Foundation objects. Rust fixtures verify ranking, malformed results and
bundle exclusions.

Windows uses a bounded Get-StartApps query during a live launcher catalog
build. A package family, publisher and application component must be
present in the returned ID. Repeated package IDs are deduplicated
case-insensitively, while different packages may share the same title.
Explorer receives one AppsFolder argument only for an exact package
identity from the current in-memory scan. No namespace items or executable
arguments are accepted from free text. A lookup failure still leaves
ordinary Start Menu shortcuts available. Use Reload Applications or
Reindex Apps & Files after changing installed apps to replace the scan.
Explicit directory scans and demo catalogs do not run the package query.
A shortcut and package entry for the same app can both appear when the
shortcut's package identity is unavailable. Filesystem actions and
process controls are omitted for packaged rows.

Windows Start Menu shortcut discovery filters common maintenance and
documentation labels by word boundaries. For example, it omits
`Uninstall Example`, `Release Notes` and `Example Help` while retaining
`SupportAssist` and `Driver Helper`. This filter reads shortcut filenames
only. It does not resolve target executables or inspect arguments and
does not filter ordinary file-search results.

For per-file handler choice on macOS and Windows see [Open In](open-in.md).

## Reveal a local item

Use Command+Enter on macOS or Ctrl+Enter on Linux and Windows with an
application or file selected. The same command is in Actions. Linux opens
the containing directory. Finder selects the item with `open -R`. Explorer
selects it using `SHOpenFolderAndSelectItems`. For a Windows shortcut the
launcher reads one target and selects it if it exists on a local drive.
An unreadable or missing target leaves the shortcut selected. The launcher
does not execute the file or shortcut arguments. For Squirrel and Velopack
shortcuts to a local `Update.exe`, it recognizes a single executable filename
after `--processStart` or `--processStartAndWait`. It selects the newest
available numeric `app-*` version containing that file, then tries `current`.
If neither contains a match it selects the updater. It skips invalid
filenames and limits enumeration to 256 version directories.
Windows namespace applications and
network paths have no local reveal action. A successful dispatch does not
verify the resulting folder window.

## File discovery

In the active configuration directory create roots.txt with one absolute directory per line. Blank lines, comments starting with # and relative paths are ignored. Restart to rebuild the catalog. The scanner queues subdirectories through depth six, beginning at depth zero, with a combined cap of 10,000 returned entries. Dot files, symlinks and common dependency, build and worktree directories are skipped. Hidden file attributes and reparse points are excluded on Windows. Choose only locations whose contents you want to expose in local search results. Application launchers found in these roots can start programs.

## Automatic catalog refresh

A normal interactive desktop session checks modification times of up to 256
directories in the background every three seconds. Application directories
and configured file roots take priority over the parent directories of
indexed items. The check does not walk directory contents. A new or
removed root also changes its timestamp state. After a change, a quiet
sample schedules a single background scan. Continuous changes trigger a
refresh after five samples. The existing scanner serializes manual and
automatic requests and waits for active editors and reviews before
installing results.

Root keeps row zero selected for a new top hit. A lower selection follows
its stable identity after a rename or a ranking change. Removal keeps the
previous position within the new result range. Automatic updates leave the
current notice alone. Demo, capture, command-line, development, protocol
and automation sessions do not start this worker.

A directory timestamp can miss edits made in place, changes inside an
unindexed subdirectory, and changes outside the bound. Reload Applications
or Reindex Apps & Files handles those cases. Restart after editing the
configured root list. This is a bounded polling implementation. It does
not consume native filesystem event streams.

## Checks

Headless tests use synthetic desktop entries and temporary file trees. Command-construction checks assert a single literal URL argument and reject control characters, unsupported schemes and relative paths. The API returns once the OS utility starts, so a later failure in the associated application is not reported. Native activation, localized metadata, platform-specific default handlers, directory watchers and continuous indexing still need real-session checks.

## Command coverage (P19)

See [all 111 reference actions](command-platforms.md) for the OS-by-OS
review of desktop panels, profile commands and native actions. The table
below details the 67 commands registered by the three native dispatchers.

This matrix describes dispatch code. A named adapter still needs an installed helper, an active session, any required permissions and a compatible device. “Unavailable” means there is no corresponding implementation. The source links and checks below distinguish dispatch coverage from verification on a live desktop.

### Registered actions

The first column contains the exact keys registered in [native](../src/native.rs), [media](../src/media.rs) and [windows](../src/windows.rs). Keys sharing a row use the same family of adapters. The review column describes the separate confirmation gate in `native::requires_confirmation`. Direct activation can still lead to an OS prompt or an additional device selection.

| Keys | Linux | macOS | Windows | Review |
| --- | --- | --- | --- | --- |
| `audio` `audio-next-input` `audio-next-output` | PulseAudio-compatible pactl | system_profiler inventory, SwitchAudioSource for switching | Windows Core Audio via PowerShell | Direct |
| `bluetooth` | bluetoothctl | IOBluetooth or blueutil | PnP inventory and Settings only | Direct |
| `camera` | FFmpeg V4L2 | FFmpeg AVFoundation | FFmpeg DirectShow | Direct |
| `mic-mute` | pactl or wpctl | Input gain with per-device restore | Windows Core Audio via PowerShell | Direct |
| `copy-now-playing` | playerctl metadata | Music or Spotify | Media session | Direct |
| `pick-color` | Hyprpicker, xcolor, Zenity, KDialog, KColorChooser or Gpick | System color dialog | Windows Forms | Direct |
| `sleep-displays` | X11 xset | pmset | Monitor power message | Direct |
| `screen-saver` | xdg-screensaver | ScreenSaverEngine | Screen saver message | Direct |
| `lock-screen` | loginctl | System Events shortcut | LockWorkStation | Direct |
| `dark-mode` | GNOME settings | Appearance preferences | Current user theme settings | Direct |
| `hidden-files` | GTK file chooser | Finder shortcut | Explorer settings | Direct |
| `keep-awake` | systemd-inhibit | caffeinate | Execution state request | Direct |
| `show-desktop` | X11 wmctrl | F11 or System Events | Shell minimize | Direct |
| `unhide-all` | X11 wmctrl | AppKit | Tracked minimized windows | Direct |
| `hide-others` | Unavailable | AppKit with summon origin | Minimize others with summon origin | Direct |
| `open-trash` | xdg-open trash URI | Finder | Recycle Bin | Direct |
| `latest-copy` | wl-copy or xclip URI list | POSIX file reference | Clipboard file drop list | Direct |
| `feedback` | xdg-open | open | Explorer | Direct |
| `check-updates` | Review then xdg-open | Review then open | Review then Explorer | Direct |
| `latest-open` | xdg-open | open | Explorer | Confirm |
| `empty-trash` | GIO | Finder | Clear-RecycleBin | Confirm |
| `restart` `shut-down` | systemctl | System Events | shutdown.exe | Confirm |
| `log-out` | GNOME session | System Events | shutdown.exe | Confirm |
| `sleep` | systemctl suspend | System Events | Windows Forms | Confirm |
| `eject-all` | Unavailable | Local external removable or ejectable volumes | Removable logical disks | Confirm |
| `quit-all-apps` `quit-all-other-apps` | Unavailable | NSRunningApplication termination requests | CloseMainWindow requests | Confirm |
| `restart-frontmost` | Unavailable | AppKit with reviewed summon origin | Reviewed summon target and normal close | Confirm |
| `dismiss-notifications` | Unavailable | Notification Center actions and close buttons | Unavailable | Confirm |
| `play-pause` `next-track` `previous-track` | playerctl MPRIS | Music or Spotify | Shell app command | Direct |
| `volume-up` `volume-down` `toggle-mute` | wpctl | System output volume | Shell app command | Direct |
| `left-half` `right-half` `top-half` `bottom-half` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `first-third` `center-third` `last-third` `first-two-thirds` `last-two-thirds` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `top-left-quarter` `top-right-quarter` `bottom-left-quarter` `bottom-right-quarter` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `maximize` `almost-maximize` `maximize-width` `maximize-height` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `center` `reasonable-size` `make-larger` `make-smaller` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `move-up` `move-down` `move-left` `move-right` | X11, sway, Hyprland | AppKit and System Events | User32 | Direct |
| `restore` | Per-window history | Per-window history | Per-window history | Direct |
| `next-display` `previous-display` | X11 with xrandr, sway, Hyprland | AppKit screens | Windows Forms work areas | Direct |
| `toggle-fullscreen` | Window manager or compositor | Accessibility fullscreen attribute | Maximize or restore | Direct |

Camera preview requires an explicit start. The system camera application can be opened separately. The device switch UI uses [device providers](../src/native/devices.rs). Windows Bluetooth connection changes are delegated to Settings. The feedback and update commands open the repository issue form and release page. They do not send a report or install a release. Opening a download uses a reviewed file choice. See [desktop actions](native.md), [camera](camera.md), [media](media.md) and [window positioning](windows.md).

Bulk quit requests normal shutdown only. Keeping the original foreground application requires a valid capture at summon and matching identity at confirmation. Missing identity cancels the operation.

### Other platform-dependent surfaces

| Surface and source | Linux | macOS | Windows |
| --- | --- | --- | --- |
| [Restore focus](../src/hotkeys/focus.rs) | x11rb window and PID | NSWorkspace running app | Foreground HWND and owning process |
| [Dock, menu bar and Spotlight](../src/shell_prefs.rs) | None of these integrations | AppKit Dock and status item, explicit symbolic shortcut repair | Windows Forms tray only |
| [Launch at login](../src/preferences/login.rs) | Desktop managed | Reviews registration through the bundled Service Management helper and opens Login Items | Reviews and changes owned startup entry, opens Startup Apps |
| [Tabs and menus](../src/browser.rs) | Unavailable | Running browsers and System Events | UI Automation controls exposed by each application |
| [List and activate windows](../src/browser.rs) | X11 wmctrl | System Events | UI Automation |
| [Contacts and calendar](agenda.md) | Local exports | Contacts and Calendar automation | Local Contacts and open classic Outlook |
| [Uninstall review](../src/native/uninstall.rs) | Unavailable | Eligible application bundles only | Unavailable |
| [Monitor](system.md) | procfs including network rates | Process and memory summaries | CIM and process working sets |
| [Local daemon](../src/control.rs) | Unix domain socket | Unix domain socket | [AF_UNIX with private directory checks](../src/control/windows.rs) |

The launch-at-login preference records intent. The OS controls enrollment. Menu access depends on how applications expose accessibility elements. Generic Wayland sessions have no positioning fallback. The uninstall demo is inert and cannot test application removal.

### Evidence and open checks

- [The matrix test](../tests/platform_matrix.rs) matches the key set to all three registries and checks confirmation flags without dispatching anything.
- Native unit tests `registration_is_unique_and_maps_every_static_action` and `confirmation_paths_are_disjoint` cover planning and routing. The first test skips dynamic download choices, selected audio paths and Linux preference lookups. The media test `every_menu_action_is_mapped_without_running_a_process` constructs all 18 OS/action combinations.
- [Window history tests](../src/window_extra.rs) exercise mixed DPI, display removal, cycling, failed changes and undo. They use supplied rectangles. The [Windows daemon tests](../tests/windows.rs) require a Windows runner and exercise a disposable socket directory.
- Live evidence still requires a session on each OS. Record OS version, compositor, installed helpers, permission outcomes and observed effects. Test restoration with an unsaved scratch window, a second monitor and a denied permission. Keep destructive actions out of automated smoke tests. Synthetic captures and passing builds alone cannot establish native behavior.

## Selected application actions

Use the results menu to preview the target, copy a name or path, or
open its containing folder. On macOS and Windows the menu can also
request Hide, Restart, Quit or Force Quit. Review the selected title
and catalog path first. Only a pointer click on the confirmation runs
the request. Escape cancels. Unsaved work may be lost on Force Quit.

macOS resolves a regular running application by its exact bundle path.
Windows resolves a local shortcut and requires one visible process with
the same executable path in the current session. Hide minimizes the main
window. Restart waits for a normal close and reopens the executable
without shortcut arguments. Ambiguous matches fail. Linux desktop
entries do not provide an equivalent running-process identity.

The demo only previews these actions. The tests inspect argument
boundaries, demo isolation and cancellation. They never close a real
application. Native confirmation and matching still need manual checks.
