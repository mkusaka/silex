//! The action filter owns its input separately from the history search.
use super::{Action, Deck, Key, Modifiers, egui};
use crate::desktop::navigation::{Page, Step};
use silex::search::Field;
use std::cmp::Reverse;

#[derive(Default)]
pub(crate) struct Menu {
    pub(super) query: String,
    page: Page,
    fresh: bool,
    pub(crate) restore_focus: bool,
}

fn keywords(action: Action) -> &'static str {
    match action {
        Action::Together(markdown) => crate::deck::queue::together_keywords(markdown),
        Action::Plain => "plain text unformatted no formatting rich",
        Action::Snippet => "snippet template save keyword",
        Action::Question => "ask ai chat question opencode explain",
        Action::Toggle => "paste stack deck",
        Action::ClearStack => "clear paste stack deck",
        _ => "",
    }
}

fn score(text: &str, terms: &[&str]) -> Option<i64> {
    let field = Field::new(text);
    terms.iter().try_fold(0, |total, term| {
        field
            .full(term, false, false)
            .filter(|m| m.score > 0)
            .map(|m| total + m.score)
    })
}

#[derive(Clone, Copy)]
enum Pick {
    Current,
    Shortcut(Action),
}

fn bindings() -> [(Action, Modifiers, Key); 13] {
    use Action::*;
    let cmd = Modifiers::COMMAND;
    [
        (Copy, cmd, Key::C),
        (CopyDetails, cmd | Modifiers::SHIFT, Key::C),
        (Delete, cmd, Key::Backspace),
        (Snippet, cmd, Key::S),
        (Question, cmd, Key::J),
        (Inspect, cmd, Key::Y),
        (Review, cmd, Key::D),
        (Pin, cmd, Key::P),
        (Open, cmd, Key::O),
        (Markdown, cmd | Modifiers::SHIFT, Key::M),
        (Plain, Modifiers::SHIFT | Modifiers::ALT, Key::Enter),
        (Toggle, Modifiers::ALT, Key::Enter),
        (Next, Modifiers::SHIFT, Key::Enter),
    ]
}

// egui's consume_key accepts extra Shift or Alt. A modified Return must
// never activate the selected row if the requested action was filtered out.
fn pick(key: Key, mods: Modifiers, empty: bool) -> Option<Pick> {
    if key == Key::Enter && mods.matches_exact(Modifiers::NONE) {
        return Some(Pick::Current);
    }
    if !empty && matches!(key, Key::C | Key::Backspace) {
        return None;
    }
    bindings().into_iter().find_map(|(action, chord, k)| {
        (key == k && mods.matches_exact(chord)).then_some(Pick::Shortcut(action))
    })
}

fn read_pick(ctx: &egui::Context, empty: bool) -> Option<Pick> {
    if ctx
        .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
        .unwrap_or(false)
    {
        return None;
    }
    ctx.input_mut(|input| {
        if !input.focused
            || input
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::Ime(_)))
        {
            return None;
        }
        let mut result = None;
        let shift = input.modifiers.shift;
        input.events.retain(|event| {
            if empty && matches!(event, egui::Event::Copy) {
                result = Some(Pick::Shortcut(if shift {
                    Action::CopyDetails
                } else {
                    Action::Copy
                }));
                return false;
            }
            let egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat,
                ..
            } = event
            else {
                return true;
            };
            let candidate = pick(*key, *modifiers, empty);
            if candidate.is_none() && *key != Key::Enter {
                return true;
            }
            if !*repeat {
                result = candidate;
            }
            false
        });
        result
    })
}

