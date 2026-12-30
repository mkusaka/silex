# Launcher and MCP inventory

Use the current build to compare Silex with [the pinned inventory](reference.json).
The default executable is the debug build. A stale executable reports its own
older inventory, so rebuild after registration changes.

```sh
python3 tools/coverage.py
python3 tools/coverage.py --check
python3 tools/coverage.py --binary target/release/silex --json
```

The default report is Markdown. After reviewing changes, replace the text
under **Inventory snapshot** with that output. The check compares that section
against a fresh report. It fails on drift even when a new tool closes a gap.
The JSON option emits the same classifications for automation.
The check also validates the [reviewed platform matrix](command-platforms.md)
against the pinned command tags, resolved local keys and native routes.

## How to interpret the counts

The script uses a temporary home and asks the demo launcher for MCP
`tools/list` and `ctl commands`. It never activates a command or calls an MCP
tool. A name match does not establish schema, permission, behavior, or
platform compatibility. The inventory omits features available only in other
interfaces. For example, a CLI screenshot action cannot satisfy a missing
MCP screenshot tool.

MCP names must match exactly. For commands, the script compares the reference
`action` with the complete local `key`, then matches exact case-sensitive
titles among remaining rows. Each local row can be used once. The last pass
accepts three hand-reviewed relationships between actions with different labels.

- `OpenSettings` (Switchblade Settings) maps to Preferences.
- `OpenTimers` (Timers & Countdowns) maps to Timers.
- `QuitSwitchblade` maps to Quit Silex.

Calculator is distinct from Calculator History. Processes and System Monitor
are separate reference actions. No automatic prefix removal or approximate
string matching is used. Platform labels below come from the reference.
All reference actions are included regardless of host OS.

## Inventory snapshot

Reference commit `879c5aacf2e1ba1237c913aee35e36ca29a96b40`.

### MCP tool names

Exact matches (24/24)

`switchblade_active_tab`, `switchblade_config_get`, `switchblade_config_list`, `switchblade_config_reset`, `switchblade_config_set`, `switchblade_hide`, `switchblade_import`, `switchblade_inspect`, `switchblade_logs_tail`, `switchblade_quicklinks_add`, `switchblade_quicklinks_list`, `switchblade_quicklinks_remove`, `switchblade_quicklinks_save_active_tab`, `switchblade_quit`, `switchblade_run`, `switchblade_screenshot`, `switchblade_search`, `switchblade_show`, `switchblade_snippets_add`, `switchblade_snippets_list`, `switchblade_snippets_remove`, `switchblade_status`, `switchblade_switch_mode`, `switchblade_toast`

Unlisted reference names (0)

None

Additional local names

None

### Launcher commands

Of 111 actions, 0 match by identifier, 108 by title and 3 by reviewed alias. 0 have no corresponding row in the demo inventory.

