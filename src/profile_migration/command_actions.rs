//! Contract for the pinned catalog. Inspect dispatch targets without activating
//! commands, opening a desktop session or relying on localized display titles.
use super::commands::target;
use crate::{Action, Launcher, native};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
enum Route {
    View,
    Desktop,
    Reviewed,
    Layout,
    Media,
    Shortcut,
    Shell,
    Reload,
    ScriptsDir,
    Unhide,
    Celebrate,
    Quit,
}

fn dispatch(action: &Action) -> (Route, Option<&str>) {
    match action {
        Action::Mode(mode) => (Route::View, Some(mode.as_str())),
        Action::Native(key) if native::requires_confirmation(key) => (Route::Reviewed, Some(*key)),
        Action::Native(key) => (Route::Desktop, Some(*key)),
        Action::Layout(cmd) => (Route::Layout, Some(*cmd)),
        Action::Media(key) => (Route::Media, Some(*key)),
        Action::Shortcut(key) => (Route::Shortcut, Some(*key)),
        Action::Shell(key) => (Route::Shell, Some(*key)),
        Action::Reload => (Route::Reload, None),
        Action::ScriptsDir => (Route::ScriptsDir, None),
        Action::Unhide => (Route::Unhide, None),
        Action::Celebrate => (Route::Celebrate, None),
        Action::Quit => (Route::Quit, None),
        _ => panic!("unexpected dispatch for a built-in command"),
    }
}

