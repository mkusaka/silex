//! Search and compose complete emoji clusters. No simulated paste or OS reads.
use super::{Launcher, Panel, egui};
use egui::{Key, RichText};
use silex::emoji::combos::{self, Store};

#[derive(Clone, Default)]
pub(super) struct Grid {
    store: Store,
    ready: bool,
    editing: bool,
    draft: String,
    name: String,
    focus: bool,
    message: String,
    failed: bool,
    confirm: bool,
    loaded_query: Option<String>,
    hits: Vec<(String, String)>,
}
impl Grid {
    fn enter(&mut self, app: &Launcher, query: &mut String) {
        self.ready = true;
        self.focus = true;
        match Store::load(&app.home, app.demo) {
            Ok(store) => self.store = store,
            Err(err) => {
                self.failed = true;
                self.message = err;
            }
        }
        if app.demo {
            match app.options.get("_card").and_then(|c| c.as_str()) {
                Some("combo") => self.edit("🌍👨‍🚀🔫👨‍🚀"),
                Some("combo-new") => self.edit("🦆🔪"),
                Some("combo-offer") => *query = "🦆🔪".into(),
                _ => {}
            }
        }
    }
    fn edit(&mut self, glyphs: &str) {
        self.draft = glyphs.into();
        self.name = self.store.name(glyphs).unwrap_or_default().into();
        self.editing = true;
        self.focus = true;
        self.confirm = false;
        if !self.failed {
            self.message.clear();
        }
    }
    fn append(&mut self, glyphs: &str) {
        if let Some(value) = combos::run(&format!("{}{glyphs}", self.draft)) {
            self.draft = value;
            self.message.clear();
        } else {
            self.message = "Choose up to six emoji".into();
        }
    }
    fn back(&mut self) -> bool {
        if self.editing {
            self.editing = false;
            self.confirm = false;
        } else if !self.draft.is_empty() {
            self.draft.clear();
        } else {
            return false;
        }
        self.focus = true;
        true
    }
    fn commit(&mut self, app: &Launcher, remove: bool) -> Result<(), String> {
        if self.failed {
            return Err("Cannot overwrite unreadable combos".into());
        }
        let mut next = self.store.clone();
        if remove {
            next.remove(&self.draft);
        } else {
            next.put(&self.draft, &self.name)?;
        }
        next.save(&app.home, app.demo)?;
        self.store = next;
        self.editing = false;
        self.draft.clear();
        self.name.clear();
        self.loaded_query = None;
        self.focus = true;
        self.message = if app.demo {
            "Preview updated"
        } else if remove {
            "Combo removed"
        } else {
            "Combo saved"
        }
        .into();
        Ok(())
    }
    fn form(&mut self, ui: &mut egui::Ui, app: &Launcher, query: &mut String) {
        let existing = self.store.name(&self.draft).is_some();
        ui.horizontal(|ui| {
            if ui.button("Back").clicked() {
                self.back();
            }
            ui.heading(if existing {
                "Edit Emoji Combo"
            } else {
                "Save Emoji Combo"
            });
        });
        ui.add_space(30.);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(&self.draft).size(39.));
            ui.add_space(14.);
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .desired_width(380.)
                    .char_limit(48)
                    .hint_text("Name this combo"),
            );
            if std::mem::take(&mut self.focus) {
                input.request_focus();
            }
            if input.changed() {
                self.confirm = false;
            }
            ui.weak(format!("{} / 48 bytes", self.name.len()));
            ui.add_space(10.);
            let save = ui.button("Save combo").clicked()
                || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            let remove = existing
                && ui
                    .button(if self.confirm {
                        "Confirm removal"
                    } else {
                        "Remove combo"
                    })
                    .clicked();
            if remove && !self.confirm {
                self.confirm = true;
            } else if save || remove {
                match self.commit(app, remove) {
                    Ok(()) => query.clear(),
                    Err(e) => self.message = e,
                }
            }
            ui.weak(&self.message);
        });
    }
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &Launcher,
        query: &mut String,
        selected: &mut usize,
    ) -> bool {
        if !self.ready {
            self.enter(app, query);
        }
        if self.editing {
            self.form(ui, app, query);
            return false;
        }
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = ui.button("Back").clicked();
            let input = ui.add(
                egui::TextEdit::singleline(query)
                    .hint_text("Search emoji and symbols…")
                    .char_limit(256)
                    .font(egui::FontId::proportional(19.))
                    .frame(false)
                    .desired_width((ui.available_width() - 122.).max(80.)),
            );
            if std::mem::take(&mut self.focus) {
                input.request_focus();
            }
            if input.changed() {
                *selected = 0;
            }
            if let Some(value) = combos::run(query)
                && ui
                    .button(if self.store.name(&value).is_some() {
                        "Edit combo"
                    } else {
                        "Save combo"
                    })
                    .clicked()
            {
                self.edit(&value);
            }
        });
        if self.loaded_query.as_ref() != Some(query) {
            self.hits = self.store.search(query, 4096);
            self.loaded_query = Some(query.clone());
        }
        let cols = ((ui.available_width() / 56.) as usize).clamp(4, 14);
        let end = self.hits.len().saturating_sub(1);
        let (up, down, left, right, enter, append) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::Enter),
                i.modifiers.shift,
            )
        });
        if up {
            *selected = selected.saturating_sub(cols);
        }
        if down {
            *selected = selected.saturating_add(cols);
        }
        if left {
            *selected = selected.saturating_sub(1);
        }
        if right {
            *selected = selected.saturating_add(1);
        }
        *selected = (*selected).min(end);
        let mut copy = enter && !append;
        let mut add = enter && append;
        let mut edit = false;
        if self.hits.is_empty() {
            ui.weak("No matching emoji");
        }
        ui.add_space(6.);
        let size = (ui.available_width() - (cols - 1) as f32 * 4.) / cols as f32;
        ui.spacing_mut().item_spacing = egui::vec2(4., 4.);
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("emoji-grid", query.as_str()))
            .max_height((ui.available_height() - 86.).max(50.))
            .auto_shrink([false, false]);
        if up || down || left || right {
            scroll =
                scroll.vertical_scroll_offset(((*selected / cols) as f32 * 49. - 105.).max(0.));
        }
        scroll.show_rows(ui, 45., self.hits.len().div_ceil(cols), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for i in row * cols..((row + 1) * cols).min(self.hits.len()) {
                        let (title, glyph) = &self.hits[i];
                        let font = if self.store.name(glyph).is_some() {
                            13.
                        } else {
                            24.
                        };
                        let item = ui
                            .add_sized(
                                [size, 45.],
                                egui::Button::selectable(
                                    *selected == i,
                                    RichText::new(glyph).size(font),
                                )
                                .truncate(),
                            )
                            .on_hover_text(title);
                        if item.clicked() {
                            *selected = i;
                            add = append;
                            copy = !append;
                        }
                    }
                });
            }
        });
        if let Some((title, glyph)) = self.hits.get(*selected).cloned() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&glyph).size(18.));
                ui.label(title);
                copy |= ui.button("Copy").clicked();
                add |= ui.button("Add to combo").clicked();
                edit = self.store.name(&glyph).is_some() && ui.button("Edit combo").clicked();
            });
            if add {
                self.append(&glyph);
            } else if edit {
                self.edit(&glyph);
            } else if copy {
                if app.demo {
                    self.message = "Demo · clipboard unchanged".into();
                } else {
                    ui.ctx().copy_text(glyph);
                    self.message = "Copied".into();
                }
            }
        }
        if !self.draft.is_empty() {
            ui.horizontal(|ui| {
                ui.label(&self.draft);
                if ui.button("Undo").clicked() {
                    combos::pop(&mut self.draft);
                }
                if ui.button("Clear").clicked() {
                    self.draft.clear();
                }
                if !self.draft.is_empty() && ui.button("Name combo").clicked() {
                    self.edit(&self.draft.clone());
                }
            });
        }
        ui.weak(if self.message.is_empty() {
            "Shift + Enter adds the selected emoji to a combo"
        } else {
            &self.message
        });
        leave
    }
}
impl Panel {
    pub(crate) fn emoji_ui(&mut self, ctx: &egui::Context) {
        let mut leave = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.studio.color())
                    .corner_radius(18)
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                leave = self
                    .studio
                    .emoji
                    .show(ui, &self.app, &mut self.query, &mut self.selected);
            });
        if leave && !self.emoji_back() {
            let _ = self.app.set_mode("root");
            self.query.clear();
            self.refresh();
        }
    }
    pub(crate) fn emoji_back(&mut self) -> bool {
        if self.studio.emoji.back() {
            return true;
        }
        if !self.app.demo {
            self.studio.emoji = Grid::default();
        }
        false
    }
}

#[test]
fn combo_cards_and_draft_edits_are_isolated() {
    for card in ["combo", "combo-new", "combo-offer"] {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "emoji".into();
        app.options.insert("_card".into(), card.into());
        let mut panel = Panel::new(app);
        let ctx = egui::Context::default();
        let frame = ctx.run(Default::default(), |ctx| panel.emoji_ui(ctx));
        assert!(!frame.shapes.is_empty());
        let grid = &mut panel.studio.emoji;
        assert_eq!(grid.editing, card != "combo-offer");
        match card {
            "combo" => assert_eq!(grid.name, "Always Has Been"),
            "combo-offer" => assert_eq!(panel.query, "🦆🔪"),
            _ => {
                grid.name = "Duck Hunt".into();
                grid.commit(&panel.app, false).unwrap();
                assert_eq!(grid.store.name("🦆🔪"), Some("Duck Hunt"));
                grid.append("🌍");
                grid.append("👨‍🚀");
                assert_eq!(grid.draft, "🌍👨‍🚀");
                assert!(grid.back());
                assert!(grid.draft.is_empty());
            }
        }
    }
}
