# Reference commands by platform

This review covers 111 main actions and two synthetic quit commands from [Switchblade 0.1.3](reference.json).
The reference labels apply to the upstream catalog. **All** means Linux,
macOS and Windows, **MacAndWindows** excludes Linux, and **MacOnly** is
specific to macOS. Silex registers the same rows across platforms and can
expose a narrower operation or an unsupported message. Each cell names the
implementation available in the default desktop build. “Unavailable” means
there is no matching adapter. Source links show the implementation path,
without claiming the device, permissions or operating system were tested.

| Action | Silex key | Reference | Linux | macOS | Windows | Source |
| --- | --- | --- | --- | --- | --- | --- |
| `OpenClipboard` | `command:clipboard` | All | History, manual copy and opt-in X11 class filter | History and opt-in source filter | History and opt-in owner filter | [clipboard_os](../src/clipboard_os.rs) |
| `OpenEmoji` | `command:emoji` | All | Bundled emoji search | Bundled emoji search | Bundled emoji search | [emoji](../src/emoji.rs) |
| `OpenCamera` | `command:camera` | MacAndWindows | FFmpeg V4L2 | FFmpeg AVFoundation | FFmpeg DirectShow | [camera](../src/desktop/native_ui/camera.rs) |
| `OpenProcesses` | `command:processes` | All | Procfs and reviewed pidfd actions | Read-only process snapshot | Read-only CIM snapshot | [processes](../src/processes.rs) |
| `OpenWeather` | `command:weather` | All | Local cache and requested forecast | Local cache and requested forecast | Local cache and requested forecast | [forecast](../src/forecast.rs) |
| `OpenSchedule` | `command:schedule` | MacAndWindows | iCalendar files | Calendar automation and files | Open classic Outlook and files | [source](../src/agenda/source.rs) |
| `SearchFiles` | `command:file` | All | Configured roots and xdg-open | Configured roots and open | Configured roots and Explorer | [platform](../src/platform.rs) |
| `OpenChat` | `command:ai` | All | Configured chat provider | Configured chat provider | Configured chat provider | [services_panel](../src/services_panel.rs) |
| `OpenDictionary` | `command:dictionary` | All | Local lookup and optional network providers | Local lookup and optional network providers | Local lookup and optional network providers | [services_panel](../src/services_panel.rs) |
| `OpenTimers` | `command:timers` | All | Local countdowns | Local countdowns | Local countdowns | [countdown](../src/countdown.rs) |
| `OpenTabs` | `command:tabs` | MacAndWindows | Unavailable | Safari and Chromium Apple events | Exposed UI Automation tabs | [browser](../src/browser.rs) |
| `OpenWindows` | `command:windows` | MacAndWindows | X11 wmctrl | System Events windows | UI Automation windows | [browser](../src/browser.rs) |
| `OpenStorage` | `command:storage` | MacOnly | Bounded directory scans | Bounded directory scans | Bounded directory scans | [inspector](../src/inspector.rs) |
| `MediaPlayPause` | `command:play-pause` | All | playerctl MPRIS | Music or Spotify | Shell app command | [media](../src/media.rs) |
| `MediaNext` | `command:next-track` | All | playerctl MPRIS | Music or Spotify | Shell app command | [media](../src/media.rs) |
| `MediaPrev` | `command:previous-track` | All | playerctl MPRIS | Music or Spotify | Shell app command | [media](../src/media.rs) |
| `MediaCopyTrack` | `command:copy-now-playing` | All | playerctl metadata | Music or Spotify | Media session | [native](../src/native.rs) |
| `PickColor` | `command:pick-color` | All | Hyprpicker, xcolor, Zenity, KDialog, KColorChooser or Gpick | System color dialog | Windows Forms | [native](../src/native.rs) |
| `OpenGlassSettings` | `command:glass` | MacAndWindows | Compositor-dependent tint and opacity | Compositor-dependent tint and opacity | Compositor-dependent tint and opacity | [studio](../src/desktop/studio.rs) |
| `OpenWidgets` | `command:widgets` | All | Local widget strip and actions | Local widget strip and actions | Local widget strip and actions | [widgets](../src/widgets.rs) |
| `SleepDisplays` | `command:sleep-displays` | MacAndWindows | X11 xset | pmset | Monitor power message | [native](../src/native.rs) |
| `LockScreen` | `command:lock-screen` | All | loginctl | System Events shortcut | LockWorkStation | [native](../src/native.rs) |
| `StartScreenSaver` | `command:screen-saver` | MacAndWindows | xdg-screensaver | ScreenSaverEngine | Screen saver message | [native](../src/native.rs) |
| `ToggleDarkMode` | `command:dark-mode` | MacAndWindows | GNOME settings | Appearance preferences | Current user theme settings | [native](../src/native.rs) |
| `EmptyTrash` | `command:empty-trash` | MacAndWindows | GIO | Finder | Clear-RecycleBin | [native](../src/native.rs) |
| `ReindexFiles` | `command:reindex` | All | Rebuild catalog and configured file roots | Rebuild catalog and configured file roots | Rebuild catalog and configured file roots | [lib](../src/lib.rs) |
| `ReloadApps` | `command:reload-apps` | All | XDG desktop entries | Application bundles | Start Menu shortcuts | [platform](../src/platform.rs) |
| `ResetAllRanking` | `command:reset-ranking` | All | Review and reset learned scores | Review and reset learned scores | Review and reset learned scores | [preferences](../src/preferences.rs) |
| `UnhideItems` | `command:unhide` | All | Profile visibility settings | Profile visibility settings | Profile visibility settings | [desktop](../src/desktop.rs) |
| `OpenAudio` | `command:audio` | All | PulseAudio-compatible pactl | system_profiler inventory, SwitchAudioSource for switching | Windows Core Audio via PowerShell | [devices](../src/native/devices.rs) |
| `OpenBluetooth` | `command:bluetooth` | MacAndWindows | bluetoothctl | IOBluetooth or blueutil | PnP inventory and Settings only | [devices](../src/native/devices.rs) |
| `AudioToggleMute` | `command:toggle-mute` | All | wpctl | System output volume | Shell app command | [media](../src/media.rs) |
| `AudioVolumeUp` | `command:volume-up` | All | wpctl | System output volume | Shell app command | [media](../src/media.rs) |
| `AudioVolumeDown` | `command:volume-down` | All | wpctl | System output volume | Shell app command | [media](../src/media.rs) |
| `AudioNextOutput` | `command:audio-next-output` | All | PulseAudio-compatible pactl | system_profiler inventory, SwitchAudioSource for switching | Windows Core Audio via PowerShell | [native](../src/native.rs) |
| `AudioNextInput` | `command:audio-next-input` | All | PulseAudio-compatible pactl | system_profiler inventory, SwitchAudioSource for switching | Windows Core Audio via PowerShell | [native](../src/native.rs) |
| `ScreenOcr` | `command:ocr` | All | Tesseract with interactive Wayland or X11 region pickers | Tesseract with screencapture | Tesseract with Windows Forms region picker | [vision](../src/vision.rs) |
| `OpenSnippets` | `command:snippets` | All | Local snippet editor | Local snippet editor | Local snippet editor | [editor](../src/editor.rs) |
| `CreateSnippet` | `command:new-snippet` | All | Open blank snippet editor | Open blank snippet editor | Open blank snippet editor | [editor](../src/editor.rs) |
| `OpenPasteDeck` | `command:deck` | All | Compose and copy queue | Queue and guarded paste | Queue and guarded paste | [deck](../src/deck.rs) |
| `ImportLauncher` | `command:import` | MacOnly | Local export preview and import | Local export preview and import | Local export preview and import | [import_panel](../src/import_panel.rs) |
| `EditQuicklinks` | `command:quicklinks` | All | Template editor and OS opener | Template editor and OS opener | Template editor and OS opener | [editor](../src/editor.rs) |
| `SaveCurrentPage` | `command:save-tab` | MacAndWindows | Unavailable | Active Safari or Chromium page | Recognized address bar | [browser](../src/browser.rs) |
| `OpenScriptsFolder` | `command:scripts-dir` | All | xdg-open scripts directory | open scripts directory | Explorer scripts directory | [desktop](../src/desktop.rs) |
| `ReloadScripts` | `command:reload-scripts` | All | Local scripts catalog rescan | Local scripts catalog rescan | Local scripts catalog rescan | [scripts](../src/scripts.rs) |
| `ToggleSummonHotkey` | `command:shortcut` | MacAndWindows | Preset unavailable, custom shortcut in Settings | Toggle Command/Option+Space if free | Toggle Ctrl/Alt+Space if free | [summon](../src/hotkeys/summon/presets.rs) |
| `RestoreSpotlightHotkey` | `command:restore-spotlight` | MacOnly | Unavailable | Symbolic hotkey preferences | Unavailable | [shell_prefs](../src/shell_prefs.rs) |
| `ToggleDockIcon` | `command:dock-icon` | MacOnly | Unavailable | AppKit activation policy | Unavailable | [shell_prefs](../src/shell_prefs.rs) |
| `ToggleMenuBarIcon` | `command:menu-icon` | MacAndWindows | Unavailable | AppKit status item | Windows Forms tray | [shell_prefs](../src/shell_prefs.rs) |
| `OpenAppIconStudio` | `command:app-icon` | MacAndWindows | egui viewport icon | Viewport and Dock icons | egui viewport icon | [shell_prefs](../src/shell_prefs.rs) |
| `CopyLatestDownload` | `command:latest-copy` | All | wl-copy or xclip URI list | POSIX file reference | Clipboard file drop list | [native](../src/native.rs) |
| `OpenLatestDownload` | `command:latest-open` | All | xdg-open | open | Explorer | [native](../src/native.rs) |
| `OpenSettings` | `command:settings` | All | Preferences and typed settings | Preferences and typed settings | Preferences and typed settings | [preferences](../src/preferences.rs) |
| `OpenOnboarding` | `command:tour` | All | Interactive welcome tour | Interactive welcome tour | Interactive welcome tour | [desktop](../src/desktop.rs) |
| `CheckUpdates` | `command:check-updates` | All | Review then xdg-open | Review then open | Review then Explorer | [updates](../src/desktop/native_ui/updates.rs) |
| `Confetti` | `command:confetti` | MacAndWindows | wgpu in panel | wgpu overlay or panel | wgpu overlay or panel | [studio](../src/desktop/studio.rs) |
| `SendFeedback` | `command:feedback` | All | xdg-open | open | Explorer | [native](../src/native.rs) |
| `QuitAllApps` | `command:quit-all-apps` | MacAndWindows | Unavailable | NSRunningApplication termination requests | CloseMainWindow requests | [native](../src/native/quit.rs) |
| `QuitAllOtherApps` | `command:quit-all-other-apps` | MacAndWindows | Unavailable | NSRunningApplication termination requests | CloseMainWindow requests | [native](../src/native/quit.rs) |
| `QuitSwitchblade` | `command:quit` | All | Request viewport close | Request viewport close | Request viewport close | [desktop](../src/desktop.rs) |
| `Restart` | `command:restart` | All | systemctl | System Events | shutdown.exe | [native](../src/native.rs) |
| `ShutDown` | `command:shut-down` | All | systemctl | System Events | shutdown.exe | [native](../src/native.rs) |
| `LogOut` | `command:log-out` | All | GNOME session | System Events | shutdown.exe | [native](../src/native.rs) |
| `Sleep` | `command:sleep` | All | systemctl suspend | System Events | Windows Forms | [native](../src/native.rs) |
| `EjectAllDisks` | `command:eject-all` | MacAndWindows | Unavailable | Local external removable or ejectable volumes | Removable logical disks | [native](../src/native.rs) |
| `ToggleMicMute` | `command:mic-mute` | All | pactl or wpctl | Input gain with per-device restore | Windows Core Audio via PowerShell | [native](../src/native.rs) |
| `KeepAwake` | `command:keep-awake` | MacAndWindows | systemd-inhibit | caffeinate | Execution state request | [native](../src/native.rs) |
| `ToggleHiddenFiles` | `command:hidden-files` | MacAndWindows | GTK file chooser | Finder shortcut | Explorer settings | [native](../src/native.rs) |
| `ShowDesktop` | `command:show-desktop` | MacAndWindows | X11 wmctrl | F11 or System Events | Shell minimize | [native](../src/native.rs) |
| `HideOtherApps` | `command:hide-others` | MacAndWindows | Unavailable | AppKit with summon origin | Minimize others with summon origin | [native](../src/native.rs) |
| `UnhideAllApps` | `command:unhide-all` | MacAndWindows | X11 wmctrl | AppKit | Tracked minimized windows | [native](../src/native.rs) |
| `RestartFrontmostApp` | `command:restart-frontmost` | MacAndWindows | Unavailable | AppKit with reviewed summon origin | Reviewed summon target and normal close | [native](../src/native.rs) |
| `DismissNotifications` | `command:dismiss-notifications` | MacOnly | Unavailable | Notification Center actions and close buttons | Unavailable | [native](../src/native.rs) |
| `OpenTrash` | `command:open-trash` | All | xdg-open trash URI | Finder | Recycle Bin | [native](../src/native.rs) |
| `OpenMenuItems` | `command:menus` | MacAndWindows | Unavailable | System Events menu leaves | Invokable UI Automation entries | [browser](../src/browser.rs) |
| `JoinNextMeeting` | `command:join-meeting` | MacAndWindows | Local invitation links | Calendar exports or automation | Calendar exports or open Outlook | [agenda](../src/agenda.rs) |
| `CreateEvent` | `command:create-event` | MacAndWindows | Local iCalendar file and OS handoff | Local file or reviewed Calendar write | Local file or reviewed classic Outlook appointment | [agenda](../src/agenda.rs) |
| `OpenCalcHistory` | `command:history` | All | Local calculations log | Local calculations log | Local calculations log | [calc_history](../src/calc_history.rs) |
| `WindowLeftHalf` | `command:window_left-half` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowRightHalf` | `command:window_right-half` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowTopHalf` | `command:window_top-half` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowBottomHalf` | `command:window_bottom-half` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowFirstThird` | `command:window_first-third` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowCenterThird` | `command:window_center-third` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowLastThird` | `command:window_last-third` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowFirstTwoThirds` | `command:window_first-two-thirds` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowLastTwoThirds` | `command:window_last-two-thirds` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowTopLeftQuarter` | `command:window_top-left-quarter` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowTopRightQuarter` | `command:window_top-right-quarter` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowBottomLeftQuarter` | `command:window_bottom-left-quarter` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowBottomRightQuarter` | `command:window_bottom-right-quarter` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMaximize` | `command:window_maximize` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowAlmostMaximize` | `command:window_almost-maximize` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMaximizeWidth` | `command:window_maximize-width` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMaximizeHeight` | `command:window_maximize-height` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowCenter` | `command:window_center` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowReasonableSize` | `command:window_reasonable-size` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowRestore` | `command:window_restore` | All | Per-window history | Per-window history | Per-window history | [window_extra](../src/window_extra.rs) |
| `WindowNextDisplay` | `command:window_next-display` | All | X11 with xrandr, sway, Hyprland | AppKit screens | Windows Forms work areas | [windows](../src/windows.rs) |
| `WindowPreviousDisplay` | `command:window_previous-display` | All | X11 with xrandr, sway, Hyprland | AppKit screens | Windows Forms work areas | [windows](../src/windows.rs) |
| `WindowMakeLarger` | `command:window_make-larger` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMakeSmaller` | `command:window_make-smaller` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMoveUp` | `command:window_move-up` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMoveDown` | `command:window_move-down` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMoveLeft` | `command:window_move-left` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowMoveRight` | `command:window_move-right` | All | X11, sway, Hyprland | AppKit and System Events | User32 | [windows](../src/windows.rs) |
| `WindowToggleFullscreen` | `command:window_toggle-fullscreen` | All | Window manager or compositor | Accessibility fullscreen attribute | Maximize or restore | [windows](../src/windows.rs) |
| `OpenContacts` | `command:contacts` | MacAndWindows | vCard files | Contacts automation and files | Local Contacts directory and files | [source](../src/agenda/source.rs) |
| `OpenSystemMonitor` | `command:monitor` | All | procfs and network counters | Process and memory estimates | CIM and working sets | [system](../src/system.rs) |
| `OpenTranslator` | `command:translate` | All | Explicit provider request | Explicit provider request | Explicit provider request | [translate_panel](../src/translate_panel.rs) |
| `EditAiModel` | `command:ai-model` | All | Configured model selector | Configured model selector | Configured model selector | [services_panel](../src/services_panel.rs) |
| `OpenGif` | `command:gif` | All | Local gallery, copy and export | Local gallery and guarded file paste | Local gallery and guarded file paste | [services_panel](../src/services_panel.rs) |
| `SearchScreenshots` | `command:screenshots` | MacOnly | Selected image folder | Folder or Spotlight | Selected image folder | [vision](../src/vision.rs) |

