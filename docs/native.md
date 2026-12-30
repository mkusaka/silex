# Desktop actions

Type a command title into the launcher and review the selected action before
activating it. Demo mode suppresses these requests. System services and
installed desktop utilities determine availability. Registration in the
catalog does not establish that a device or permission is available.

## Confirmation and focus

Empty Trash, Restart, Shut Down, Log Out, Sleep, Eject All Disks, Restart
Frontmost App, Dismiss Notifications and Open Latest Download show a separate
confirmation screen. Cancel or Escape discards the request. Empty Trash
permanently clears the system trash. Restarting an app can interrupt work.
Save documents and finish transfers first.

On macOS and Windows, use the global shortcut from the application to
restart. The review is bound to that summon, application and command.
Leaving Silex before confirmation invalidates the request. Without the
shortcut or with a missing origin, restart stays unavailable.

On macOS, **Hide All Apps Except Frontmost** uses the same summon origin
on selection and keeps every instance of its bundle visible if already
visible. **Unhide All Apps** only targets hidden apps. Both use AppKit,
exclude the launcher, system services and nested helpers, and report
counts. The restart path checks the captured process and launch time,
requests a normal quit, waits for termination and checks the resolved
bundle identifier before requesting a reopen. It does not automatically
switch to a newly focused app. Run `node src/native/front_mac_mock.cjs`
to verify these paths with simulated AppKit objects.

On Windows, **Hide All Apps Except Frontmost** keeps the summoned
application and other instances of its executable visible. It skips
protected processes, unrelated sessions, other users and already minimized
windows. The reference hides windows entirely. Silex requests minimization
of eligible top-level windows so each remains recoverable from the
taskbar even if Silex quits or loses the reply. The owning process must
have a visible main window and pass the same account and session checks
as Quit All. Each additional window has its own thread and handle check.
Untitled windows, child windows, tool palettes, owned windows, standard
dialogs, shell surfaces and cloaked windows are excluded. This includes
cloaked windows on other virtual desktops.

**Unhide All Apps** restores only minimized windows that this Silex
instance asked to minimize, checked against PID, creation time, window
handle and window thread. No titles or paths are stored for restoration.
Silex cannot distinguish a manual restore followed by another minimize
between observations of the same window. Requests are asynchronous.
Restarting Silex clears the list. The separate **Show Desktop** command
uses the shell and does not populate this list. Run
`powershell.exe -NoProfile -NonInteractive -File src/native/visibility_windows_mock.ps1`
to test selection and stale identity handling with synthetic objects.

Windows restart checks the process start time against the start of review and rejects
other users, other sessions, protected system processes, helper apps,
shells, reparse points and missing or changed main windows. A read handle
keeps the executable open through the relaunch. This check can prevent
some updating or packaged applications from restarting. The OS can still
change files or windows outside these checks.

Restart requests a normal quit and waits up to five seconds. A refused
quit or open save prompt prevents relaunch. Silex does not replay the
original command line or restore a previous document. Test the Windows
policy with `powershell.exe -NoProfile -NonInteractive -File src/native/restart_windows_mock.ps1`.
The mock extracts only the policy functions and uses synthetic process
records and callbacks.

## Platform requirements

