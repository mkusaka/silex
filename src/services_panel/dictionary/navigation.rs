//! Selection belongs to the displayed entry. Following a link reads only the
//! local dictionary, and returning restores the exact previous view.
use super::*;
use egui::{Key, Modifiers};

#[derive(Default)]
pub(in crate::services_panel) struct Navigation {
    pub(in crate::services_panel) index: usize,
    pub(in crate::services_panel) menu: Option<usize>,
    filter: String,
    restore_focus: bool,
    pub(in crate::services_panel) reset_scroll: bool,
    history: std::collections::VecDeque<(Entry, usize, usize)>,
    pub(in crate::services_panel) scroll: f32,
    pub(in crate::services_panel) reveal: bool,
}

impl Navigation {
    pub(in crate::services_panel) fn open(&mut self) {
        self.filter.clear();
        self.menu = Some(0);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Follow,
    CopyTerm,
    CopyDefinition,
    CopyOrigin,
    CopyWord,
    Open,
}

fn destination(word: &str, mac: bool) -> Option<String> {
    let word = word.trim();
    if word.len() > 96
        || !word.chars().any(char::is_alphabetic)
        || !word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
    {
        return None;
    }
    let encoded = url::form_urlencoded::byte_serialize(word.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    Some(if mac {
        format!("dict://{encoded}")
    } else {
        format!("https://en.wiktionary.org/wiki/{encoded}")
    })
}

fn open(word: &str) -> bool {
    let Some(target) = destination(word, cfg!(target_os = "macos")) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(target)
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(target_os = "macos"))]
    {
        silex::platform::open(&target).is_ok()
    }
}

impl ServicesPanel {
    pub(in crate::services_panel) fn previous_word(&self) -> Option<&str> {
        self.navigation
            .history
            .back()
            .map(|(entry, _, _)| entry.word.as_str())
    }

    pub(crate) fn dictionary_back(&mut self) -> bool {
        if self.navigation.menu.take().is_some() {
            self.navigation.restore_focus = true;
            return true;
        }
        let Some((entry, tab, index)) = self.navigation.history.pop_back() else {
            return false;
        };
        self.task = None;
        self.query = entry.word.clone();
        self.dictionary = Some(entry);
        self.tab = tab;
        self.navigation.index = index;
        self.navigation.reveal = true;
        self.editing = false;
        self.notice.clear();
        true
    }

    pub(super) fn related(&self) -> Option<&str> {
        let e = self.dictionary.as_ref()?;
        let term = services::dictionary_query(&self.query).1;
        let matches = term.eq_ignore_ascii_case(&e.word)
            || self.demo && samples::canonical(term) == Some(e.word.as_str());
        if self.tab != 1 || !matches {
            return None;
        }
        e.synonyms
            .iter()
            .chain(&e.antonyms)
            .nth(self.navigation.index)
            .map(String::as_str)
    }

    pub(in crate::services_panel) fn follow_word(&mut self, app: &Launcher, word: String) {
        if let Some(e) = &self.dictionary
            && e.word != word
            && self
                .navigation
                .history
                .back()
                .is_none_or(|(old, _, _)| old.word != e.word)
        {
            if self.navigation.history.len() == 16 {
                self.navigation.history.pop_front();
            }
            self.navigation
                .history
                .push_back((e.clone(), self.tab, self.navigation.index));
        }
        self.query = word;
        self.tab = 0;
        self.navigation.index = 0;
        self.editing = true;
        if !app.demo {
            self.local_lookup(app);
        }
    }

    pub(in crate::services_panel) fn recent_suggestions(&self) -> impl Iterator<Item = &Entry> {
        let prefix = services::dictionary_query(&self.query).1.to_lowercase();
        self.recent
            .iter()
            .filter(move |entry| {
                let name = entry.word.to_lowercase();
                prefix.len() >= 2 && name.len() > prefix.len() && name.starts_with(&prefix)
            })
            .take(5)
    }

    pub(in crate::services_panel) fn cached_edit(&mut self) {
        // Drop the previous request's receiver before consulting the cache.
        // A late worker can neither replace this result nor clear its notice.
        self.task = None;
        let (tab, term) = services::dictionary_query(&self.query);
        if term != self.query.trim() {
            self.tab = tab;
        }
        let key = term.to_lowercase();
        self.dictionary = self
            .recent
            .iter()
            .find(|e| e.word.to_lowercase() == key)
            .cloned();
        self.navigation.index = 0;
        self.navigation.reveal = false;
        self.navigation.scroll = 0.;
        self.notice.clear();
        self.editing = true;
    }

