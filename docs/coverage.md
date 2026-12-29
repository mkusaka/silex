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
accepts two hand-reviewed relationships between views with different labels.

- `OpenSettings` (Switchblade Settings) maps to Preferences.
- `OpenTimers` (Timers & Countdowns) maps to Timers.

Calculator is distinct from Calculator History. Processes and System Monitor
are separate reference actions. No automatic prefix removal or approximate
string matching is used. Platform labels below come from the reference.
All reference actions are included regardless of host OS.

## Inventory snapshot

Reference commit `879c5aacf2e1ba1237c913aee35e36ca29a96b40`.

### MCP tool names

Exact matches (12/24)

`switchblade_config_get`, `switchblade_config_list`, `switchblade_inspect`, `switchblade_quicklinks_add`, `switchblade_quicklinks_list`, `switchblade_quicklinks_remove`, `switchblade_search`, `switchblade_snippets_add`, `switchblade_snippets_list`, `switchblade_snippets_remove`, `switchblade_status`, `switchblade_switch_mode`

Unlisted reference names (12)

`switchblade_active_tab`, `switchblade_config_reset`, `switchblade_config_set`, `switchblade_hide`, `switchblade_import`, `switchblade_logs_tail`, `switchblade_quicklinks_save_active_tab`, `switchblade_quit`, `switchblade_run`, `switchblade_screenshot`, `switchblade_show`, `switchblade_toast`

Additional local names

None

### Launcher commands

Of 111 actions, 0 match by identifier, 11 by title and 2 by reviewed alias. 98 have no corresponding row in the demo inventory.

| Reference action | Local key | Local title | Match |
| --- | --- | --- | --- |
| `EditQuicklinks` | `command:quicklinks` | Quicklinks | title |
| `OpenClipboard` | `command:clipboard` | Clipboard | title |
| `OpenContacts` | `command:contacts` | Contacts | title |
| `OpenEmoji` | `command:emoji` | Emoji | title |
| `OpenSchedule` | `command:schedule` | Schedule | title |
| `OpenSettings` | `command:settings` | Preferences | alias |
| `OpenSnippets` | `command:snippets` | Snippets | title |
| `OpenStorage` | `command:storage` | Storage | title |
| `OpenSystemMonitor` | `command:monitor` | System Monitor | title |
| `OpenTimers` | `command:timers` | Timers | alias |
| `OpenTranslator` | `command:translate` | Translate | title |
| `OpenWeather` | `command:weather` | Weather | title |
| `SearchFiles` | `command:file` | Search Files | title |

Additional local rows

`command:app`, `command:calculator`

Unmapped actions tagged `All` (69)

`AudioNextInput`, `AudioNextOutput`, `AudioToggleMute`, `AudioVolumeDown`, `AudioVolumeUp`, `CheckUpdates`, `CopyLatestDownload`, `CreateSnippet`, `EditAiModel`, `LockScreen`, `LogOut`, `MediaCopyTrack`, `MediaNext`, `MediaPlayPause`, `MediaPrev`, `OpenAudio`, `OpenCalcHistory`, `OpenChat`, `OpenDictionary`, `OpenGif`, `OpenLatestDownload`, `OpenOnboarding`, `OpenPasteDeck`, `OpenProcesses`, `OpenScriptsFolder`, `OpenTrash`, `OpenWidgets`, `PickColor`, `QuitSwitchblade`, `ReindexFiles`, `ReloadApps`, `ReloadScripts`, `ResetAllRanking`, `Restart`, `ScreenOcr`, `SendFeedback`, `ShutDown`, `Sleep`, `ToggleMicMute`, `UnhideItems`, `WindowAlmostMaximize`, `WindowBottomHalf`, `WindowBottomLeftQuarter`, `WindowBottomRightQuarter`, `WindowCenter`, `WindowCenterThird`, `WindowFirstThird`, `WindowFirstTwoThirds`, `WindowLastThird`, `WindowLastTwoThirds`, `WindowLeftHalf`, `WindowMakeLarger`, `WindowMakeSmaller`, `WindowMaximize`, `WindowMaximizeHeight`, `WindowMaximizeWidth`, `WindowMoveDown`, `WindowMoveLeft`, `WindowMoveRight`, `WindowMoveUp`, `WindowNextDisplay`, `WindowPreviousDisplay`, `WindowReasonableSize`, `WindowRestore`, `WindowRightHalf`, `WindowToggleFullscreen`, `WindowTopHalf`, `WindowTopLeftQuarter`, `WindowTopRightQuarter`

Unmapped actions tagged `MacAndWindows` (24)

`Confetti`, `CreateEvent`, `EjectAllDisks`, `EmptyTrash`, `HideOtherApps`, `JoinNextMeeting`, `KeepAwake`, `OpenAppIconStudio`, `OpenBluetooth`, `OpenCamera`, `OpenGlassSettings`, `OpenMenuItems`, `OpenTabs`, `OpenWindows`, `RestartFrontmostApp`, `SaveCurrentPage`, `ShowDesktop`, `SleepDisplays`, `StartScreenSaver`, `ToggleDarkMode`, `ToggleHiddenFiles`, `ToggleMenuBarIcon`, `ToggleSummonHotkey`, `UnhideAllApps`

Unmapped actions tagged `MacOnly` (5)

`DismissNotifications`, `ImportLauncher`, `RestoreSpotlightHotkey`, `SearchScreenshots`, `ToggleDockIcon`