| Action | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Audio & Volume | pactl | system_profiler or SwitchAudioSource, plus AppleScript | Windows Core Audio via PowerShell |
| Bluetooth | bluetoothctl | IOBluetooth or blueutil | PowerShell PnP inventory and Settings |
| Camera | FFmpeg V4L2 or desktop camera app | FFmpeg AVFoundation or Photo Booth | FFmpeg DirectShow or Camera application |
| Next Input Device, Next Output Device | pactl, excluding output monitors | SwitchAudioSource | Windows Core Audio via PowerShell |
| Toggle Microphone Mute | pactl or wpctl | Input gain with per-device restore | Windows Core Audio via PowerShell |
| Copy Now Playing | playerctl | Running Music or Spotify | Windows media session |
| Pick Color | Hyprpicker, xcolor, Zenity, KDialog, KColorChooser or Gpick | System color dialog | Windows Forms color dialog |
| Lock Screen, Start Screen Saver | loginctl, xdg-screensaver | System Events, ScreenSaverEngine | Workstation lock, system command |
| Sleep Displays | xset on X11 | pmset | System command |
| Toggle Dark Mode | GNOME color scheme | Appearance preferences | App and system theme settings |
| Toggle Hidden Files | GTK file chooser | Finder shortcut | Explorer settings |
| Keep Awake | systemd-inhibit | caffeinate | Execution state request |
| Show Desktop, Unhide All Apps | wmctrl on X11 | F11 shortcut, AppKit | Shell minimize, tracked restores |
| Hide All Apps Except Frontmost, Restart Frontmost App | Unavailable | AppKit with summon origin | Desktop window APIs |
| Open Trash, Empty Trash | xdg-open and GIO | Finder | Recycle Bin |
| Eject All Disks | Unavailable | Local external removable or ejectable volumes | Removable logical disks |
| Dismiss Notifications | Unavailable | Notification Center actions and close buttons | Unavailable |
| Restart, Shut Down, Sleep, Log Out | systemd, GNOME session | System Events | Windows session commands |
| Copy Latest Download | wl-copy or xclip | Finder file reference | File drop clipboard |
| Open Latest Download | xdg-open | open | Explorer |

The launcher neither installs optional tools nor requests elevated execution.
On macOS, System Events actions can require Accessibility and Automation
permission. Some operating systems apply preferences only after reopening
the relevant app. See [Camera](camera.md) for preview, scanning and capture.
The color dialog returns the selected color as uppercase
hexadecimal. Track copying uses a title and optional artist. The system
clipboard receives these results only after a successful selection.
Opening a desktop application reports when the launch was requested. The
launcher leaves the external app running until the user closes it.
Short-lived provider commands still have a timeout.

On Linux the Audio & Volume panel and both Next Device commands try
`pactl` JSON first. If the list command exits with code 1, older clients
get a second read using the C-locale text list. These clients can also
supply defaults through `pactl info`. The launcher rejects conflicting
names and ignores monitor inputs. A missing default still allows browsing
but prevents cycling. A timeout or malformed JSON never triggers a text
retry. All fallback calls are read-only.

Linux [microphone mute](../src/native/linux_microphone.rs) toggles the
default input with `pactl` and reads its mute state. If the executable is
missing, the command uses `wpctl` and reads the WirePlumber mute flag.
A zero gain alone does not mean muted. A failed toggle or missing
readback never triggers a second toggle. If the state cannot be verified,
the launcher asks the user to check the default input in sound settings.

On Linux, [Pick Color](../src/native/color_picker.rs) follows the desktop
session. Hyprpicker comes first on Wayland when the current Hyprland
instance has a local socket. X11 uses xcolor first when Wayland is
absent. GNOME, Unity, Pantheon and Budgie prefer Zenity before KDialog
and KColorChooser. Other desktops reverse that preference. Gpick is the
last choice. All six tools are optional.

Missing programs and failed backends can fall through to the next choice.
Exit code 1 cancels a dialog, while Hyprpicker uses that status for a
failed attempt. A timeout, permission error, empty successful response or
invalid color stops the request. The launcher accepts up to 128 bytes of
color output per helper and accepts RGB or GTK RGBA values, discarding
opacity. Synthetic tests cover socket and session selection, fixed
arguments, cancellation and fallback without accessing a display.

Keep Awake toggles a dedicated child process. A pipe closes when the
launcher exits, allowing the child to release its request. Availability of
an inhibitor does not override OS power policy.