    pub(in crate::services_panel) fn local_lookup(&mut self, app: &Launcher) {
        if app.demo {
            return;
        }
        self.tab = services::dictionary_query(&self.query).0;
        match services::local_dictionary(&app.home, &self.query) {
            Ok(entry) => {
                self.remember(entry);
                self.notice.clear();
            }
            Err(e) => {
                self.dictionary = None;
                self.notice = e;
            }
        }
    }

    fn action(&mut self, ui: &egui::Ui, app: &Launcher, action: Action) {
        use Action::*;
        self.navigation.restore_focus = self.navigation.menu.take().is_some();
        if action == Follow {
            if let Some(word) = self.related() {
                self.follow_word(app, word.to_owned());
            }
            return;
        }
        if app.demo {
            return;
        }
        if action == Open {
            if !open(self.open_word()) {
                self.notice = "Could not open this word in the dictionary.".into();
            }
            return;
        }
        let Some(e) = self.dictionary.as_ref() else {
            return;
        };
        let value = match action {
            CopyTerm => self.related().map(str::to_owned),
            CopyWord => Some(e.word.clone()),
            CopyDefinition => e.definitions.first().map(|text| {
                format!(
                    "{}: {}",
                    e.word,
                    text.split(" — ").next().unwrap_or_default()
                )
            }),
            CopyOrigin if !e.etymology.is_empty() => {
                Some(format!("{} — {}", e.word, e.etymology.join(" · ")))
            }
            _ => None,
        };
        if let Some(text) = value {
            ui.ctx().copy_text(text);
            self.notice = "Copied".into();
        }
    }

    fn section_copy(&self) -> Option<Action> {
        let entry = self.dictionary.as_ref()?;
        match self.tab {
            0 if !entry.definitions.is_empty() => Some(Action::CopyDefinition),
            1 if self.related().is_some() => Some(Action::CopyTerm),
            2 if !entry.etymology.is_empty() => Some(Action::CopyOrigin),
            _ => None,
        }
    }

    fn open_word(&self) -> &str {
        self.dictionary
            .as_ref()
            .map(|entry| entry.word.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| services::dictionary_query(&self.query).1.trim())
    }

    pub(crate) fn dictionary_actions_open(&self) -> bool {
        self.mode == "dictionary" && self.navigation.menu.is_some()
    }

    fn dictionary_choices(&self) -> Vec<(Action, &'static str)> {
        use Action::*;
        let mut choices = vec![];
        if self.related().is_some() {
            choices.extend([
                (Follow, "Look Up Selected Word"),
                (CopyTerm, "Copy Selected Synonym"),
            ]);
        }
        if let Some(e) = &self.dictionary {
            if !e.definitions.is_empty() {
                choices.push((CopyDefinition, "Copy Definition"));
            }
            if !e.etymology.is_empty() {
                choices.push((CopyOrigin, "Copy Etymology"));
            }
            choices.push((CopyWord, "Copy Headword"));
        }
        if !self.open_word().is_empty() {
            choices.push((
                Open,
                if cfg!(target_os = "macos") {
                    "Open in Dictionary.app"
                } else {
                    "Open on Wiktionary"
                },
            ));
        }
        let needle = self.navigation.filter.trim().to_ascii_lowercase();
        choices.retain(|(_, name)| name.to_ascii_lowercase().contains(&needle));
        choices
    }