## Gaps and scope

The 111 main actions comprise 79 All, 26 MacAndWindows and six MacOnly
entries, covering 295 action and OS combinations. The two synthetic
MacAndWindows quit rows add four more combinations. This is a source
inventory. A route can open a settings panel, require another application,
or support only part of the upstream operation. Applications and Calculator
in [the demo inventory](coverage.md) have no upstream action in this list.

**Linux** has twelve unavailable routes. Browser tabs, saving the active page,
application menus, ejecting all disks, hiding other apps, restarting the
foreground app, quitting all apps, quitting all except the foreground app,
dismissing notifications, a tray icon, Dock visibility and
Spotlight repair have no Linux adapter. Window listing requires X11.
Positioning also supports sway and Hyprland. Native shortcut registration
and focus restoration require X11. A compositor binding for `silex --show`
can request visibility without supplying the previous X11 window identity.
History recording and timed paste have no Linux
adapter. Files and plain text can still be copied explicitly.

**Windows** has no Dock, Spotlight repair or dismiss-notifications adapter.
Bluetooth uses the system panel for connection changes. UI Automation can
only act on controls applications actually expose. Read-only Outlook access
requires an already running classic Outlook session.

**macOS** has a route for every listed action. Browser and menu commands
depend on supported applications and Accessibility or Automation permission.
Notification dismissal prefers Accessibility actions and close-button roles, with English button labels as a fallback. The
calendar and contact readers use app automation. Storage and import use
explicit local paths.

