//! The root action menu uses the same scoped listener, owned snapshot and
//! explicit transfer confirmation as the Preferences item recorder.
use super::{Launcher, bindings, egui};
use crate::preferences::{Page, Preferences};

impl Preferences {
    pub(crate) fn root_shortcut_defaults(app: &Launcher) -> Self {
        let mut prefs = Self::default();
        if app.demo {
            prefs
                .bindings
                .saved
                .insert(app.demo_terminal_key().to_owned(), "Alt+T".into());
        }
        prefs
    }

    pub(crate) fn item_chord(&self, key: &str) -> Option<&str> {
        self.bindings.saved.get(key).map(String::as_str)
    }

    pub(crate) fn load_item_menu(&mut self, app: &Launcher) {
        self.bindings.open(app, "");
    }

    pub(crate) fn edit_root_shortcut(
        &mut self,
        app: &Launcher,
        key: &str,
        delete: bool,
    ) -> Result<(), String> {
        if bindings::target(app, key).is_none() {
            return Err("Item unavailable".into());
        }
        if self.bindings.read_only || !self.bindings.message.is_empty() {
            return Err("Review the item shortcuts in Settings before editing.".into());
        }
        if delete {
            return self.bindings.remove_saved(app, key);
        }
        self.page = Page::Bindings;
        self.bindings.select(key);
        self.bindings.recording = true;
        Ok(())
    }

    pub(crate) fn close_root_shortcut(&mut self) {
        self.bindings.cancel_recording();
        self.page = Page::Overview;
    }

    pub(crate) fn root_shortcut_panel(&mut self, ui: &mut egui::Ui, app: &Launcher) -> bool {
        let editor = &mut self.bindings;
        let Some(row) = bindings::target(app, &editor.selected) else {
            return true;
        };
        if ui.input(|i| !i.focused || i.key_pressed(egui::Key::Escape)) {
            return true;
        }
        let was_listening = editor.recording;
        let was_transferring = editor.transfer.is_some();
        editor.recorder_input(ui, app);
        let existing = editor.saved.get(&editor.selected);
        ui.heading(if existing.is_some() {
            "Change Hotkey"
        } else {
            "Configure Hotkey"
        });
        ui.add(egui::Label::new(&row.title).truncate());
        ui.separator();
        if let Some(chord) = existing {
            ui.weak(format!("Current shortcut   {chord}"));
        }
        if editor.recording {
            super::held_modifiers(ui);
            ui.label("Press a shortcut. Backspace removes a saved binding.");
        } else {
            ui.strong(if editor.draft.is_empty() {
                "No shortcut"
            } else {
                editor.draft.as_str()
            });
        }
        if !editor.message.is_empty() {
            ui.label(&editor.message);
        }
        let assign = !was_listening
            && !was_transferring
            && ui.input_mut(|input| {
                input.events.iter().any(|event| {
                    matches!(event, egui::Event::Key {
                key: egui::Key::Enter, pressed:true, repeat:false, modifiers, ..
            } if modifiers.is_none())
                }) && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            if !editor.recording && ui.button("Record again").clicked() {
                editor.transfer = None;
                editor.recording = true;
                editor.message.clear();
            }
            if !editor.recording
                && !editor.draft.is_empty()
                && (ui
                    .button(if editor.transfer.is_some() {
                        "Replace"
                    } else {
                        "Assign shortcut"
                    })
                    .clicked()
                    || assign)
            {
                editor.save_binding(app, false);
            }
            if editor.saved.contains_key(&editor.selected) && ui.button("Remove shortcut").clicked()
            {
                editor.save_binding(app, true);
            }
            close = ui.button("Done").clicked();
        });
        ui.weak(if app.demo {
            "Demo changes stay in memory."
        } else {
            "Esc returns to search."
        });
        close
    }
}
