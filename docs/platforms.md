# Command discovery and routing

The P19 inventory joins the 111 main actions and two synthetic quit commands
from Switchblade 0.1.3. The [OS matrix](command-platforms.md) describes
Silex adapters. The OS column here describes which commands the reference
advertises. Together they cover 295 main action and OS combinations
plus four synthetic quit combinations. Permissions, required applications
and connected devices can affect what works on a particular machine.

The [discovery catalog](../src/control/offline/discovery.tsv) assigns each
ID one policy across platforms. The [command list](../src/control/offline/commands.tsv)
determines visibility on each OS. The last numeric column counts adapter
cells marked **Unavailable** across the full 113-row matrix, including
commands outside that platform’s reference inventory. It is independent of
the policy counts. An available adapter may have narrower behavior.

## Link handling

Live `switchblade://command/ID` requests must pass the platform check.
This applies to direct launches, control requests and explicit local
`run-link` requests. The `silex://` scheme also reaches portable routes
outside the reference OS list. Demo lookup permits every OS mask.
The same link policy still applies in each case. A denied command
contributes to discovery counts and grants no activation path by URL.

- `open` selects a built-in destination. Clipboard and Paste Deck require
  a direct desktop link. A camera or speed test link stops at a landing page.
- `stage` selects a visible built-in row for the user to activate. The
  command can still require confirmation.
- `run` requires an explicit local `run-link` invocation. Neither the
  desktop URL handler nor control requests run these actions.
- `deny` supplies no command URL. This includes opening the latest
  download and both synthetic quit commands.

See [link behavior](links.md) for the desktop and control paths.
The Rust dispatch column comes from the [command action regression test](../src/profile_migration/command_actions.rs).
It identifies the original launcher action. For example, `Reviewed` means
the native action requires confirmation. An open destination can select
a different panel or enter a draft instead of invoking the launcher action.
An arrow shows the containing launcher mode followed by the requested
overlay or editor action. For example, `clipboard` → `deck` opens the
clipboard queue. The `app_icon` command selects the icon picker in `shell`.

## Checking changes

Run `python3 -B tools/command_platforms.py` from the repository root.
It reads checked-in inputs only. It does not compile code, launch the
application or call OS adapters. After reviewing any intentional change,
run it with `--write` and review the table diff. The separate
[coverage check](coverage.md) compares the saved inventory to a built
demo. Running the Rust tests is still necessary to verify dispatch behavior.

## Checked inventory

| Reference discovery | IDs | Open | Stage | Run | Deny | Unavailable in full matrix |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Linux | 79 | 21 | 18 | 39 | 1 | 12 |
| macOS | 113 | 33 | 31 | 46 | 3 | 0 |
| Windows | 107 | 31 | 27 | 46 | 3 | 3 |