[Process control](system.md#reviewing-a-process) requires Linux pidfds.
Other platforms support inspection. Glass tint and opacity depend on the
compositor. Check for Updates reports the build and links to releases.
See [native actions](native.md), [window handling](windows.md),
[clipboard](clipboard.md), [OCR](vision.md) and [calendar and contacts](agenda.md)
for permission, helper and file requirements.

## Shortcut and focus requirements

The [preset command](../src/hotkeys/summon/presets.rs) needs an active
listener. It cannot displace another application's shortcut or disable
Spotlight. The separate macOS Spotlight repair action requires an
explicit click. Welcome saves the next startup preference. The shortcut
editor attempts immediate registration with an active listener.
The [Windows key mapping](settings.md#recording-and-key-names) explains
why a native Ctrl label uses the portable Command bit.

[Item registration](../src/hotkeys/summon/items.rs) covers eligible
applications, launcher views and supported macOS device commands.
Registration can fail independently for each item. Recording temporarily
releases item bindings while keeping the summon key. Startup and Settings
edits request registrations. A separately edited profile is not watched.

On Windows and macOS, operations such as Hide Other Apps and Restart
Frontmost App require a valid [summon origin](../src/hotkeys/summon.rs).
Opening the panel via a tray command or an item shortcut does not supply
that identity. Focus loss can invalidate it before the action is confirmed.
Use the [isolated native checks](settings.md#isolated-native-shortcut-checks)
to verify registration and focus without invoking those operations.

## Maintaining the review

Run `python3 tools/coverage.py --check --binary PATH` against a current
Silex build. It compares the action and platform tags with
[reference.json](reference.json), resolves local keys through the same
one-to-one matching used by the inventory, checks each linked Rust source
exists, and requires exact OS descriptions for the 67 commands in the
[native action table](platform.md). Update both tables when an adapter
changes. Recheck narrowed behavior in this section even when titles and
keys are unchanged.

The check never executes the actions. The desktop test
`every_reference_command_activates_and_draws_in_an_isolated_demo` separately
activates all 111 rows with synthetic state and suppressed OS effects.
Neither check establishes what happens on a real user's desktop.
