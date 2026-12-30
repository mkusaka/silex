//! The clipboard editor is a temporary view over the originating deck.
use super::{Editor, Entry, Launcher, list};
use std::collections::HashSet;

fn keyword(entries: &[Entry], text: &str) -> String {
    let word = text
        .chars()
        .skip_while(|c| !c.is_alphanumeric())
        .take_while(|c| c.is_alphanumeric())
        .take(12)
        .collect::<String>()
        .to_lowercase();
    let base = if word.is_empty() {
        ";snip".into()
    } else {
        format!(";{word}")
    };
    let taken = entries
        .iter()
        .map(|e| e.0.to_lowercase())
        .collect::<HashSet<_>>();
    if !taken.contains(&base) {
        return base;
    }
    let mut n = 2;
    while taken.contains(&format!("{base}{n}")) {
        n += 1;
    }
    format!("{base}{n}")
}

pub(super) fn draft(entries: &[Entry], text: String) -> Entry {
    let mut name = text
        .lines()
        .map(|s| s.replace("{cursor}", ""))
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if name.len() > 40 {
        name.truncate(name.floor_char_boundary(39));
        name.push('…');
    }
    (keyword(entries, &text), name, text)
}

impl Editor {
    pub(crate) fn stage_clipboard_text(&mut self, app: &Launcher, text: String) {
        if app.mode != "clipboard" || text.trim().is_empty() {
            return;
        }
        *self = Self {
            mode: "snippets".into(),
            demo: app.demo,
            from_clipboard: true,
            ..Default::default()
        };
        self.begin(None);
        match list(&app.home.join("config"), "snippets", app.demo) {
            Ok(entries) => self.entries = entries,
            Err(error) => self.notice = error,
        }
        self.draft = Some(draft(&self.entries, text));
    }

    pub(crate) fn clipboard_active(&self) -> bool {
        self.from_clipboard && self.draft.is_some()
    }

    pub(crate) fn retain_for(&mut self, app: &Launcher, visible: bool) {
        let keep = if self.from_clipboard {
            self.clipboard_active() && app.mode == "clipboard" && self.demo == app.demo && visible
        } else {
            matches!(app.mode.as_str(), "snippets" | "quicklinks")
                || (self.save_page && app.mode == "save-tab")
        };
        if !keep {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_suggests_first_line_and_a_fresh_unicode_keyword_without_changing_content() {
        let entries = [";CAFÉ", ";café2"].map(|s| (s.into(), String::new(), String::new()));
        assert_eq!(keyword(&entries, "Café tomorrow"), ";café3");
        assert_eq!(keyword(&entries, "「こんにちは」"), ";こんにちは");
        assert_eq!(
            keyword(&entries, "あいうえおかきくけこさしすせそ"),
            ";あいうえおかきくけこさし"
        );
        assert_eq!(keyword(&entries, "!!!"), ";snip");
        let raw = "\n  {cursor}\n  会議 tomorrow  \n- next";
        let (_, name, content) = draft(&entries, raw.into());
        assert_eq!(name, "会議 tomorrow");
        assert_eq!(content, raw);
        let (_, name, _) = draft(&[], "春".repeat(20));
        assert_eq!(name, format!("{}…", "春".repeat(13)));
    }

    #[test]
    fn clipboard_origin_survives_confirmation_and_drafts_clear_on_hide_or_mode_change() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Editor::default();
        for action in ["cancel", "hide", "leave"] {
            app.mode = "clipboard".into();
            panel.stage_clipboard_text(&app, "Sample line".into());
            panel.retain_for(&app, true);
            assert!(panel.clipboard_active());
            panel.confirm = Some(false);
            assert!(panel.back() && panel.clipboard_active());
            assert_eq!(app.mode, "clipboard");
            match action {
                "cancel" => assert!(panel.back()),
                "hide" => panel.retain_for(&app, false),
                _ => {
                    app.mode = "snippets".into();
                    panel.retain_for(&app, true);
                }
            }
            assert!(!panel.clipboard_active() && panel.draft.is_none());
        }
    }
}