Download selection scans the user's Downloads directory under HOME or
USERPROFILE. Hidden entries, directories, symlinks, desktop metadata and
common incomplete downloads are excluded. Modification time wins, then the
lexicographically greater filename. Confirm only trusted files. Open checks
that the same file path, modification time and byte count are still selected.
This check does not authenticate a file or prevent a concurrent replacement
after the check. Redirected Downloads folders are not detected.

Send Feedback and Check for Updates open the project's issue form and latest
release page. They do not submit data, install a release or authenticate a
publisher. See [offline staging](updates.md) for digest verification.

## Device panels

The Audio list numbers identical names separately for inputs and outputs,
in device discovery order. Filtering does not renumber them. The dim number
and default check stay visible when a long name is shortened. Assistive
technology receives the direction, full name, number and default status.
The number is for display only. Switching still uses the endpoint identity.

**Audio & Volume** reads the current default devices and available audio
endpoints in a background worker. Search by display name, select an input
or output, drag the volume slider or use the microphone and output mute
controls. The volume strip reports Fixed for devices with no adjustable
percentage. Dragging previews the value and applies it on release. A click
on the speaker toggles mute. Left and Right change volume in five-point
steps. Hold Ctrl (Command on macOS) when the filter has text. Linux
uses the same PulseAudio inventory for device selection and cycling.
Both paths skip monitor sources and endpoints with every port reported
unavailable, while retaining the active device and suspended devices.
An input-only or output-only setup can still list the working direction.
If there is no known default, select a device explicitly before cycling.
The volume actions inside this panel use the same five-point step as the
arrow keys. Root media commands keep the platform’s native step.

Without an installed helper, the macOS panel reads
`system_profiler SPAudioDataType -json` on explicit entry and refresh.
It shows input and output capabilities separately, device transport and
default selections where reported. Enter opens Sound Settings. The panel
keeps system volume and mute controls available. These rows have no
stable UID, so they cannot switch devices directly, become favorites or
produce root commands. Background search skips this profile entirely.
Installing the helper and refreshing enables direct switching.

The macOS panel keeps validated endpoints visible if volume settings
are unavailable. A failed or ambiguous list in one direction does not hide
the working direction. If reading the current default fails, the panel
shows those devices without a default marker. Switching and cycling
still require a fresh successful helper query. If discovery fails without
any usable devices, the panel reports the error.