| Reference action | Local key | Local title | Match |
| --- | --- | --- | --- |
| `AudioNextInput` | `command:audio-next-input` | Next Input Device | title |
| `AudioNextOutput` | `command:audio-next-output` | Next Output Device | title |
| `AudioToggleMute` | `command:toggle-mute` | Toggle Mute | title |
| `AudioVolumeDown` | `command:volume-down` | Volume Down | title |
| `AudioVolumeUp` | `command:volume-up` | Volume Up | title |
| `CheckUpdates` | `command:check-updates` | Check for Updates | title |
| `Confetti` | `command:confetti` | Confetti | title |
| `CopyLatestDownload` | `command:latest-copy` | Copy Latest Download | title |
| `CreateEvent` | `command:create-event` | Create Event | title |
| `CreateSnippet` | `command:new-snippet` | Create Snippet | title |
| `DismissNotifications` | `command:dismiss-notifications` | Dismiss Notifications | title |
| `EditAiModel` | `command:ai-model` | Set Default AI Command Model | title |
| `EditQuicklinks` | `command:quicklinks` | Quicklinks | title |
| `EjectAllDisks` | `command:eject-all` | Eject All Disks | title |
| `EmptyTrash` | `command:empty-trash` | Empty Trash | title |
| `HideOtherApps` | `command:hide-others` | Hide All Apps Except Frontmost | title |
| `ImportLauncher` | `command:import` | Import from Raycast or Alfred | title |
| `JoinNextMeeting` | `command:join-meeting` | Join Next Meeting | title |
| `KeepAwake` | `command:keep-awake` | Keep Awake | title |
| `LockScreen` | `command:lock-screen` | Lock Screen | title |
| `LogOut` | `command:log-out` | Log Out | title |
| `MediaCopyTrack` | `command:copy-now-playing` | Copy Now Playing | title |
| `MediaNext` | `command:next-track` | Next Track | title |
| `MediaPlayPause` | `command:play-pause` | Play / Pause Media | title |
| `MediaPrev` | `command:previous-track` | Previous Track | title |
| `OpenAppIconStudio` | `command:app-icon` | App Icon | title |
| `OpenAudio` | `command:audio` | Audio & Volume | title |
| `OpenBluetooth` | `command:bluetooth` | Bluetooth | title |
| `OpenCalcHistory` | `command:history` | Calculator History | title |
| `OpenCamera` | `command:camera` | Camera | title |
| `OpenChat` | `command:ai` | Ask AI | title |
| `OpenClipboard` | `command:clipboard` | Clipboard | title |
| `OpenContacts` | `command:contacts` | Contacts | title |
| `OpenDictionary` | `command:dictionary` | Dictionary & Thesaurus | title |
| `OpenEmoji` | `command:emoji` | Emoji | title |
| `OpenGif` | `command:gif` | GIF | title |
| `OpenGlassSettings` | `command:glass` | Glass Settings | title |
| `OpenLatestDownload` | `command:latest-open` | Open Latest Download | title |
| `OpenMenuItems` | `command:menus` | Search Menu Items | title |
| `OpenOnboarding` | `command:tour` | Welcome Tour | title |
| `OpenPasteDeck` | `command:deck` | Paste Deck | title |
| `OpenProcesses` | `command:processes` | Processes | title |
| `OpenSchedule` | `command:schedule` | Schedule | title |
| `OpenScriptsFolder` | `command:scripts-dir` | Open Scripts Folder | title |
| `OpenSettings` | `command:settings` | Preferences | alias |
| `OpenSnippets` | `command:snippets` | Snippets | title |
| `OpenStorage` | `command:storage` | Storage | title |
| `OpenSystemMonitor` | `command:monitor` | System Monitor | title |
| `OpenTabs` | `command:tabs` | Browser Tabs | title |
| `OpenTimers` | `command:timers` | Timers | alias |
| `OpenTranslator` | `command:translate` | Translate | title |
| `OpenTrash` | `command:open-trash` | Open Trash | title |
| `OpenWeather` | `command:weather` | Weather | title |
| `OpenWidgets` | `command:widgets` | Widgets | title |
| `OpenWindows` | `command:windows` | Switch Window | title |
| `PickColor` | `command:pick-color` | Pick Color | title |
| `QuitSwitchblade` | `command:quit` | Quit Silex | alias |
| `ReindexFiles` | `command:reindex` | Reindex Apps & Files | title |
| `ReloadApps` | `command:reload-apps` | Reload Applications | title |
| `ReloadScripts` | `command:reload-scripts` | Reload Scripts | title |
| `ResetAllRanking` | `command:reset-ranking` | Reset All Ranking | title |
| `Restart` | `command:restart` | Restart | title |
| `RestartFrontmostApp` | `command:restart-frontmost` | Restart Frontmost App | title |
| `RestoreSpotlightHotkey` | `command:restore-spotlight` | Restore Spotlight ⌘Space | title |
| `SaveCurrentPage` | `command:save-tab` | Save Current Page as Quicklink | title |
| `ScreenOcr` | `command:ocr` | Screen OCR | title |
| `SearchFiles` | `command:file` | Search Files | title |
| `SearchScreenshots` | `command:screenshots` | Search Screenshots | title |
| `SendFeedback` | `command:feedback` | Send Feedback | title |
| `ShowDesktop` | `command:show-desktop` | Show Desktop | title |
| `ShutDown` | `command:shut-down` | Shut Down | title |
| `Sleep` | `command:sleep` | Sleep | title |
| `SleepDisplays` | `command:sleep-displays` | Sleep Displays | title |
| `StartScreenSaver` | `command:screen-saver` | Start Screen Saver | title |
| `ToggleDarkMode` | `command:dark-mode` | Toggle Dark Mode | title |
| `ToggleDockIcon` | `command:dock-icon` | Toggle Dock Icon | title |
| `ToggleHiddenFiles` | `command:hidden-files` | Toggle Hidden Files | title |
| `ToggleMenuBarIcon` | `command:menu-icon` | Toggle Menu Bar Icon | title |
| `ToggleMicMute` | `command:mic-mute` | Toggle Microphone Mute | title |
| `ToggleSummonHotkey` | `command:shortcut` | Switch Summon Hotkey | title |
| `UnhideAllApps` | `command:unhide-all` | Unhide All Apps | title |
| `UnhideItems` | `command:unhide` | Unhide Hidden Items | title |
| `WindowAlmostMaximize` | `command:window_almost-maximize` | Almost Maximize | title |
| `WindowBottomHalf` | `command:window_bottom-half` | Bottom Half | title |
| `WindowBottomLeftQuarter` | `command:window_bottom-left-quarter` | Bottom-Left Quarter | title |
| `WindowBottomRightQuarter` | `command:window_bottom-right-quarter` | Bottom-Right Quarter | title |
| `WindowCenter` | `command:window_center` | Center | title |
| `WindowCenterThird` | `command:window_center-third` | Center Third | title |
| `WindowFirstThird` | `command:window_first-third` | First Third | title |
| `WindowFirstTwoThirds` | `command:window_first-two-thirds` | First Two Thirds | title |
| `WindowLastThird` | `command:window_last-third` | Last Third | title |
| `WindowLastTwoThirds` | `command:window_last-two-thirds` | Last Two Thirds | title |
| `WindowLeftHalf` | `command:window_left-half` | Left Half | title |
| `WindowMakeLarger` | `command:window_make-larger` | Make Larger | title |
| `WindowMakeSmaller` | `command:window_make-smaller` | Make Smaller | title |
| `WindowMaximize` | `command:window_maximize` | Maximize | title |
| `WindowMaximizeHeight` | `command:window_maximize-height` | Maximize Height | title |
| `WindowMaximizeWidth` | `command:window_maximize-width` | Maximize Width | title |
| `WindowMoveDown` | `command:window_move-down` | Move Down | title |
| `WindowMoveLeft` | `command:window_move-left` | Move Left | title |
| `WindowMoveRight` | `command:window_move-right` | Move Right | title |
| `WindowMoveUp` | `command:window_move-up` | Move Up | title |
| `WindowNextDisplay` | `command:window_next-display` | Next Display | title |
| `WindowPreviousDisplay` | `command:window_previous-display` | Previous Display | title |
| `WindowReasonableSize` | `command:window_reasonable-size` | Reasonable Size | title |
| `WindowRestore` | `command:window_restore` | Restore | title |
| `WindowRightHalf` | `command:window_right-half` | Right Half | title |
| `WindowToggleFullscreen` | `command:window_toggle-fullscreen` | Toggle Fullscreen | title |
| `WindowTopHalf` | `command:window_top-half` | Top Half | title |
| `WindowTopLeftQuarter` | `command:window_top-left-quarter` | Top-Left Quarter | title |
| `WindowTopRightQuarter` | `command:window_top-right-quarter` | Top-Right Quarter | title |

Additional local rows

`command:app`, `command:calculator`, `command:quit-all-apps`, `command:quit-all-other-apps`