#[test]
fn reference_ids_route_to_exact_actions_and_confirmation_boundaries() {
    use Route::*;
    let app = Launcher::new(Default::default(), true);
    let mut remaining: BTreeSet<_> = include_str!("../control/offline/commands.tsv")
        .lines()
        .map(|line| line.split('\t').nth(1).unwrap())
        .collect();
    assert_eq!(remaining.len(), 113);
    let mut check = |source: &str, local: &str, expected: Route| {
        assert!(remaining.remove(source), "missing or repeated {source}");
        let key = format!("command:{local}");
        assert_eq!(target(source), Some(key.as_str()), "{source}");
        let mut rows = app.preference_rows().iter().filter(|row| row.key == key);
        let row = rows.next().unwrap_or_else(|| panic!("missing {key}"));
        assert!(rows.next().is_none(), "duplicate {key}");
        assert_eq!(row.kind, "command", "{source}");
        let (route, argument) = dispatch(&row.action);
        assert_eq!(route, expected, "{source}");
        if let Some(argument) = argument {
            assert_eq!(
                argument,
                local.strip_prefix("window_").unwrap_or(local),
                "{source}"
            );
        }
    };
    for (source, local, expected) in [
        ("cmd:calc_history", "history", View),
        ("cmd:chat", "ai", View),
        ("cmd:clipboard", "clipboard", View),
        ("cmd:contacts", "contacts", View),
        ("cmd:create_event", "create-event", View),
        ("cmd:default_ai_model", "ai-model", View),
        ("cmd:dictionary", "dictionary", View),
        ("cmd:edit_quicklinks", "quicklinks", View),
        ("cmd:emoji", "emoji", View),
        ("cmd:gif", "gif", View),
        ("cmd:glass_settings", "glass", View),
        ("cmd:import_launcher", "import", View),
        ("cmd:join_next_meeting", "join-meeting", View),
        ("cmd:menu_items", "menus", View),
        ("cmd:onboarding", "tour", View),
        ("cmd:processes", "processes", View),
        ("cmd:save_current_page", "save-tab", View),
        ("cmd:schedule", "schedule", View),
        ("cmd:screen_ocr", "ocr", View),
        ("cmd:search_files", "file", View),
        ("cmd:search_screenshots", "screenshots", View),
        ("cmd:settings", "settings", View),
        ("cmd:snippets", "snippets", View),
        ("cmd:storage", "storage", View),
        ("cmd:system_monitor", "monitor", View),
        ("cmd:tabs", "tabs", View),
        ("cmd:timers", "timers", View),
        ("cmd:translate", "translate", View),
        ("cmd:weather", "weather", View),
        ("cmd:widgets", "widgets", View),
        ("cmd:windows", "windows", View),
        ("cmd:audio", "audio", Desktop),
        ("cmd:audio_next_input", "audio-next-input", Desktop),
        ("cmd:audio_next_output", "audio-next-output", Desktop),
        ("cmd:bluetooth", "bluetooth", Desktop),
        ("cmd:camera", "camera", Desktop),
        ("cmd:copy_latest_download", "latest-copy", Desktop),
        ("cmd:dark_mode", "dark-mode", Desktop),
        ("cmd:hidden_files", "hidden-files", Desktop),
        ("cmd:hide_other_apps", "hide-others", Desktop),
        ("cmd:keep_awake", "keep-awake", Desktop),
        ("cmd:lock_screen", "lock-screen", Desktop),
        ("cmd:media_copy", "copy-now-playing", Desktop),
        ("cmd:mic_mute", "mic-mute", Desktop),
        ("cmd:open_trash", "open-trash", Desktop),
        ("cmd:pick_color", "pick-color", Desktop),
        ("cmd:screen_saver", "screen-saver", Desktop),
        ("cmd:send_feedback", "feedback", Desktop),
        ("cmd:show_desktop", "show-desktop", Desktop),
        ("cmd:sleep_displays", "sleep-displays", Desktop),
        ("cmd:unhide_apps", "unhide-all", Desktop),
        ("cmd:update_check", "check-updates", Desktop),
        (
            "cmd:dismiss_notifications",
            "dismiss-notifications",
            Reviewed,
        ),
        ("cmd:eject_disks", "eject-all", Reviewed),
        ("cmd:empty_trash", "empty-trash", Reviewed),
        ("cmd:log_out", "log-out", Reviewed),
        ("cmd:open_latest_download", "latest-open", Reviewed),
        ("cmd:quit-all-apps", "quit-all-apps", Reviewed),
        ("cmd:quit-all-other-apps", "quit-all-other-apps", Reviewed),
        ("cmd:restart", "restart", Reviewed),
        ("cmd:restart_frontmost_app", "restart-frontmost", Reviewed),
        ("cmd:shut_down", "shut-down", Reviewed),
        ("cmd:sleep", "sleep", Reviewed),
        ("cmd:audio_mute", "toggle-mute", Media),
        ("cmd:audio_vol_down", "volume-down", Media),
        ("cmd:audio_vol_up", "volume-up", Media),
        ("cmd:media_next", "next-track", Media),
        ("cmd:media_play_pause", "play-pause", Media),
        ("cmd:media_prev", "previous-track", Media),
        ("cmd:app_icon", "app-icon", Shell),
        ("cmd:restore_spotlight_hotkey", "restore-spotlight", Shell),
        ("cmd:toggle_dock_icon", "dock-icon", Shell),
        ("cmd:toggle_menu_bar_icon", "menu-icon", Shell),
        ("cmd:create_snippet", "new-snippet", Shortcut),
        ("cmd:paste_deck", "deck", Shortcut),
        ("cmd:reset_all_ranking", "reset-ranking", Shortcut),
        ("cmd:toggle_summon_hotkey", "shortcut", Shortcut),
        ("cmd:reindex_files", "reindex", Reload),
        ("cmd:reload_apps", "reload-apps", Reload),
        ("cmd:reload_scripts", "reload-scripts", Reload),
        ("cmd:open_scripts", "scripts-dir", ScriptsDir),
        ("cmd:unhide_items", "unhide", Unhide),
        ("cmd:confetti", "confetti", Celebrate),
        ("cmd:quit", "quit", Quit),
    ] {
        check(source, local, expected);
    }
    for &preset in crate::windows::COMMANDS {
        let source = format!("cmd:window_{}", preset.replace('-', "_"));
        check(&source, &format!("window_{preset}"), Layout);
    }
    assert!(remaining.is_empty(), "missing routes for {remaining:?}");
}