    pub(in crate::services_panel) fn dictionary_keys(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.task.is_some() {
            return;
        }
        use Action::*;
        let cmd = Modifiers::COMMAND;
        let key = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        let plain = |k| key(Modifiers::NONE, k);
        if key(cmd, Key::OpenBracket) {
            self.dictionary_back();
            return;
        }
        let was_open = self.navigation.menu.is_some();
        if key(cmd, Key::K) {
            if was_open {
                self.dictionary_back();
            } else {
                self.navigation.open();
            }
        }
        if let Some(mut cursor) = self.navigation.menu {
            let choices = self.dictionary_choices();
            if plain(Key::ArrowDown) {
                cursor += 1;
            }
            if plain(Key::ArrowUp) {
                cursor = cursor.saturating_sub(1);
            }
            cursor = cursor.min(choices.len().saturating_sub(1));
            self.navigation.menu = Some(cursor);
            let mut select = if plain(Key::Enter) {
                choices.get(cursor).map(|row| row.0)
            } else {
                None
            };
            let popup = egui::Area::new("dictionary-actions".into())
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -44.))
                .movable(false)
                .fade_in(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(222.);
                        if ui.is_sizing_pass() {
                            ui.ctx().request_discard("paint dictionary actions");
                        }
                        if choices.is_empty() {
                            ui.weak("No matching actions");
                        }
                        for (idx, &(action, title)) in choices.iter().enumerate() {
                            if ui
                                .add_sized(
                                    [222., 26.],
                                    egui::Button::selectable(idx == cursor, title),
                                )
                                .clicked()
                            {
                                select = Some(action);
                            }
                        }
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut self.navigation.filter)
                                .id(egui::Id::new("dictionary-actions-filter"))
                                .char_limit(255)
                                .hint_text("Filter actions..."),
                        );
                        input.request_focus();
                        if input.changed() {
                            self.navigation.menu = Some(0);
                            select = None;
                            ui.ctx().request_discard("apply dictionary action filter");
                        }
                    });
                });
            if let Some(action) = select {
                self.action(ui, app, action);
            } else if was_open && popup.response.clicked_elsewhere() {
                self.dictionary_back();
            }
            return;
        }
        if std::mem::take(&mut self.navigation.restore_focus) {
            let id = if app.demo {
                ui.id().with("dictionary-search")
            } else {
                egui::Id::new(DICTIONARY_INPUT)
            };
            ui.memory_mut(|m| m.request_focus(id));
        }
        if key(Modifiers::SHIFT, Key::Tab) {
            self.navigation.reset_scroll = true;
            self.tab = (self.tab + 2) % 3;
        } else if plain(Key::Tab) {
            self.navigation.reset_scroll = true;
            self.tab = (self.tab + 1) % 3;
        }
        for (idx, digit) in [Key::Num1, Key::Num2, Key::Num3].into_iter().enumerate() {
            if key(cmd, digit) {
                self.navigation.reset_scroll = true;
                self.tab = idx;
            }
        }
        if key(cmd | Modifiers::SHIFT, Key::Y) {
            self.action(ui, app, CopyOrigin);
        }
        if key(cmd, Key::O) {
            self.action(ui, app, Open);
        }
        if app.demo && self.dictionary.is_none() {
            let len = samples::SUGGESTIONS.len();
            if plain(Key::ArrowDown) {
                self.navigation.index = (self.navigation.index + 1) % len;
            } else if plain(Key::ArrowUp) {
                self.navigation.index = (self.navigation.index + len - 1) % len;
            } else if plain(Key::Enter)
                && let Some(word) = samples::SUGGESTIONS.get(self.navigation.index)
            {
                self.follow_word(app, (*word).into());
            }
            return;
        }
        if self.related().is_some()
            && let Some(e) = &self.dictionary
        {
            let n = e.synonyms.len() + e.antonyms.len();
            if plain(Key::ArrowDown) || plain(Key::ArrowRight) {
                self.navigation.index = (self.navigation.index + 1) % n;
                self.navigation.reveal = true;
            } else if plain(Key::ArrowUp) || plain(Key::ArrowLeft) {
                self.navigation.index = (self.navigation.index + n - 1) % n;
                self.navigation.reveal = true;
            }
        } else if plain(Key::ArrowDown) {
            self.navigation.scroll = -36.;
        } else if plain(Key::ArrowUp) {
            self.navigation.scroll = 36.;
        }
        // Reference list bottom minus body top, with one line of overlap.
        const PAGE: f32 = 424. - 126. - 36.;
        if plain(Key::PageDown) {
            self.navigation.scroll = -PAGE;
        }
        if plain(Key::PageUp) {
            self.navigation.scroll = PAGE;
        }
        if !self.editing
            && let Some(action) = self.section_copy()
            && ui.input_mut(|i| {
                let copy = i.consume_key(cmd, Key::C);
                let n = i.events.len();
                i.events.retain(|e| !matches!(e, egui::Event::Copy));
                copy || i.events.len() != n
            })
        {
            self.action(ui, app, action);
        }
        if plain(Key::Enter) {
            if self.related().is_some() {
                self.action(ui, app, Follow);
            } else if self.editing
                && !app.demo
                && let Some(entry) = self.dictionary.clone()
            {
                self.remember(entry);
            } else {
                self.local_lookup(app);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_are_single_encoded_words_on_fixed_origins() {
        assert_eq!(
            destination("sea ice", false).as_deref(),
            Some("https://en.wiktionary.org/wiki/sea%20ice")
        );
        assert_eq!(
            destination("café", true).as_deref(),
            Some("dict://caf%C3%A9")
        );
        for invalid in [
            "../word",
            "a?query",
            "https://example.org",
            "word\nnext",
            "",
        ] {
            assert_eq!(destination(invalid, false), None);
        }
    }

    #[test]
    fn action_filter_uses_the_headword_and_preserves_the_query() {
        let mut panel = ServicesPanel::default();
        assert!(panel.dictionary_choices().is_empty());
        panel.query = "pansies".into();
        assert_eq!(panel.dictionary_choices().len(), 1);
        panel.dictionary = Some(samples::entry("pansy"));
        assert_eq!(panel.open_word(), "pansy");
        panel.navigation.open();
        panel.navigation.filter = "  HEADWORD ".into();
        assert_eq!(panel.dictionary_choices().len(), 1);
        assert!(panel.dictionary_choices()[0].0 == Action::CopyWord);
        panel.navigation.filter = "absent".into();
        assert!(panel.dictionary_choices().is_empty());
        assert!(panel.dictionary_back());
        panel.navigation.open();
        assert!(panel.navigation.filter.is_empty());
        assert_eq!(panel.query, "pansies");
    }

    #[test]
    fn demo_arrow_wrap_drill_and_back_never_dispatch() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "dictionary".into();
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        let mut draw = |panel: &mut ServicesPanel, key: Key, modifiers: Modifiers| {
            let input = egui::RawInput {
                modifiers,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        modifiers,
                        pressed,
                        repeat: false,
                    })
                    .into(),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert!(panel.task.is_none() && output.platform_output.commands.is_empty());
        };
        draw(&mut panel, Key::Num2, Modifiers::COMMAND);
        assert_eq!(panel.related(), Some("transitory"));
        assert!(panel.navigation.reset_scroll);
        panel.editing = true;
        draw(&mut panel, Key::ArrowLeft, Modifiers::NONE);
        assert_eq!(panel.related(), Some("perennial"));
        draw(&mut panel, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(panel.related(), Some("transitory"));
        draw(&mut panel, Key::K, Modifiers::COMMAND);
        draw(&mut panel, Key::Enter, Modifiers::NONE);
        assert_eq!(panel.query, "transitory");
        assert_eq!(panel.tab, 0);
        draw(&mut panel, Key::OpenBracket, Modifiers::COMMAND);
        assert_eq!(panel.query, "ephemeral");
        assert_eq!(panel.tab, 1);
        draw(&mut panel, Key::Tab, Modifiers::SHIFT);
        assert_eq!(panel.tab, 0);
        draw(&mut panel, Key::Tab, Modifiers::SHIFT);
        assert_eq!(panel.tab, 2);
        draw(&mut panel, Key::Y, Modifiers::SHIFT | Modifiers::COMMAND);
        draw(&mut panel, Key::O, Modifiers::COMMAND);
        panel.query = "zzqxx".into();
        panel.editing = true;
        draw(&mut panel, Key::F1, Modifiers::NONE);
        assert!(panel.dictionary.is_none());
        draw(&mut panel, Key::ArrowDown, Modifiers::NONE);
        draw(&mut panel, Key::Enter, Modifiers::NONE);
        assert_eq!(panel.query, "serendipity");
        assert_eq!(panel.dictionary.as_ref().unwrap().etymology[0], "1754");
        assert!(!panel.dictionary_back());
    }

    #[test]
    fn section_copy_never_falls_back_to_an_unrelated_definition() {
        let mut panel = ServicesPanel {
            query: "pansy".into(),
            dictionary: Some(samples::entry("pansy")),
            ..Default::default()
        };
        assert!(panel.section_copy() == Some(Action::CopyDefinition));
        panel.tab = 1;
        assert!(panel.section_copy().is_none());
        panel.tab = 2;
        assert!(panel.section_copy() == Some(Action::CopyOrigin));
        panel.dictionary.as_mut().unwrap().etymology.clear();
        assert!(panel.section_copy().is_none());
    }
    #[test]
    fn copy_uses_headword_and_skips_example_without_touching_the_os() {
        let app = Launcher::new(Default::default(), false);
        let mut panel = ServicesPanel {
            dictionary: Some(sample()),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| panel.action(ui, &app, Action::CopyDefinition));
        });
        assert!(
            matches!(out.platform_output.commands.as_slice(),[egui::OutputCommand::CopyText(s)] if s=="ephemeral: lasting for a very short time")
        );
    }

    #[test]
    fn typing_during_lookup_cancels_the_worker_and_disconnects_late_replies() {
        let mut app = Launcher::new(Default::default(), false);
        app.mode = "dictionary".into();
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        let mut draw = |panel: &mut ServicesPanel, events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
                },
            );
        };
        draw(&mut panel, vec![]);
        panel.remember(sample());
        let (reply, incoming) = mpsc::sync_channel(1);
        let cancel = Cancel::default();
        panel.task = Some(Task {
            prompt: None,
            cancel: cancel.clone(),
            incoming,
        });
        draw(&mut panel, vec![egui::Event::Text("ephemeral".into())]);
        assert!(cancel.load(Ordering::Relaxed));
        assert!(reply.send(Err("stale".into())).is_err());
        panel.poll();
        assert_eq!(panel.dictionary.as_ref().unwrap().word, "ephemeral");
        assert!(panel.notice.is_empty() && panel.task.is_none());
    }

    #[test]
    fn editing_is_cache_only_and_recent_prefixes_are_strict_newest_first() {
        let mut panel = ServicesPanel::default();
        for i in 0..18 {
            let mut item = sample();
            item.word = format!("Word{i}");
            panel.remember(item);
        }
        let mut item = sample();
        item.word = "WORD12".into();
        panel.remember(item);
        assert_eq!(panel.recent.len(), 16);
        assert_eq!(panel.recent.last().unwrap().word, "Word2");
        panel.query = "syn Wo".into();
        panel.notice = "old error".into();
        panel.navigation.index = 4;
        panel.cached_edit();
        assert!(panel.editing && panel.task.is_none() && panel.dictionary.is_none());
        assert!(panel.notice.is_empty());
        assert_eq!((panel.tab, panel.navigation.index), (1, 0));
        assert_eq!(
            panel
                .recent_suggestions()
                .map(|e| e.word.as_str())
                .collect::<Vec<_>>(),
            ["WORD12", "Word17", "Word16", "Word15", "Word14"]
        );
        panel.query = " W ".into();
        assert_eq!(panel.recent_suggestions().count(), 0);
        panel.query = "etym word12 ".into();
        panel.cached_edit();
        assert_eq!(panel.tab, 2);
        assert_eq!(panel.dictionary.as_ref().unwrap().word, "WORD12");
        assert_eq!(panel.recent_suggestions().count(), 0);
        panel.query.clear();
        panel.cached_edit();
        assert!(panel.task.is_none() && panel.dictionary.is_none());
    }

    #[test]
    fn local_drill_uses_cache_and_back_restores_a_miss() {
        let path = std::env::temp_dir().join(format!("silex-dict-{}", getrandom::u64().unwrap()));
        let root = path.join("share/dict");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("brief.tsv"),
            "DICT_V1\tOK\tSynthetic\nHEAD\tbrief\tbrief\tbriːf\nDEF\t0\t0\t0\tshort\n",
        )
        .unwrap();
        let app = Launcher::new(path.clone(), false);
        let mut panel = ServicesPanel {
            query: "ephemeral".into(),
            tab: 1,
            dictionary: Some(sample()),
            ..Default::default()
        };
        panel.follow_word(&app, "brief".into());
        assert_eq!(panel.dictionary.as_ref().unwrap().pronunciation, "briːf");
        panel.follow_word(&app, "unknown".into());
        assert!(panel.task.is_none() && panel.dictionary.is_none());
        std::fs::remove_dir_all(&path).unwrap();
        assert!(panel.dictionary_back());
        assert_eq!(panel.query, "brief");
        assert!(panel.dictionary_back());
        assert_eq!(panel.query, "ephemeral");
        assert_eq!(panel.tab, 1);
        assert!(!panel.dictionary_back());
    }
}