Direct macOS switching and cycling require a [SwitchAudioSource](https://github.com/deweller/switchaudio-osx)
build with JSON output, numeric device selection and UID fields. Display names
can collide, and the helper accepts substring matches for UID arguments.
Each switch therefore resolves the exact UID against a fresh inventory for
the selected direction and passes its numeric ID with `-i`. It refuses
disconnected endpoints and ambiguous inventories. Hot-plug events can still
race the time between reading the inventory and setting the device.
Matching input and output identities take priority over unique name pairs.
Duplicate names receive an ordinal for display only. Their underlying
provider IDs remain in memory.

Windows uses a short-lived Windows PowerShell process to host a fixed
[Core Audio bridge](../src/native/devices/windows_audio.cs). It needs no
separately installed audio module. The project's Rust safety rules prohibit
the unsafe calls required by the current low-level bindings. The isolated
bridge keeps Core Audio interfaces and policy compatibility code outside
the launcher process. Local restrictions on PowerShell or `Add-Type`
can make the provider unavailable. Use Windows Sound Settings in that case.

The bridge lists active playback and recording endpoints, reads the console
defaults and keeps a missing volume distinct from zero. A COM failure while
listing one direction preserves the opposite direction and readable controls.
If the failure leaves no devices or controls, discovery reports an error.
A positive slider
setting unmutes playback. Microphone toggle uses the default recording
endpoint. A selected device ID is passed in the child environment and
checked against a new inventory in the requested direction. Cycling wraps
within that direction and refuses lists with fewer than two choices.
Switching requests console, multimedia and communications roles in order.
This uses undocumented Windows policy interfaces, including the alternate
Vista layout. A failure partway through can leave roles on different devices.
Refresh and verify defaults in Sound Settings after an error.

Filter hints use the Linux bus or Windows device enumerator where present,
then infer likely transports from endpoint IDs and names. The hints can be
incomplete. Selection always uses endpoint identity.

The Windows mock test compiles the bridge and exercises endpoint choice
and percentage conversion without creating COM objects. An isolated C# 5
compilation and fixture run also passed on Linux with Mono. This does not
verify the COM interfaces, Windows PowerShell compilation or role changes
on a Windows host.

Adapter tests use synthetic discovery responses. They cover duplicate names,
renumbering and disconnects, ambiguous IDs, fixed-volume readings, unknown
Windows endpoint types, and Linux sink routing. They never invoke a device
provider. Actual switching and permissions require device testing.

**Bluetooth** lists paired devices and shows battery readings when the provider
returns them. Linux checks up to 32 addresses through BlueZ. On Linux and
macOS, review either connection change before acting. Windows provides
a read-only inventory and a link to Bluetooth Settings for connection changes.
Names and addresses stay in memory. Refresh repeats discovery after a hardware
change. System Settings remains available if a provider cannot start.

Bluetooth rows show the left and right levels when present. A combined
reading appears only if neither side is available. The case has its own
reading even when the earbuds are missing. The sample AirPods Pro row uses
`L 82% · R 79% · Case 65%`. Like the reference, zero and values above 100
mean unavailable. This rule does not change the valid zero volume setting.

On macOS, root search checks CoreBluetooth authorization first. It skips
Bluetooth entirely unless access was already granted, and skips battery
queries during background discovery. The explicit panel uses `blueutil`
when installed on an absolute PATH entry. Without that helper it reads
paired devices through the public IOBluetooth APIs via JavaScript for
Automation. Opening the panel may prompt for access. Denied or restricted
access blocks the native bridge.

Both paths check a fresh paired inventory for one matching address and the
same connection state before acting. A changed, missing or ambiguous target
requires a refresh. A change can still race the final OS call. A failed
operation is never retried through a second provider. A successful request
still needs a refreshed connection state to confirm it. Run
`node src/native/devices/mock_bluetooth.cjs` to exercise the bridge with
simulated permissions and devices. Hardware compatibility and TCC attribution
for the signed app require a macOS session.

In the panel, an on-demand
`system_profiler SPBluetoothDataType -json` read supplements connected
addresses with main, left, right and case readings. Devices still missing
every reading can use `ioreg` HID battery values matched by device address
or a serial number formatted as the same address. Neither helper can add
a row, select a device by name or change the original switch target.
A failed or oversized response leaves the paired list usable. Linux and
Windows continue to display their providers' combined readings.

Bluetooth rows measure the reported components from the right edge.
A long name truncates before the connection dot. Compact panels keep
left, right and case percentages while omitting gauges when necessary.
Pending operations temporarily replace battery data with the connection
status. The accessible row label includes the visible state and percentages
without a hardware identifier.

Synthetic tests cover duplicate addresses, identical labels, inactive
devices, invalid readings, single versus fractional HID values and missing
provider data. Hardware verification still requires a Mac with paired
accessories. Check both an open and a closed charging case, then disconnect
the accessory and refresh. Avoid sharing provider output containing
addresses, names or serial numbers.

Both panels open only after selecting the corresponding command. Changing a
device queues a fresh snapshot. Escape cancels a pending connection change, dismisses actions, clears the filter
or closes the panel, in that order. Closing a panel drops its receiver. A command already sent to the
OS may still finish. Demo mode never starts discovery or changes a device.
Use `silex --demo --mode audio` or `silex --demo --mode bluetooth` for
interactive sample devices. Volume, mute, defaults and connection changes
stay in memory. Refresh restores the initial sample, and the System Settings
button is hidden. The sample devices have no OS identifiers.

For application removal, see [Uninstall review](uninstall.md).

## Verification

The native module tests validate the catalog and command mappings, confirmation
classification, display color formats, media titles, device cycling, download
ordering and URI encoding. They use disposable files and never dispatch system
actions. A desktop test checks demo suppression and cancelling an armed action.
Interactive native service checks remain necessary on each OS.

### Keyboard navigation and system settings

Use Command on macOS and Ctrl on Linux or Windows. In either panel, **Ctrl+R** refreshes the device list and **Ctrl+K** toggles the action menu. Refresh preserves the selected endpoint when it remains visible. On Windows, activating a live Bluetooth row opens Bluetooth Settings. On Linux and macOS the menu offers Connect or Disconnect for the selected device. Both actions need confirmation.

In Audio, **Ctrl+B** opens Bluetooth, **Ctrl+M** toggles output mute and **Enter** selects the highlighted endpoint. Left and right change volume by five percentage points when the search box is empty. With a query, hold Ctrl as well. The volume keys require an available absolute volume reading. The separate media commands retain their platform-specific volume steps.

**Shift+Enter** selects the output and input together only when exactly one endpoint in each direction has the same display name, ignoring case and surrounding spaces. The available providers expose separate endpoint identifiers. Identical names alone do not prove the endpoints share physical hardware. Silex skips ambiguous pairs. The output change can succeed before an input change fails. Refresh to check both defaults after an error.

On Linux, **System Settings** chooses a fixed application for the desktop session. Plasma tries the audio or Bluetooth module through kcmshell6 then kcmshell5. GNOME and Ubuntu prefer GNOME Control Center. Other desktops try pavucontrol or Blueman Manager first. If a helper executable is missing, the launcher tries the next choice. A failed permission check stops the attempt. Camera application choices are Snapshot, Cheese and Kamoso, with Kamoso first on Plasma. Silex does not install any of these helpers. The settings button remains available on an empty result page, even when enumeration fails.

The Linux helper tests use simulated program starts. egui input tests exercise the shortcuts, paired switching and selection changes on demo endpoints. They cannot establish whether the host has a compatible settings module or whether a specific headset accepts paired changes.

## Device actions and audio favorites

[Device links](links.md) use passive root discovery and open with an
optional text filter. On macOS, Bluetooth rows may be unavailable until
access is granted. The initial lookup cannot request permission.
Use the panel’s explicit refresh action to reload interactively.
Opening a new link discards any previous device confirmation and filter.

Open **Actions** with Ctrl+K or Command+K. Type to filter actions, move
with Up or Down and press Enter. Escape returns to the same device query
and selection. Left and Right edit the action filter without changing volume.
Both device lists support Home, End, Page Up and Page Down. On Windows a
nonempty query keeps plain Home and End for text editing. The selected device stays visible after a refresh or a
connection change. Each Bluetooth connection action opens the same review
as activation in the list. While a connection change is pending, the row
shows progress. The panel reports the state returned by the next snapshot
and distinguishes an unconfirmed change from a successful one.

In Audio, choose **Add to Favorites** to pin the selected input or output.
**Unpin from Favorites** removes its original command key even after a
rename that preserves a unique endpoint identity. The demo keeps edits
in memory. Desktop **Next Input Device** and **Next Output Device** cycle
through currently available favorites in device order, independently per
direction. When no favorite is available for a direction, the existing
system cycle command applies. Standalone system commands have no profile
context and always use that system cycle.

In demo mode, refresh and reopening preserve simulated defaults, volume,
mute and connection status for this launcher only. The Bluetooth settings
action displays its destination without starting a program. Returning to a
device through a Root command checks its current simulated state and still
requires a separate connection review. Filters, selections and confirmations
are reset on reopening. No live snapshot is stored in this demo cache.

The open panel updates the corresponding root command list on successful
refreshes, including switch results. Outstanding older search discoveries
are discarded. Windows Bluetooth stays in Settings and contributes no
live connect or disconnect commands. Synthetic tests cover both activation
paths, stale state, favorite cycling, and profile updates in demo mode.

## Device commands in root search

`Snapshot::commands` derives searchable commands from an existing inventory.
Generation and resolution perform no discovery, switching or connection
requests. Audio outputs precede inputs. The title includes the direction
and device label. Identical labels within a direction get transport tags
when transports differ and an ordinal when the same transport repeats.
A current endpoint carries a Current suffix in the detail.

For live audio endpoints, the command key contains the direction, transport,
`h`, a 32-character lowercase fingerprint and a percent-encoded name.
The fingerprint follows the reference macOS adapter. Hash the UTF-8 prefix
`switchblade:audio-uid:v1:` followed by the provider UID with SHA-256 and
keep the first 16 bytes. The demo lacks OS identifiers and uses the reference
ordinal keys. `Snapshot::resolve_command` accepts a renamed device only when
the direction and fingerprint uniquely match the requested target. A live
device with the same name cannot replace a missing UID.

Each paired Bluetooth device has both Connect and Disconnect commands,
with the applicable action first. The detail shows current connection
state and the combined battery level, falling back to left then right.
The command key includes the requested action and the normalized 12-digit
hexadecimal address. Resolution returns the current device separately
from the requested state, so callers can avoid toggling a connection
that already has the desired state. Device type keywords are inferred
from common names when the provider lacks device class data.

Treat live command keys as private. Audio keys include display names and
Bluetooth keys include hardware addresses. Use only demo keys in public
test reports. Tests exercise synthetic duplicate names, both directions,
non-ASCII labels, renamed devices, stale targets, malformed keys and
connection state changes without starting a device provider.

### Notification Center

Dismiss Notifications requires confirmation. The macOS helper checks
Accessibility trust and resolves Notification Center by its bundle ID
and process identity. It traverses at most 256 elements across the
available windows, to depth six, preferring Clear to Close. A successful
group action skips its descendants. If an explicit dismissal action is
missing, only a close-button subrole or a button labeled Close or Clear
All can qualify for AXPress. Notification text and default actions are
ignored. The returned count measures successful actions, including group
actions, rather than individual messages. Changes during traversal may
leave some notifications visible. The helper has an eight-second limit.

Run `node src/native/notifications_mock.cjs` to test stale ownership,
group handling, depth and count limits, and localized close buttons using
mock controls only.

### External volumes on macOS

Eject All Disks requires a separate confirmation. It obtains a fresh
list of non-hidden volumes. Only a local, explicitly non-internal mount
under the standard Volumes directory with an ejectable or removable flag
and a volume UUID qualifies. Unidentified, nonstandard and network mounts
are skipped. This is more restrictive than the reference's removable
volume filter. The helper rechecks the mount and UUID immediately before
each NSWorkspace request, since a prior ejection may remove multiple
partitions. It never forces an unmount.

The result counts successes, skipped stale mounts and failures. No mount
names or identifiers are returned. Requests can partly succeed before
an error or the 30-second timeout. Verify the volume has disappeared
before disconnecting a device. Run `node src/native/eject_mock.cjs` to
exercise the selection logic with synthetic volumes and a recording sink.

### Microphone gain on macOS

The microphone command reduces input gain to zero through Standard
Additions. It is not a hardware privacy switch. When SwitchAudioSource
is installed, the command checks the exact default input UID before,
during and after the change. Successful reductions retain the previous
gain for up to 16 inputs in memory. Restoring one removes its record.
An unknown device without a saved value, or a system without the optional
helper, uses 75 percent when restoring from zero. No UID or gain is saved
to disk.

The installer does not add the helper. A failed helper read aborts the
operation. Concurrent requests are refused. Gain is rechecked immediately
before the write and read back afterward. A hot-plug event during the
write can still affect the newly selected input. Channel-level Core Audio
mute controls are outside this gain fallback. The Rust fixtures use
synthetic UIDs, level readings and write receipts.
