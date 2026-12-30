//! Navigation commands select a known destination. Never pass their names
//! through the general command executor, installed scripts or plug-ins.
pub(super) fn destination(id: &str) -> Option<&'static str> {
    Some(match id {
        "app_icon" => "shell",
        "audio" => "audio",
        "bluetooth" => "bluetooth",
        "calc_history" => "history",
        "camera" => "camera",
        "chat" => "ai",
        "clipboard" => "clipboard",
        "contacts" => "contacts",
        "create_event" => "create-event",
        "create_snippet" => "new-snippet",
        "default_ai_model" => "ai-model",
        "dictionary" => "dictionary",
        "edit_quicklinks" => "quicklinks",
        "emoji" => "emoji",
        "gif" => "gif",
        "glass_settings" => "glass",
        "menu_items" => "menus",
        "onboarding" => "tour",
        "paste_deck" => "deck",
        "processes" => "processes",
        "schedule" => "schedule",
        "search_files" => "file",
        "search_screenshots" => "screenshots",
        "settings" => "settings",
        "snippets" => "snippets",
        "storage" => "storage",
        "system_monitor" => "monitor",
        "tabs" => "tabs",
        "timers" => "timers",
        "translate" => "translate",
        "weather" => "weather",
        "widgets" => "widgets",
        "windows" => "windows",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::navigation;

    #[test]
    fn only_catalogued_navigation_commands_are_accepted() {
        let mut opened = 0;
        for line in include_str!("../control/offline/discovery.tsv").lines() {
            let mut parts = line.split('\t');
            if parts.nth(1) != Some("action") {
                continue;
            }
            let id = parts.next().unwrap().strip_prefix("cmd:").unwrap();
            let url = format!("switchblade://command/{id}");
            let link = navigation(&url);
            let allowed = parts.next() == Some("open");
            assert_eq!(link.is_ok(), allowed, "{id}");
            if allowed {
                opened += 1;
                let target = link.unwrap();
                assert!(target.query.is_empty() && target.settings_tab.is_none());
                assert_eq!(
                    navigation(&format!("{}/", url.to_ascii_uppercase())).unwrap(),
                    target
                );
                assert!(navigation(&format!("{url}?q=other")).is_err());
                assert!(navigation(&format!("{url}?tab=search")).is_err());
            }
        }
        assert_eq!(opened, 33);
        for id in [
            "",
            "quit-all-apps",
            "quit-all-other-apps",
            "install_update",
            "plugin",
            "settings/child",
            "%65moji",
            "unknown",
        ] {
            assert!(navigation(&format!("silex://command/{id}")).is_err());
        }
    }
}
