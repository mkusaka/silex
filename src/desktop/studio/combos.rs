//! Search and compose complete emoji clusters. No simulated paste or OS reads.
mod bitmap;
mod picker;
use super::{Launcher, Panel, egui};
use egui::{Key, RichText};
use silex::emoji::combos::{self, Store};

#[derive(Clone, Default)]
pub(super) struct Grid {
    store: Store,
    favorites: silex::emoji::favorites::Store,
    unreadable_favorites: bool,
    pinned: usize,
    cache: bitmap::Cache,
    menu: bool,
    scroll: f32,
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
        match silex::emoji::favorites::Store::load(&app.home, app.demo) {
            Ok(favorites) => self.favorites = favorites,
            Err(err) => {
                self.unreadable_favorites = true;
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
        if self.menu {
            self.menu = false;
            return true;
        }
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
            let (preview, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.), egui::Sense::hover());
            self.cache.paint(
                ui.painter(),
                preview,
                &self.draft,
                44.,
                ui.visuals().text_color(),
            );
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

#[test]
fn command_p_ignores_combos_and_drafts_and_unpins_from_actions() {
    let mut app = Launcher::new(Default::default(), true);
    app.mode = "emoji".into();
    let mut panel = Panel::new(app);
    let ctx = egui::Context::default();
    let frame = |panel: &mut Panel, key: Option<Key>| {
        let modifiers = egui::Modifiers::COMMAND;
        let events = key
            .into_iter()
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .collect();
        let input = egui::RawInput {
            modifiers,
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| panel.emoji_ui(ctx));
    };
    frame(&mut panel, None);
    panel.selected = 0;
    frame(&mut panel, Some(Key::P));
    assert_eq!(panel.studio.emoji.pinned, 0);
    panel.selected = panel
        .studio
        .emoji
        .hits
        .iter()
        .position(|(_, g)| g == "🔥")
        .unwrap();
    frame(&mut panel, Some(Key::P));
    assert_eq!(panel.selected, 0);
    assert_eq!(panel.studio.emoji.pinned, 1);
    assert_eq!(panel.studio.emoji.hits[0].1, "🔥");
    panel.studio.emoji.append("🚀");
    frame(&mut panel, Some(Key::P));
    assert_eq!(panel.studio.emoji.pinned, 1);
    panel.studio.emoji.draft.clear();
    frame(&mut panel, Some(Key::K));
    assert!(panel.studio.emoji.menu);
    frame(&mut panel, Some(Key::P));
    assert!(!panel.studio.emoji.menu);
    assert_eq!(panel.studio.emoji.pinned, 0);
}
