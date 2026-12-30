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

For Hide All Apps Except Frontmost and Restart Frontmost App, switch to the
target window before the countdown ends. The OS resolves the foreground
application at execution time. Another application taking focus can change
the target. Restart asks the target to quit normally and waits up to five
seconds before giving up on the relaunch. It does not replay the original
command line or restore a previous document.

## Platform requirements

| Action | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Audio & Volume | pactl | SwitchAudioSource and AppleScript | AudioDeviceCmdlets module |
| Bluetooth | bluetoothctl | blueutil | PowerShell PnP inventory and Settings |
| Camera | FFmpeg V4L2 or desktop camera app | FFmpeg AVFoundation or Photo Booth | FFmpeg DirectShow or Camera application |
| Next Input Device, Next Output Device | pactl, excluding output monitors | SwitchAudioSource | AudioDeviceCmdlets module |
| Toggle Microphone Mute | wpctl | Input volume toggles between zero and 75 percent | AudioDeviceCmdlets module |
| Copy Now Playing | playerctl | Running Music or Spotify | Windows media session |
| Pick Color | Zenity | System color dialog | Windows Forms color dialog |
| Lock Screen, Start Screen Saver | loginctl, xdg-screensaver | System Events, ScreenSaverEngine | Workstation lock, system command |
| Sleep Displays | xset on X11 | pmset | System command |
| Toggle Dark Mode | GNOME color scheme | Appearance preferences | App and system theme settings |
| Toggle Hidden Files | GTK file chooser | Finder shortcut | Explorer settings |
| Keep Awake | systemd-inhibit | caffeinate | Execution state request |
| Show Desktop, Unhide All Apps | wmctrl on X11 | F11 shortcut, System Events | Shell minimize, undo minimize |
| Hide All Apps Except Frontmost, Restart Frontmost App | Unavailable | System Events, AppKit | Desktop window APIs |
| Open Trash, Empty Trash | xdg-open and GIO | Finder | Recycle Bin |
| Eject All Disks | Unavailable | Finder ejectable disks | Removable logical disks |
| Dismiss Notifications | Unavailable | Notification Center accessibility controls in English | Unavailable |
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
The separate volume buttons call the
same media controls as the launcher commands.

The macOS audio adapter requires a [SwitchAudioSource](https://github.com/deweller/switchaudio-osx)
build with JSON output, numeric device selection and UID fields. Display names
can collide, and the helper accepts substring matches for UID arguments.
Each switch therefore resolves the exact UID against a fresh inventory for
the selected direction and passes its numeric ID with `-i`. It refuses
disconnected endpoints and ambiguous inventories. Hot-plug events can still
race the time between reading the inventory and setting the device.
Matching input and output identities take priority over unique name pairs.
Duplicate names receive an ordinal for display only. Their underlying
provider IDs remain in memory.

Adapter tests use synthetic discovery responses. They cover duplicate names,
renumbering and disconnects, ambiguous IDs, fixed-volume readings, unknown
Windows endpoint types, and Linux sink routing. They never invoke a device
provider. Actual switching and permissions require device testing.

**Bluetooth** lists paired devices and shows battery readings when the provider
returns them. Linux checks up to 32 addresses through BlueZ. On Linux and
macOS, connect directly or review a disconnect before acting. Windows provides
a read-only inventory and a link to Bluetooth Settings for connection changes.
Names and addresses stay in memory. Refresh repeats discovery after a hardware
change. System Settings remains available if a provider cannot start.

Bluetooth rows show the left and right levels when present. A combined
reading appears only if neither side is available. The case has its own
reading even when the earbuds are missing. The sample AirPods Pro row uses
`L 82% · R 79% · Case 65%`. Like the reference, zero and values above 100
mean unavailable. This rule does not change the valid zero volume setting.

On macOS, `blueutil` owns discovery and connection control. An on-demand
`system_profiler SPBluetoothDataType -json` read supplements connected
addresses with main, left, right and case readings. Devices still missing
every reading can use `ioreg` HID battery values matched by device address
or a serial number formatted as the same address. Neither helper can add
a row, select a device by name or change the original switch target.
A failed or oversized response leaves the paired list usable. Linux and
Windows continue to display their providers' combined readings.

Synthetic tests cover duplicate addresses, identical labels, inactive
devices, invalid readings, single versus fractional HID values and missing
provider data. Hardware verification still requires a Mac with paired
accessories. Check both an open and a closed charging case, then disconnect
the accessory and refresh. Avoid sharing provider output containing
addresses, names or serial numbers.

Both panels open only after selecting the corresponding command. Changing a
device queues a fresh snapshot. Escape cancels a pending disconnect, dismisses actions, clears the filter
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

Use Command on macOS and Ctrl on Linux or Windows. In either panel, **Ctrl+R** refreshes the device list and **Ctrl+K** toggles the action menu. Refresh preserves the selected endpoint when it remains visible. On Windows, activating a live Bluetooth row opens Bluetooth Settings. On Linux and macOS the menu offers Connect or Disconnect for the selected device. A disconnect still needs confirmation.

In Audio, **Ctrl+B** opens Bluetooth, **Ctrl+M** toggles output mute and **Enter** selects the highlighted endpoint. Left and right change volume by five percentage points when the search box is empty. With a query, hold Ctrl as well. The volume keys require an available absolute volume reading. The separate media commands retain their platform-specific volume steps.

**Shift+Enter** selects the output and input together only when exactly one endpoint in each direction has the same display name, ignoring case and surrounding spaces. The available providers expose separate endpoint identifiers. Identical names alone do not prove the endpoints share physical hardware. Silex skips ambiguous pairs. The output change can succeed before an input change fails. Refresh to check both defaults after an error.

On Linux, **System Settings** chooses a fixed application for the desktop session. Plasma tries the audio or Bluetooth module through kcmshell6 then kcmshell5. GNOME and Ubuntu prefer GNOME Control Center. Other desktops try pavucontrol or Blueman Manager first. If a helper executable is missing, the launcher tries the next choice. A failed permission check stops the attempt. Camera application choices are Snapshot, Cheese and Kamoso, with Kamoso first on Plasma. Silex does not install any of these helpers. The settings button remains available on an empty result page, even when enumeration fails.

The Linux helper tests use simulated program starts. egui input tests exercise the shortcuts, paired switching and selection changes on demo endpoints. They cannot establish whether the host has a compatible settings module or whether a specific headset accepts paired changes.
