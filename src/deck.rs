//! Explicit clipboard history actions. The UI never monitors the OS clipboard.
use eframe::egui::{self, RichText};
use silex::{
    Launcher,
    clipboard::{self, History, Kind},
};

#[derive(Default)]
pub struct Deck {
    demo: Option<bool>,
    history: History,
    query: String,
    visible: Vec<usize>,
    queue: Vec<usize>,
    selected: Option<usize>,
    confirm: Option<usize>,
    markdown: bool,
    preview: bool,
    prepared: Option<Result<String, String>>,
    notice: String,
}

impl Deck {
    fn load(&mut self, app: &Launcher) {
        *self = Self {
            demo: Some(app.demo),
            ..Self::default()
        };
        if app.demo {
            let now = chrono::Utc::now().timestamp();
            self.history = History::decode(&format!(
                "1\t{now}\t0\t0\t0\t\tReview the launch checklist\tdemo.notes\tNotes\n0\t{now}\t1\t0\t0\t\thttps://example.org/\tdemo.browser\tBrowser\n0\t{now}\t3\t0\t0\t\t#9bdccc\tdemo.design\tDesign\n0\t{now}\t2\t0\t0\t\tfn main() {{\\n}}\tdemo.editor\tEditor\n"
            ));
        } else {
            match clipboard::snapshot(&app.home.join("share")) {
                Ok(h) => self.history = h,
                Err(e) => self.notice = e,
            }
        }
        self.filter();
    }
    fn filter(&mut self) {
        let now = chrono::Local::now();
        self.visible = self.history.search(
            &self.query,
            now.timestamp(),
            i64::from(now.offset().local_minus_utc()),
        );
        if self.selected.is_none_or(|i| !self.visible.contains(&i)) {
            self.selected = self.visible.first().copied();
        }
        self.confirm = None;
    }
    fn edit(&mut self, app: &Launcher, i: usize, delete: bool) {
        self.confirm = None;
        if !app.demo
            && let Err(e) =
                clipboard::edit_selected(&app.home.join("share"), i, &self.history.items[i], delete)
        {
            self.notice = e;
            return;
        }
        if delete {
            self.prepared = None;
            self.history.items.remove(i);
            self.queue.retain(|&n| n != i);
            for n in &mut self.queue {
                if *n > i {
                    *n -= 1;
                }
            }
            self.selected = None;
        } else {
            self.history.items[i].pinned = !self.history.items[i].pinned;
        }
        self.notice.clear();
        self.filter();
    }
    fn toggle(&mut self, id: usize) {
        self.prepared = None;
        if let Some(pos) = self.queue.iter().position(|&n| n == id) {
            self.queue.remove(pos);
        } else if self.history.items[id].kind != Kind::Image {
            self.queue.push(id);
        }
    }
    fn deck(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let previous = self.markdown;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.markdown, false, "Lines");
            ui.selectable_value(&mut self.markdown, true, "Markdown");
            if ui
                .add_enabled(self.queue.len() > 1, egui::Button::new("Rotate"))
                .clicked()
            {
                self.queue.rotate_left(1);
                self.prepared = None;
            }
            if ui.button("Clear queue").clicked() {
                self.queue.clear();
                self.prepared = None;
            }
        });
        if self.queue.is_empty() {
            ui.weak("Add text clips from History to compose a paste.");
            return;
        }
        if previous != self.markdown {
            self.prepared = None;
        }
        let prepared = self
            .prepared
            .get_or_insert_with(|| self.history.together(&self.queue, self.markdown));
        match prepared.as_ref() {
            Ok(text) => {
                if ui
                    .add_enabled(!app.demo, egui::Button::new("Copy combined text"))
                    .clicked()
                {
                    ui.ctx().copy_text(text.clone());
                    self.notice = "Copied combined text".into();
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.monospace(text.chars().take(8192).collect::<String>());
                    if text.chars().nth(8192).is_some() {
                        ui.weak("Preview truncated. Copy includes all text.");
                    }
                });
            }
            Err(e) => {
                ui.weak(e);
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let first = self.demo != Some(app.demo);
        if first {
            self.load(app);
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Clipboard");
            ui.selectable_value(&mut self.preview, false, "History");
            ui.selectable_value(
                &mut self.preview,
                true,
                format!("Paste Deck · {}", self.queue.len()),
            );
            if app.demo {
                ui.weak("Demo · copying disabled");
            } else if ui.button("Refresh").clicked() {
                self.load(app);
            }
        });
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if self.preview {
            self.deck(ui, app);
            return;
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .hint_text("Search text, from:App, type:link or today"),
        );
        if first {
            response.request_focus();
        }
        if response.changed() {
            self.filter();
        }
        if self.visible.is_empty() {
            ui.weak("No matching clips");
            return;
        }
        if let Some(i) = self.selected {
            let clip = &self.history.items[i];
            let text = clip.kind != Kind::Image;
            let pinned = clip.pinned;
            let queued = self.queue.contains(&i);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!app.demo && text, egui::Button::new("Copy"))
                    .clicked()
                {
                    ui.ctx().copy_text(self.history.items[i].text.clone());
                    self.notice = "Copied".into();
                }
                if ui
                    .add_enabled(
                        text,
                        egui::Button::new(if queued {
                            "Remove from deck"
                        } else {
                            "Add to deck"
                        }),
                    )
                    .clicked()
                {
                    self.toggle(i);
                }
                if ui.button(if pinned { "Unpin" } else { "Pin" }).clicked() {
                    self.edit(app, i, false);
                }
                if self.confirm == Some(i) {
                    if ui.button("Confirm delete").clicked() {
                        self.edit(app, i, true);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                } else if ui.button("Delete").clicked() {
                    self.confirm = Some(i);
                }
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().show_rows(ui, 34., self.visible.len(), |ui, range| {
            for idx in range {
                let id = self.visible[idx];
                let c = &self.history.items[id];
                let text = if c.kind == Kind::Image {
                    format!("Image · {} × {}", c.width, c.height)
                } else {
                    c.text
                        .chars()
                        .take(100)
                        .collect::<String>()
                        .replace(['\n', '\r', '\t'], " ")
                };
                ui.horizontal(|ui| {
                    if let Some(n) = self.queue.iter().position(|&i| i == id) {
                        ui.weak(format!("#{}", n + 1));
                    }
                    if c.pinned {
                        ui.strong("★");
                    }
                    if !c.app.is_empty() {
                        ui.weak(&c.app);
                    }
                    if ui
                        .add(
                            egui::Button::selectable(
                                self.selected == Some(id),
                                RichText::new(text),
                            )
                            .truncate(),
                        )
                        .clicked()
                    {
                        self.selected = Some(id);
                        self.confirm = None;
                        self.notice.clear();
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_deck_reconciles_changes() {
        let mut deck = Deck::default();
        let app = Launcher::new(std::path::PathBuf::new(), true);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
        });
        assert_eq!(deck.visible.len(), 4);
        deck.toggle(2);
        deck.toggle(0);
        deck.edit(&app, 0, true);
        assert_eq!(deck.queue, [1]);
        assert_eq!(
            deck.history.together(&deck.queue, true).unwrap(),
            "- #9bdccc"
        );
        deck.edit(&app, 1, false);
        assert_eq!(deck.visible[0], 1);
        deck.query = "from:browser".into();
        deck.filter();
        assert_eq!(deck.visible, [0]);
    }
}
