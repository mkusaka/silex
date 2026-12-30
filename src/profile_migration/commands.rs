//! Exact v0.1.3 catalog IDs. Only view rows can own imported command
//! shortcuts. Ranking conversion also covers commands requiring confirmation.
const VIEWS: &[(&str, &str)] = &[
    ("cmd:calc_history", "command:history"),
    ("cmd:chat", "command:ai"),
    ("cmd:clipboard", "command:clipboard"),
    ("cmd:contacts", "command:contacts"),
    ("cmd:create_event", "command:create-event"),
    ("cmd:default_ai_model", "command:ai-model"),
    ("cmd:dictionary", "command:dictionary"),
    ("cmd:edit_quicklinks", "command:quicklinks"),
    ("cmd:emoji", "command:emoji"),
    ("cmd:gif", "command:gif"),
    ("cmd:glass_settings", "command:glass"),
    ("cmd:import_launcher", "command:import"),
    ("cmd:join_next_meeting", "command:join-meeting"),
    ("cmd:menu_items", "command:menus"),
    ("cmd:onboarding", "command:tour"),
    ("cmd:processes", "command:processes"),
    ("cmd:save_current_page", "command:save-tab"),
    ("cmd:schedule", "command:schedule"),
    ("cmd:screen_ocr", "command:ocr"),
    ("cmd:search_files", "command:file"),
    ("cmd:search_screenshots", "command:screenshots"),
    ("cmd:settings", "command:settings"),
    ("cmd:snippets", "command:snippets"),
    ("cmd:storage", "command:storage"),
    ("cmd:system_monitor", "command:monitor"),
    ("cmd:tabs", "command:tabs"),
    ("cmd:timers", "command:timers"),
    ("cmd:translate", "command:translate"),
    ("cmd:weather", "command:weather"),
    ("cmd:widgets", "command:widgets"),
    ("cmd:windows", "command:windows"),
];

pub(super) fn is_view(key: &str) -> bool {
    VIEWS.iter().any(|&(_, view)| view == key)
}

pub(super) fn target(id: &str) -> Option<&'static str> {
    if !id.starts_with("cmd:") {
        return None;
    }
    if let Some(&(_, key)) = VIEWS.iter().find(|&&(source, _)| source == id) {
        return Some(key);
    }
    Some(match id {
        "cmd:app_icon" => "command:app-icon",
        "cmd:audio" => "command:audio",
        "cmd:audio_mute" => "command:toggle-mute",
        "cmd:audio_next_input" => "command:audio-next-input",
        "cmd:audio_next_output" => "command:audio-next-output",
        "cmd:audio_vol_down" => "command:volume-down",
        "cmd:audio_vol_up" => "command:volume-up",
        "cmd:bluetooth" => "command:bluetooth",
        "cmd:camera" => "command:camera",
        "cmd:confetti" => "command:confetti",
        "cmd:copy_latest_download" => "command:latest-copy",
        "cmd:create_snippet" => "command:new-snippet",
        "cmd:dark_mode" => "command:dark-mode",
        "cmd:dismiss_notifications" => "command:dismiss-notifications",
        "cmd:eject_disks" => "command:eject-all",
        "cmd:empty_trash" => "command:empty-trash",
        "cmd:hidden_files" => "command:hidden-files",
        "cmd:hide_other_apps" => "command:hide-others",
        "cmd:keep_awake" => "command:keep-awake",
        "cmd:lock_screen" => "command:lock-screen",
        "cmd:log_out" => "command:log-out",
        "cmd:media_copy" => "command:copy-now-playing",
        "cmd:media_next" => "command:next-track",
        "cmd:media_play_pause" => "command:play-pause",
        "cmd:media_prev" => "command:previous-track",
        "cmd:mic_mute" => "command:mic-mute",
        "cmd:open_latest_download" => "command:latest-open",
        "cmd:open_scripts" => "command:scripts-dir",
        "cmd:open_trash" => "command:open-trash",
        "cmd:paste_deck" => "command:deck",
        "cmd:pick_color" => "command:pick-color",
        "cmd:quit" => "command:quit",
        "cmd:quit-all-apps" => "command:quit-all-apps",
        "cmd:quit-all-other-apps" => "command:quit-all-other-apps",
        "cmd:reindex_files" => "command:reindex",
        "cmd:reload_apps" => "command:reload-apps",
        "cmd:reload_scripts" => "command:reload-scripts",
        "cmd:reset_all_ranking" => "command:reset-ranking",
        "cmd:restart" => "command:restart",
        "cmd:restart_frontmost_app" => "command:restart-frontmost",
        "cmd:restore_spotlight_hotkey" => "command:restore-spotlight",
        "cmd:screen_saver" => "command:screen-saver",
        "cmd:send_feedback" => "command:feedback",
        "cmd:show_desktop" => "command:show-desktop",
        "cmd:shut_down" => "command:shut-down",
        "cmd:sleep" => "command:sleep",
        "cmd:sleep_displays" => "command:sleep-displays",
        "cmd:toggle_dock_icon" => "command:dock-icon",
        "cmd:toggle_menu_bar_icon" => "command:menu-icon",
        "cmd:toggle_summon_hotkey" => "command:shortcut",
        "cmd:unhide_apps" => "command:unhide-all",
        "cmd:unhide_items" => "command:unhide",
        "cmd:update_check" => "command:check-updates",
        "cmd:window_almost_maximize" => "command:window_almost-maximize",
        "cmd:window_bottom_half" => "command:window_bottom-half",
        "cmd:window_bottom_left_quarter" => "command:window_bottom-left-quarter",
        "cmd:window_bottom_right_quarter" => "command:window_bottom-right-quarter",
        "cmd:window_center" => "command:window_center",
        "cmd:window_center_third" => "command:window_center-third",
        "cmd:window_first_third" => "command:window_first-third",
        "cmd:window_first_two_thirds" => "command:window_first-two-thirds",
        "cmd:window_last_third" => "command:window_last-third",
        "cmd:window_last_two_thirds" => "command:window_last-two-thirds",
        "cmd:window_left_half" => "command:window_left-half",
        "cmd:window_make_larger" => "command:window_make-larger",
        "cmd:window_make_smaller" => "command:window_make-smaller",
        "cmd:window_maximize" => "command:window_maximize",
        "cmd:window_maximize_height" => "command:window_maximize-height",
        "cmd:window_maximize_width" => "command:window_maximize-width",
        "cmd:window_move_down" => "command:window_move-down",
        "cmd:window_move_left" => "command:window_move-left",
        "cmd:window_move_right" => "command:window_move-right",
        "cmd:window_move_up" => "command:window_move-up",
        "cmd:window_next_display" => "command:window_next-display",
        "cmd:window_previous_display" => "command:window_previous-display",
        "cmd:window_reasonable_size" => "command:window_reasonable-size",
        "cmd:window_restore" => "command:window_restore",
        "cmd:window_right_half" => "command:window_right-half",
        "cmd:window_toggle_fullscreen" => "command:window_toggle-fullscreen",
        "cmd:window_top_half" => "command:window_top-half",
        "cmd:window_top_left_quarter" => "command:window_top-left-quarter",
        "cmd:window_top_right_quarter" => "command:window_top-right-quarter",
        _ => return None,
    })
}

