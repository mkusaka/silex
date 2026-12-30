//! Paste Deck and Paste Together share the clipboard action search rules.
use super::{Command, Key, Modifiers, egui, exact_key};
use crate::desktop::navigation::{Page, Step};

#[derive(Default)]
pub(super) struct Menu {
    pub(super) query: String,
    index: usize,
    page: Page,
    initialized: bool,
}

impl Menu {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        entries: Vec<(Command, &'static str)>,
        demo: bool,
    ) -> (bool, Option<Command>) {
        use Command::*;
        let id = egui::Id::new("paste-deck-action-query");
        if !std::mem::replace(&mut self.initialized, true) {
            egui::TextEdit::store_state(ui.ctx(), id, Default::default());
        }
        ui.memory_mut(|m| m.request_focus(id));
        let step = Step::filtered_list(ui.ctx(), !self.query.is_empty());
        let enter = exact_key(ui, Modifiers::NONE, Key::Enter);
        let cmd = Modifiers::COMMAND;
        let shortcut = if exact_key(ui, cmd, Key::D) {
            Some(Close)
        } else if exact_key(ui, Modifiers::ALT, Key::Enter) {
            Some(Rotate(1))
        } else if exact_key(ui, cmd, Key::Enter) {
            Some(Together(false))
        } else if self.query.is_empty() && exact_key(ui, cmd, Key::Backspace) {
            Some(Clear)
        } else {
            None
        };
        if demo {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text("Search actions…")
                .char_limit(256)
                .desired_width(f32::INFINITY),
        );
        let rows = crate::deck::actions::ranked(entries, &self.query, |cmd| match cmd {
            Together(markdown) => super::together_keywords(markdown),
            _ => "",
        });
        if edit.changed() {
            self.index = 0;
        } else if let Some(step) = step {
            self.index = self.page.advance(step, self.index, rows.len());
        }
        self.index = self.index.min(rows.len().saturating_sub(1));
        let close = enter && !edit.changed();
        let mut action = if close {
            rows.get(self.index).map(|r| r.0)
        } else {
            shortcut.filter(|command| !edit.changed() && rows.iter().any(|r| r.0 == *command))
        };
        if rows.is_empty() {
            ui.weak("No matching actions");
            return (close, None);
        }
        self.page.begin(ui.ctx());
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 104.).clamp(96., 300.))
            .show(ui, |ui| {
                for (n, (command, label)) in rows.into_iter().enumerate() {
                    let mut title = egui::RichText::new(label);
                    if matches!(command, Clear | Drop) {
                        title = title.color(ui.visuals().error_fg_color);
                    }
                    let row = ui.selectable_label(n == self.index, title);
                    self.page.row(n, row.rect, ui.clip_rect());
                    if n == self.index && (step.is_some() || edit.changed()) {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() && !edit.changed() {
                        action = Some(command);
                    }
                }
            });
        (close, action)
    }
}
