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

Exact matches (15/24)

`switchblade_config_get`, `switchblade_config_list`, `switchblade_config_reset`, `switchblade_config_set`, `switchblade_import`, `switchblade_inspect`, `switchblade_quicklinks_add`, `switchblade_quicklinks_list`, `switchblade_quicklinks_remove`, `switchblade_search`, `switchblade_snippets_add`, `switchblade_snippets_list`, `switchblade_snippets_remove`, `switchblade_status`, `switchblade_switch_mode`

Unlisted reference names (9)

`switchblade_active_tab`, `switchblade_hide`, `switchblade_logs_tail`, `switchblade_quicklinks_save_active_tab`, `switchblade_quit`, `switchblade_run`, `switchblade_screenshot`, `switchblade_show`, `switchblade_toast`

Additional local names

None

### Launcher commands

Of 111 actions, 0 match by identifier, 51 by title and 3 by reviewed alias. 57 have no corresponding row in the demo inventory.

| Reference action | Local key | Local title | Match |
| --- | --- | --- | --- |
| `AudioToggleMute` | `command:toggle-mute` | Toggle Mute | title |
| `AudioVolumeDown` | `command:volume-down` | Volume Down | title |
| `AudioVolumeUp` | `command:volume-up` | Volume Up | title |
| `CreateSnippet` | `command:new-snippet` | Create Snippet | title |
| `EditQuicklinks` | `command:quicklinks` | Quicklinks | title |
| `ImportLauncher` | `command:import` | Import from Raycast or Alfred | title |
| `MediaNext` | `command:next-track` | Next Track | title |
| `MediaPlayPause` | `command:play-pause` | Play / Pause Media | title |
| `MediaPrev` | `command:previous-track` | Previous Track | title |
| `OpenCalcHistory` | `command:history` | Calculator History | title |
| `OpenClipboard` | `command:clipboard` | Clipboard | title |
| `OpenContacts` | `command:contacts` | Contacts | title |
| `OpenEmoji` | `command:emoji` | Emoji | title |
| `OpenOnboarding` | `command:tour` | Welcome Tour | title |
| `OpenPasteDeck` | `command:deck` | Paste Deck | title |
| `OpenProcesses` | `command:processes` | Processes | title |
| `OpenSchedule` | `command:schedule` | Schedule | title |
| `OpenSettings` | `command:settings` | Preferences | alias |
| `OpenSnippets` | `command:snippets` | Snippets | title |
| `OpenStorage` | `command:storage` | Storage | title |
| `OpenSystemMonitor` | `command:monitor` | System Monitor | title |
| `OpenTimers` | `command:timers` | Timers | alias |
| `OpenTranslator` | `command:translate` | Translate | title |
| `OpenWeather` | `command:weather` | Weather | title |
| `QuitSwitchblade` | `command:quit` | Quit Silex | alias |
| `ReindexFiles` | `command:reindex` | Reindex Apps & Files | title |
| `ResetAllRanking` | `command:reset-ranking` | Reset All Ranking | title |
| `SearchFiles` | `command:file` | Search Files | title |
| `ToggleSummonHotkey` | `command:shortcut` | Switch Summon Hotkey | title |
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
| `WindowReasonableSize` | `command:window_reasonable-size` | Reasonable Size | title |
| `WindowRightHalf` | `command:window_right-half` | Right Half | title |
| `WindowTopHalf` | `command:window_top-half` | Top Half | title |
| `WindowTopLeftQuarter` | `command:window_top-left-quarter` | Top-Left Quarter | title |
| `WindowTopRightQuarter` | `command:window_top-right-quarter` | Top-Right Quarter | title |

Additional local rows

`command:app`, `command:calculator`

Unmapped actions tagged `All` (30)

`AudioNextInput`, `AudioNextOutput`, `CheckUpdates`, `CopyLatestDownload`, `EditAiModel`, `LockScreen`, `LogOut`, `MediaCopyTrack`, `OpenAudio`, `OpenChat`, `OpenDictionary`, `OpenGif`, `OpenLatestDownload`, `OpenScriptsFolder`, `OpenTrash`, `OpenWidgets`, `PickColor`, `ReloadApps`, `ReloadScripts`, `Restart`, `ScreenOcr`, `SendFeedback`, `ShutDown`, `Sleep`, `ToggleMicMute`, `UnhideItems`, `WindowNextDisplay`, `WindowPreviousDisplay`, `WindowRestore`, `WindowToggleFullscreen`

Unmapped actions tagged `MacAndWindows` (23)

`Confetti`, `CreateEvent`, `EjectAllDisks`, `EmptyTrash`, `HideOtherApps`, `JoinNextMeeting`, `KeepAwake`, `OpenAppIconStudio`, `OpenBluetooth`, `OpenCamera`, `OpenGlassSettings`, `OpenMenuItems`, `OpenTabs`, `OpenWindows`, `RestartFrontmostApp`, `SaveCurrentPage`, `ShowDesktop`, `SleepDisplays`, `StartScreenSaver`, `ToggleDarkMode`, `ToggleHiddenFiles`, `ToggleMenuBarIcon`, `UnhideAllApps`

Unmapped actions tagged `MacOnly` (4)

`DismissNotifications`, `RestoreSpotlightHotkey`, `SearchScreenshots`, `ToggleDockIcon`