fn platform_tag() -> char {
    if cfg!(windows) {
        'w'
    } else if cfg!(target_os = "macos") {
        'm'
    } else {
        'l'
    }
}

/// Resolve a local command to the keyword field in the pinned catalog.
/// Platform visibility is decided by the caller when it registers the row.
pub(crate) fn command_keywords(key: &str) -> &'static str {
    use std::{collections::BTreeMap, sync::OnceLock};
    static KEYWORDS: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    KEYWORDS
        .get_or_init(|| {
            let mut result = BTreeMap::new();
            for line in include_str!("../control/offline/commands.tsv").lines() {
                let mut fields = line.split('\t');
                let (Some(os), Some(id)) = (fields.next(), fields.next()) else {
                    continue;
                };
                let (Some(key), Some(words)) = (target(id), fields.nth(2)) else {
                    continue;
                };
                // Demo rows include platform-exclusive actions. Keep their first
                // spelling unless there is a platform-specific override.
                if os.contains(platform_tag()) {
                    result.insert(key, words);
                } else {
                    result.entry(key).or_insert(words);
                }
            }
            result
        })
        .get(key)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Launcher};
    use std::collections::BTreeSet;

    #[test]
    fn migrated_ids_match_unique_demo_rows_and_only_views_support_bindings() {
        let launcher = Launcher::new(Default::default(), true);
        let source: BTreeSet<_> = include_str!("../control/offline/commands.tsv")
            .lines()
            .map(|line| line.split('\t').nth(1).unwrap())
            .collect();
        let mut mapped = BTreeSet::new();
        for id in source {
            let key = target(id).unwrap_or_else(|| panic!("Missing migration for {id}"));
            assert!(mapped.insert(key), "{id}");
            let mut variants = include_str!("../control/offline/commands.tsv")
                .lines()
                .filter(|line| line.split('\t').nth(1) == Some(id));
            let metadata = variants
                .clone()
                .find(|row| row.split('\t').next().unwrap().contains(platform_tag()))
                .or_else(|| variants.next())
                .unwrap();
            let keywords = metadata.split('\t').nth(4).unwrap();
            assert_eq!(command_keywords(key), keywords);
            let indexed = launcher.index.0.iter().find(|item| item.id == key).unwrap();
            assert_eq!(
                indexed.keywords.len(),
                keywords.split_whitespace().count(),
                "{key}"
            );
            for (field, word) in indexed.keywords.iter().zip(keywords.split_whitespace()) {
                assert_eq!(
                    field.contiguous(&word.to_lowercase()).map(|hit| hit.class),
                    Some(crate::search::Class::Exact),
                    "{key} {word}"
                );
            }
            let row = launcher
                .preference_rows()
                .iter()
                .find(|r| r.key == key)
                .unwrap_or_else(|| panic!("No target for {id}"));
            assert_eq!(is_view(key), matches!(row.action, Action::Mode(_)), "{id}");
        }
        assert_eq!(mapped.len(), 113);
        assert_eq!(VIEWS.len(), 31);
        assert_eq!(target("cmd:window_almost-maximize"), None);
        assert!(!is_view("command:reload-apps"));
    }
}