pub(in crate::deck) fn ranked<T: Copy>(
    commands: Vec<(T, &'static str)>,
    query: &str,
    keywords: impl Fn(T) -> &'static str,
) -> Vec<(T, &'static str)> {
    let query = query.to_lowercase();
    let terms = query.split_whitespace().collect::<Vec<_>>();
    if terms.is_empty() {
        return commands;
    }
    let mut rows = commands
        .into_iter()
        .filter_map(|(action, label)| {
            let rank = score(label, &terms).or_else(|| {
                let aliases = keywords(action);
                (!aliases.is_empty() && score(aliases, &terms).is_some()).then_some(1)
            })?;
            Some((Reverse(rank), (action, label)))
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|r| r.0);
    rows.into_iter().map(|r| r.1).collect()
}

impl Deck {
    pub(crate) fn back_actions(&mut self) -> bool {
        if !self.actions {
            return false;
        }
        if self.menu.query.is_empty() {
            self.actions = false;
        } else {
            self.reset_actions();
        }
        true
    }

    pub(super) fn reset_actions(&mut self) {
        self.menu = Menu {
            fresh: true,
            restore_focus: true,
            ..Default::default()
        };
        self.cursor = 0;
        self.scroll_actions = true;
    }

    fn filtered_actions(&self) -> Vec<(Action, &'static str)> {
        ranked(self.commands(), &self.menu.query, keywords)
    }

    pub(super) fn action_menu(&mut self, ui: &mut egui::Ui, demo: bool) -> Option<Action> {
        let id = egui::Id::new("deck-action-search");
        if std::mem::take(&mut self.menu.fresh) {
            egui::TextEdit::store_state(ui.ctx(), id, Default::default());
        }
        ui.memory_mut(|m| m.request_focus(id));
        let step = Step::filtered_list(ui.ctx(), !self.menu.query.is_empty());
        let pick = read_pick(ui.ctx(), self.menu.query.is_empty());
        if demo {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.menu.query)
                .id(id)
                .hint_text("Search actions…")
                .char_limit(256)
                .desired_width(f32::INFINITY),
        );
        let rows = self.filtered_actions();
        if response.changed() {
            self.cursor = 0;
            self.scroll_actions = true;
        } else if let Some(step) = step {
            self.cursor = self.menu.page.advance(step, self.cursor, rows.len());
            self.scroll_actions = true;
        }
        self.cursor = self.cursor.min(rows.len().saturating_sub(1));
        let mut action = match pick.filter(|_| !response.changed()) {
            Some(Pick::Current) => {
                self.actions = false;
                rows.get(self.cursor).map(|r| r.0)
            }
            Some(Pick::Shortcut(Action::CopyDetails)) if self.menu.query.is_empty() => rows
                .iter()
                .find(|r| r.0 == Action::CopyDetails)
                .or_else(|| rows.iter().find(|r| r.0 == Action::Copy))
                .map(|r| r.0),
            Some(Pick::Shortcut(wanted)) => rows.iter().find(|r| r.0 == wanted).map(|r| r.0),
            None => None,
        };
        if rows.is_empty() {
            ui.weak("No matching actions");
            return None;
        }
        let scroll = std::mem::take(&mut self.scroll_actions);
        self.menu.page.begin(ui.ctx());
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 108.).clamp(96., 320.))
            .show(ui, |ui| {
                for (n, (a, label)) in rows.into_iter().enumerate() {
                    let title = if matches!(
                        a,
                        Action::Delete | Action::ClearUnpinned | Action::ClearStack
                    ) {
                        egui::RichText::new(label).color(ui.visuals().error_fg_color)
                    } else {
                        egui::RichText::new(label)
                    };
                    if n > 0
                        && self.menu.query.is_empty()
                        && matches!(
                            a,
                            Action::Plain | Action::Snippet | Action::Pin | Action::Delete
                        )
                    {
                        ui.separator();
                    }
                    let mut button = egui::Button::selectable(n == self.cursor, title);
                    if let Some((_, mods, key)) = bindings().into_iter().find(|r| r.0 == a)
                        && (self.menu.query.is_empty() || !matches!(key, Key::C | Key::Backspace))
                    {
                        button = button.shortcut_text(
                            ui.ctx()
                                .format_shortcut(&egui::KeyboardShortcut::new(mods, key)),
                        );
                    }
                    let row = ui.add(button);
                    self.menu.page.row(n, row.rect, ui.clip_rect());
                    if scroll && n == self.cursor {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() && !response.changed() {
                        action = Some(a);
                    }
                }
            });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::Launcher;

    #[test]
    fn action_terms_use_one_field_and_keywords_do_not_outrank_titles() {
        let app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.load(&app);
        let rows = deck.commands();
        assert!(rows[2].0 == Action::Plain);
        let save = rows.iter().position(|r| r.0 == Action::Snippet).unwrap();
        assert!(
            save > 2 && rows[save + 1].0 == Action::Question && rows[save + 2].0 == Action::Pin
        );
        for (action, mods, key) in bindings() {
            assert!(matches!(pick(key, mods, true), Some(Pick::Shortcut(h)) if h == action));
        }
        let mut search = |text: &str| {
            deck.menu.query = text.into();
            deck.filtered_actions()
                .into_iter()
                .map(|r| r.0)
                .collect::<Vec<_>>()
        };
        assert!(search("rich unformatted") == [Action::Plain]);
        assert!(search("template keyword") == [Action::Snippet]);
        assert!(search("EXPLAIN chat") == [Action::Question]);
        assert!(search("snippet explain").is_empty());
        assert!(search("paste")[0] == Action::Paste);
        assert!(search("clear stack").is_empty());
        deck.queue.push(0);
        deck.menu.query = "stack clear".into();
        assert!(deck.filtered_actions()[0].0 == Action::ClearStack);
        deck.run(&egui::Context::default(), &app, Action::ClearStack);
        assert!(deck.queue.is_empty());
        assert_eq!(deck.history.items.len(), 9);
    }

    #[test]
    fn empty_history_search_keeps_queue_actions_without_clip_actions() {
        let app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.load(&app);
        deck.query = "this-will-not-match-any-history-entry".into();
        deck.filter();
        assert!(deck.selected.is_none() && deck.commands().is_empty());
        deck.queue = vec![0];
        assert_eq!(deck.commands().len(), 3);
        deck.queue.push(1);
        for (terms, action) in [
            ("merge bullet", Action::Together(true)),
            ("join newline", Action::Together(false)),
            ("clear stack", Action::ClearStack),
        ] {
            deck.menu.query = terms.into();
            let rows = deck.filtered_actions();
            assert!(rows.len() == 1 && rows[0].0 == action);
        }
        deck.menu.query = "delete entry".into();
        assert!(deck.filtered_actions().is_empty());
        assert_eq!(deck.queue, [0, 1]);
    }

    #[test]
    fn filter_navigation_and_escape_leave_clip_selection_and_search_intact() {
        let app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut deck = Deck::default();
        let draw = |deck: &mut Deck, events| {
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        let key = |key, modifiers| {
            [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    modifiers,
                    physical_key: None,
                    pressed,
                    repeat: false,
                })
                .to_vec()
        };
        draw(&mut deck, vec![]);
        draw(&mut deck, vec![egui::Event::Text("clamp".into())]);
        let selection = deck.selected;
        assert_eq!(selection, Some(0));
        draw(&mut deck, key(Key::K, Modifiers::COMMAND));
        draw(&mut deck, key(Key::PageDown, Modifiers::NONE));
        assert!(deck.cursor > 0);
        draw(&mut deck, vec![egui::Event::Text("zzzzzzz".into())]);
        assert!(deck.actions && deck.filtered_actions().is_empty());
        assert_eq!(deck.cursor, 0);
        draw(&mut deck, key(Key::Enter, Modifiers::NONE));
        assert!(!deck.actions && deck.notice.is_empty());
        assert_eq!(deck.selected, selection);
        assert_eq!(deck.query, "clamp");
        draw(&mut deck, key(Key::K, Modifiers::COMMAND));
        draw(&mut deck, vec![egui::Event::Text("snippet".into())]);
        draw(&mut deck, key(Key::Enter, Modifiers::ALT));
        assert!(deck.actions && deck.draft.is_none() && deck.queue.is_empty());
        assert!(deck.back() && deck.actions && deck.menu.query.is_empty());
        assert!(deck.back() && !deck.actions);
        draw(&mut deck, vec![egui::Event::Text("_u64".into())]);
        assert_eq!(deck.query, "clamp_u64");
        draw(&mut deck, key(Key::K, Modifiers::COMMAND));
        draw(
            &mut deck,
            vec![egui::Event::Paste("ignored in demo".into())],
        );
        assert!(deck.menu.query.is_empty());
        draw(&mut deck, vec![egui::Event::Text("template".into())]);
        draw(&mut deck, key(Key::Enter, Modifiers::NONE));
        assert!(!deck.actions && deck.draft.is_some());
        assert_eq!(deck.query, "clamp_u64");
        assert_eq!(deck.selected, selection);
        draw(&mut deck, key(Key::K, Modifiers::COMMAND));
        draw(&mut deck, key(Key::Enter, Modifiers::ALT));
        assert_eq!(deck.queue, [0]);
        assert!(!deck.actions);
    }
}
