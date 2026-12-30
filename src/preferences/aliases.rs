//! Aliases stay editable when their targets are hidden or no longer installed.
use super::{Launcher, Preferences, egui, shortcuts::unavailable};

impl Preferences {
    pub(super) fn aliases(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        ui.heading("Aliases");
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        let mut entries = app.profile.aliases().iter().collect::<Vec<_>>();
        entries.sort_by_key(|(_, alias)| *alias);
        if entries.is_empty() {
            ui.weak("No aliases");
            return;
        }
        let mut pos = entries
            .iter()
            .position(|(id, _)| **id == self.selected)
            .unwrap_or(0);
        let mut edit = false;
        let mut remove = false;
        let mut save = false;
        if self.editing_alias {
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut self.alias).char_limit(16));
                field.request_focus();
                save = ui.button("Save alias").clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Cancel").clicked() {
                    self.editing_alias = false;
                    self.message.clear();
                }
            });
        } else {
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowUp) {
                    pos = pos.saturating_sub(1);
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    pos = (pos + 1).min(entries.len() - 1);
                }
                edit = i.key_pressed(egui::Key::Enter);
                remove = i.key_pressed(egui::Key::Backspace);
            });
        }
        ui.add_enabled_ui(!self.editing_alias, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (index, &(id, alias)) in entries.iter().enumerate() {
                    let label = app
                        .preference_rows()
                        .iter()
                        .find(|r| r.key == *id)
                        .map_or_else(|| unavailable(id), |r| r.title.clone());
                    ui.horizontal(|ui| {
                        let row =
                            ui.selectable_label(index == pos, format!("{alias}   ·   {label}"));
                        if row.clicked() {
                            pos = index;
                            edit = true;
                        }
                        if pos == index && self.selected != *id {
                            row.scroll_to_me(None);
                        }
                        if ui.button("Remove").clicked() {
                            pos = index;
                            remove = true;
                        }
                    });
                }
            });
        });
        let (key, alias) = entries[pos];
        self.selected.clone_from(key);
        if remove || save {
            let value = if remove {
                String::new()
            } else {
                self.alias.trim().to_lowercase()
            };
            if value.is_empty() {
                self.selected = entries
                    .get(pos + 1)
                    .or_else(|| pos.checked_sub(1).and_then(|i| entries.get(i)))
                    .map_or_else(String::new, |(id, _)| (*id).clone());
            }
            let key = key.clone();
            let args = if value.is_empty() {
                vec!["unalias", key.as_str()]
            } else {
                vec!["alias", key.as_str(), value.as_str()]
            };
            self.update(app, &args, |p| {
                p.set_alias(&key, &value).map_err(String::from)
            });
            if self.failed {
                self.selected = key;
            } else {
                self.editing_alias = false;
            }
        } else if edit {
            self.alias.clone_from(alias);
            self.editing_alias = true;
            self.message.clear();
        }
    }
}