| Command ID | Local key | Reference OS | Policy | Rust dispatch | Open destination |
| --- | --- | --- | --- | --- | --- |
| `cmd:app_icon` | `command:app-icon` | macOS, Windows | `open` | Shell | `shell` |
| `cmd:audio` | `command:audio` | All | `open` | Desktop | `root` → `audio` |
| `cmd:audio_mute` | `command:toggle-mute` | All | `run` | Media | — |
| `cmd:audio_next_input` | `command:audio-next-input` | All | `run` | Desktop | — |
| `cmd:audio_next_output` | `command:audio-next-output` | All | `run` | Desktop | — |
| `cmd:audio_vol_down` | `command:volume-down` | All | `run` | Media | — |
| `cmd:audio_vol_up` | `command:volume-up` | All | `run` | Media | — |
| `cmd:bluetooth` | `command:bluetooth` | macOS, Windows | `open` | Desktop | `root` → `bluetooth` |
| `cmd:calc_history` | `command:history` | All | `open` | View | `history` |
| `cmd:camera` | `command:camera` | macOS, Windows | `open` | Desktop | `root` → `camera` |
| `cmd:chat` | `command:ai` | All | `open` | View | `ai` |
| `cmd:clipboard` | `command:clipboard` | All | `open` | View | `clipboard` |
| `cmd:confetti` | `command:confetti` | macOS, Windows | `run` | Celebrate | — |
| `cmd:contacts` | `command:contacts` | macOS, Windows | `open` | View | `contacts` |
| `cmd:copy_latest_download` | `command:latest-copy` | All | `stage` | Desktop | — |
| `cmd:create_event` | `command:create-event` | macOS, Windows | `open` | View | `create-event` |
| `cmd:create_snippet` | `command:new-snippet` | All | `open` | Shortcut | `snippets` → `new-snippet` |
| `cmd:dark_mode` | `command:dark-mode` | macOS, Windows | `run` | Desktop | — |
| `cmd:default_ai_model` | `command:ai-model` | All | `open` | View | `ai-model` |
| `cmd:dictionary` | `command:dictionary` | All | `open` | View | `dictionary` |
| `cmd:dismiss_notifications` | `command:dismiss-notifications` | macOS | `stage` | Reviewed | — |
| `cmd:edit_quicklinks` | `command:quicklinks` | All | `open` | View | `quicklinks` |
| `cmd:eject_disks` | `command:eject-all` | macOS, Windows | `stage` | Reviewed | — |
| `cmd:emoji` | `command:emoji` | All | `open` | View | `emoji` |
| `cmd:empty_trash` | `command:empty-trash` | macOS, Windows | `stage` | Reviewed | — |
| `cmd:gif` | `command:gif` | All | `open` | View | `gif` |
| `cmd:glass_settings` | `command:glass` | macOS, Windows | `open` | View | `glass` |
| `cmd:hidden_files` | `command:hidden-files` | macOS, Windows | `run` | Desktop | — |
| `cmd:hide_other_apps` | `command:hide-others` | macOS, Windows | `run` | Desktop | — |
| `cmd:import_launcher` | `command:import` | macOS | `stage` | View | — |
| `cmd:join_next_meeting` | `command:join-meeting` | macOS, Windows | `stage` | View | — |
| `cmd:keep_awake` | `command:keep-awake` | macOS, Windows | `run` | Desktop | — |
| `cmd:lock_screen` | `command:lock-screen` | All | `stage` | Desktop | — |
| `cmd:log_out` | `command:log-out` | All | `stage` | Reviewed | — |
| `cmd:media_copy` | `command:copy-now-playing` | All | `stage` | Desktop | — |
| `cmd:media_next` | `command:next-track` | All | `run` | Media | — |
| `cmd:media_play_pause` | `command:play-pause` | All | `run` | Media | — |
| `cmd:media_prev` | `command:previous-track` | All | `run` | Media | — |
| `cmd:menu_items` | `command:menus` | macOS, Windows | `open` | View | `menus` |
| `cmd:mic_mute` | `command:mic-mute` | All | `stage` | Desktop | — |
| `cmd:onboarding` | `command:tour` | All | `open` | View | `tour` |
| `cmd:open_latest_download` | `command:latest-open` | All | `deny` | Reviewed | — |
| `cmd:open_scripts` | `command:scripts-dir` | All | `stage` | ScriptsDir | — |
| `cmd:open_trash` | `command:open-trash` | All | `stage` | Desktop | — |
| `cmd:paste_deck` | `command:deck` | All | `open` | Shortcut | `clipboard` → `deck` |
| `cmd:pick_color` | `command:pick-color` | All | `stage` | Desktop | — |
| `cmd:processes` | `command:processes` | All | `open` | View | `processes` |
| `cmd:quit` | `command:quit` | All | `stage` | Quit | — |
| `cmd:quit-all-apps` | `command:quit-all-apps` | macOS, Windows | `deny` | Reviewed | — |
| `cmd:quit-all-other-apps` | `command:quit-all-other-apps` | macOS, Windows | `deny` | Reviewed | — |
| `cmd:reindex_files` | `command:reindex` | All | `run` | Reload | — |
| `cmd:reload_apps` | `command:reload-apps` | All | `run` | Reload | — |
| `cmd:reload_scripts` | `command:reload-scripts` | All | `stage` | Reload | — |
| `cmd:reset_all_ranking` | `command:reset-ranking` | All | `stage` | Shortcut | — |
| `cmd:restart` | `command:restart` | All | `stage` | Reviewed | — |
| `cmd:restart_frontmost_app` | `command:restart-frontmost` | macOS, Windows | `stage` | Reviewed | — |
| `cmd:restore_spotlight_hotkey` | `command:restore-spotlight` | macOS | `stage` | Shell | — |
| `cmd:save_current_page` | `command:save-tab` | macOS, Windows | `stage` | View | — |
| `cmd:schedule` | `command:schedule` | macOS, Windows | `open` | View | `schedule` |
| `cmd:screen_ocr` | `command:ocr` | All | `stage` | View | — |
| `cmd:screen_saver` | `command:screen-saver` | macOS, Windows | `stage` | Desktop | — |
| `cmd:search_files` | `command:file` | All | `open` | View | `file` |
| `cmd:search_screenshots` | `command:screenshots` | macOS | `open` | View | `screenshots` |
| `cmd:send_feedback` | `command:feedback` | All | `stage` | Desktop | — |
| `cmd:settings` | `command:settings` | All | `open` | View | `settings` |
| `cmd:show_desktop` | `command:show-desktop` | macOS, Windows | `run` | Desktop | — |
| `cmd:shut_down` | `command:shut-down` | All | `stage` | Reviewed | — |
| `cmd:sleep` | `command:sleep` | All | `stage` | Reviewed | — |
| `cmd:sleep_displays` | `command:sleep-displays` | macOS, Windows | `stage` | Desktop | — |
| `cmd:snippets` | `command:snippets` | All | `open` | View | `snippets` |
| `cmd:storage` | `command:storage` | macOS | `open` | View | `storage` |
| `cmd:system_monitor` | `command:monitor` | All | `open` | View | `monitor` |
| `cmd:tabs` | `command:tabs` | macOS, Windows | `open` | View | `tabs` |
| `cmd:timers` | `command:timers` | All | `open` | View | `timers` |
| `cmd:toggle_dock_icon` | `command:dock-icon` | macOS | `stage` | Shell | — |
| `cmd:toggle_menu_bar_icon` | `command:menu-icon` | macOS, Windows | `stage` | Shell | — |
| `cmd:toggle_summon_hotkey` | `command:shortcut` | macOS, Windows | `stage` | Shortcut | — |
| `cmd:translate` | `command:translate` | All | `open` | View | `translate` |
| `cmd:unhide_apps` | `command:unhide-all` | macOS, Windows | `run` | Desktop | — |
| `cmd:unhide_items` | `command:unhide` | All | `stage` | Unhide | — |
| `cmd:update_check` | `command:check-updates` | All | `stage` | Desktop | — |
| `cmd:weather` | `command:weather` | All | `open` | View | `weather` |
| `cmd:widgets` | `command:widgets` | All | `open` | View | `widgets` |
| `cmd:window_almost_maximize` | `command:window_almost-maximize` | All | `run` | Layout | — |
| `cmd:window_bottom_half` | `command:window_bottom-half` | All | `run` | Layout | — |
| `cmd:window_bottom_left_quarter` | `command:window_bottom-left-quarter` | All | `run` | Layout | — |
| `cmd:window_bottom_right_quarter` | `command:window_bottom-right-quarter` | All | `run` | Layout | — |
| `cmd:window_center` | `command:window_center` | All | `run` | Layout | — |
| `cmd:window_center_third` | `command:window_center-third` | All | `run` | Layout | — |
| `cmd:window_first_third` | `command:window_first-third` | All | `run` | Layout | — |
| `cmd:window_first_two_thirds` | `command:window_first-two-thirds` | All | `run` | Layout | — |
| `cmd:window_last_third` | `command:window_last-third` | All | `run` | Layout | — |
| `cmd:window_last_two_thirds` | `command:window_last-two-thirds` | All | `run` | Layout | — |
| `cmd:window_left_half` | `command:window_left-half` | All | `run` | Layout | — |
| `cmd:window_make_larger` | `command:window_make-larger` | All | `run` | Layout | — |
| `cmd:window_make_smaller` | `command:window_make-smaller` | All | `run` | Layout | — |
| `cmd:window_maximize` | `command:window_maximize` | All | `run` | Layout | — |
| `cmd:window_maximize_height` | `command:window_maximize-height` | All | `run` | Layout | — |
| `cmd:window_maximize_width` | `command:window_maximize-width` | All | `run` | Layout | — |
| `cmd:window_move_down` | `command:window_move-down` | All | `run` | Layout | — |
| `cmd:window_move_left` | `command:window_move-left` | All | `run` | Layout | — |
| `cmd:window_move_right` | `command:window_move-right` | All | `run` | Layout | — |
| `cmd:window_move_up` | `command:window_move-up` | All | `run` | Layout | — |
| `cmd:window_next_display` | `command:window_next-display` | All | `run` | Layout | — |
| `cmd:window_previous_display` | `command:window_previous-display` | All | `run` | Layout | — |
| `cmd:window_reasonable_size` | `command:window_reasonable-size` | All | `run` | Layout | — |
| `cmd:window_restore` | `command:window_restore` | All | `run` | Layout | — |
| `cmd:window_right_half` | `command:window_right-half` | All | `run` | Layout | — |
| `cmd:window_toggle_fullscreen` | `command:window_toggle-fullscreen` | All | `run` | Layout | — |
| `cmd:window_top_half` | `command:window_top-half` | All | `run` | Layout | — |
| `cmd:window_top_left_quarter` | `command:window_top-left-quarter` | All | `run` | Layout | — |
| `cmd:window_top_right_quarter` | `command:window_top-right-quarter` | All | `run` | Layout | — |
| `cmd:windows` | `command:windows` | macOS, Windows | `open` | View | `windows` |
