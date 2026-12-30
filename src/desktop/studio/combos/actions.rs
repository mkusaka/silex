use super::*;
use egui::{Align2, Modifiers, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Copy,
    Paste,
    Favorite,
    Make,
    Add,
    Save,
    Rename,
    Remove,
    Undo,
    Clear,
    Cancel,
    DropSlot(usize),
}

impl Grid {
    pub(super) fn handle_keys(&mut self, ui: &egui::Ui, query: &str) -> Option<Action> {
        use Action::*;
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        if key(Modifiers::COMMAND, Key::K) {
            self.menu = !self.menu;
            self.menu_index = 0;
        }
        if !self.drafting && key(Modifiers::COMMAND, Key::P) {
            return Some(Favorite);
        }
        if self.menu {
            return None;
        }
        if self.drafting && query.is_empty() {
            if key(Modifiers::COMMAND, Key::Backspace) {
                return Some(Clear);
            }
            if key(Modifiers::NONE, Key::Backspace) {
                return Some(Undo);
            }
        }
        if self.drafting && key(Modifiers::COMMAND, Key::Enter) {
            return Some(Save);
        }
        if key(Modifiers::ALT, Key::Enter) || key(Modifiers::SHIFT, Key::Enter) {
            return Some(Add);
        }
        key(Modifiers::NONE, Key::Enter).then_some(if self.drafting { Add } else { Copy })
    }

    fn actions(&self, app: &Launcher, query: &str, selected: usize) -> Vec<(Action, &'static str)> {
        use Action::*;
        let glyph = self.hits.get(selected).map(|v| v.1.as_str());
        let mut items = Vec::new();
        let append = glyph
            .or_else(|| self.drafting.then_some(query))
            .is_some_and(|g| {
                combos::run(g).is_some() && combos::run(&format!("{}{g}", self.draft)).is_some()
            });
        if self.drafting {
            if append {
                items.push((Add, "Add to Combo"));
            }
            if !self.draft.is_empty() {
                items.extend([(Save, "Save Combo…"), (Undo, "Remove Last Emoji")]);
            }
            items.push((Cancel, "Cancel Combo"));
        } else {
            if let Some(glyph) = glyph {
                items.push((Copy, "Copy"));
                if !app.demo
                    && crate::clipboard_os::SUPPORTED
                    && app
                        .options
                        .get("clipboard.enabled")
                        .and_then(|v| v.as_bool())
                        != Some(false)
                {
                    items.push((Paste, "Paste in 3s"));
                }
                if self.store.name(glyph).is_some() {
                    items.extend([(Rename, "Rename Combo…"), (Remove, "Remove Combo…")]);
                } else {
                    items.push((
                        Favorite,
                        if self.favorites.contains(glyph) {
                            "Unpin Favorite"
                        } else {
                            "Pin Favorite"
                        },
                    ));
                }
                if append {
                    items.push((Add, "Add to Combo    Alt + Enter"));
                }
            }
            items.push((Make, "Make a Combo…"));
            if combos::run(query).is_some() {
                items.push((Save, "Save Combo…"));
            }
        }
        items
    }

    pub(super) fn popup(
        &mut self,
        ui: &egui::Ui,
        app: &Launcher,
        query: &str,
        selected: usize,
    ) -> Option<Action> {
        let items = self.actions(app, query, selected);
        let n = items.len();
        self.menu_index = self.menu_index.min(n - 1);
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(Key::ArrowDown) {
            self.menu_index = (self.menu_index + 1) % n;
        }
        if key(Key::ArrowUp) {
            self.menu_index = (self.menu_index + n - 1) % n;
        }
        let mut action = key(Key::Enter).then_some(items[self.menu_index].0);
        let response = egui::Area::new("emoji-actions".into())
            .movable(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -40.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(216.);
                    for (index, (kind, label)) in items.into_iter().enumerate() {
                        if ui
                            .selectable_label(self.menu_index == index, label)
                            .clicked()
                        {
                            action = Some(kind);
                        }
                    }
                });
            })
            .response;
        if response.clicked_elsewhere() {
            self.menu = false;
        }
        action
    }

    pub(super) fn execute(
        &mut self,
        action: Action,
        ui: &egui::Ui,
        app: &Launcher,
        query: &mut String,
        selected: &mut usize,
    ) {
        use Action::*;
        self.menu = false;
        let hit = self.hits.get(*selected).cloned();
        match action {
            Make => {
                self.drafting = true;
                self.draft.clear();
                self.message.clear();
                self.scroll = self.layout().reveal(*selected, self.scroll, 308.);
            }
            Cancel => {
                self.back(query, selected);
            }
            Clear => {
                self.draft.clear();
                self.message.clear();
            }
            Undo => {
                combos::pop(&mut self.draft);
                self.message.clear();
            }
            DropSlot(i) => {
                let mut items = combos::clusters(&self.draft).unwrap_or_default();
                if i < items.len() {
                    items.remove(i);
                    self.draft = items.concat();
                    self.message.clear();
                }
            }
            Add => {
                let Some(glyph) = hit
                    .as_ref()
                    .map(|v| v.1.as_str())
                    .or_else(|| self.drafting.then_some(query.as_str()))
                else {
                    return;
                };
                if glyph.is_empty() {
                    return;
                }
                let len = self.draft.len();
                self.append(glyph);
                if self.draft.len() > len {
                    if !query.is_empty() {
                        query.clear();
                        self.rebuild(query);
                        *selected = 0;
                        self.scroll = 0.;
                    } else {
                        self.scroll = self.layout().reveal(*selected, self.scroll, 308.);
                    }
                }
            }
            Save if self.drafting => {
                if self.draft.is_empty() {
                    self.message = "Pick at least one emoji first".into();
                } else {
                    self.edit(&self.draft.clone());
                }
            }
            Save | Copy if hit.is_none() || action == Save => {
                if let Some(glyph) = combos::run(query) {
                    self.edit(&glyph);
                }
            }
            _ => {
                let Some((name, glyph)) = hit else { return };
                if self.drafting {
                    return;
                }
                match action {
                    Favorite if self.store.name(&glyph).is_none() => {
                        self.favorite(app, query, selected, &glyph, &name)
                    }
                    Rename | Remove => {
                        self.edit(&glyph);
                        self.confirm = action == Remove;
                    }
                    Paste => {
                        self.message = crate::clipboard_os::paste_back(ui.ctx(), app, &glyph)
                            .map_or_else(|e| e, |()| "Switch to the target within 3 seconds".into())
                    }
                    Copy => {
                        if app.demo {
                            self.message = "Demo · clipboard unchanged".into();
                        } else {
                            ui.ctx().copy_text(glyph);
                            self.message = "Copied".into();
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
