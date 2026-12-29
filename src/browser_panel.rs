//! Tab, window, and menu selection with explicit live reads.
use eframe::egui::{self, Key, RichText};
use silex::{
    Launcher,
    browser::{self, Item},
};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

enum Outcome {
    Rows(Vec<Item>),
    Applied,
}

#[derive(Default)]
pub struct BrowserPanel {
    mode: String,
    demo: bool,
    items: Vec<Item>,
    search: String,
    selected: usize,
    confirm: Option<&'static str>,
    edit: Option<(Item, String, String)>,
    notice: String,
    job: Option<Receiver<Result<Outcome, String>>>,
    loaded: bool,
    focus: bool,
}

impl BrowserPanel {
    fn launch(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<Outcome, String> + Send + 'static,
    ) {
        if self.job.is_some() || self.demo {
            return;
        }
        self.confirm = None;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.job = Some(rx);
        self.notice.clear();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        self.items.clear();
        self.loaded = false;
        self.edit = None;
        self.selected = 0;
        let mode = self.mode.clone();
        if self.demo {
            self.items = browser::snapshot(&mode, true).unwrap_or_default();
            self.loaded = true;
        } else {
            self.launch(ctx, move || {
                browser::snapshot(&mode, false).map(Outcome::Rows)
            });
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = self.job.as_ref() else { return };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("Desktop request interrupted".into()),
        };
        self.job = None;
        match result {
            Ok(Outcome::Rows(rows)) => {
                self.items = rows;
                self.loaded = true;
                self.focus = true;
            }
            Ok(Outcome::Applied) => {
                self.notice = "Action requested. Refresh to reload the list.".into();
                self.items.clear();
                self.loaded = false;
            }
            Err(message) => self.notice = message,
        }
    }
    fn begin_edit(&mut self, app: &Launcher, row: Item) {
        self.confirm = None;
        match browser::suggestion(app, &row) {
            Ok((kw, name)) => self.edit = Some((row, kw, name)),
            Err(e) => self.notice = e,
        }
    }
    fn form(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let Some((row, kw, name)) = self.edit.as_mut() else {
            return;
        };
        let mut cancel = false;
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.heading("New Quicklink");
            ui.weak(&row.app);
            ui.add(egui::Label::new(&row.url).wrap().selectable(true));
            ui.add_space(8.);
            ui.label("Keyword");
            ui.add(egui::TextEdit::singleline(kw).char_limit(128));
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(512));
            ui.weak("Saving stores this full address in your profile. Check its query and fragment first.");
            ui.horizontal(|ui|{
                if ui.add_enabled(!app.demo && !kw.trim().is_empty() && !name.trim().is_empty(),egui::Button::new("Save Quicklink")).clicked(){
                    match browser::save_page(app,row,kw,name){
                        Ok(_)=>{self.notice="Quicklink saved".into();cancel=true;}
                        Err(e)=>self.notice=e,
                    }
                }
                if ui.button("Cancel").clicked(){self.notice="Review cancelled".into();cancel=true;}
            });
        });
        if cancel {
            self.edit = None;
            self.focus = true;
        }
    }
    fn act(&mut self, ctx: &egui::Context, row: Item, op: &'static str) {
        if self.demo || self.job.is_some() {
            return;
        }
        if matches!(op, "close" | "invoke") && self.confirm != Some(op) {
            self.confirm = Some(op);
            return;
        }
        self.launch(ctx, move || {
            browser::activate(&row, false, op).map(|_| Outcome::Applied)
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if self.mode != app.mode || self.demo != app.demo {
            *self = Self {
                mode: app.mode.clone(),
                demo: app.demo,
                focus: true,
                ..Default::default()
            };
            if self.demo {
                self.refresh(ui.ctx())
            }
        }
        self.poll(ui.ctx());
        let heading = match self.mode.as_str() {
            "windows" => "Switch Window",
            "menus" => "Search Menu Items",
            "save-tab" => "Save Current Page as Quicklink",
            _ => "Browser Tabs",
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading(heading);
            if self.job.is_some() {
                ui.spinner();
            } else if ui
                .button(if self.loaded { "Refresh" } else { "Load" })
                .clicked()
            {
                self.refresh(ui.ctx())
            }
            if self.demo {
                ui.weak("Demo · local actions disabled");
            }
        });
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if !self.loaded {
            if self.job.is_none() {
                ui.label(match self.mode.as_str(){
                "windows"=>"Load window titles and application names from the desktop.",
                "menus"=>"Load menu commands for the foreground application. Silex may need accessibility permission.",
                "save-tab"=>"Read the active page title and address from your browser to review before saving.",
                _=>"Load open browser tab titles and available addresses. No browser history is read."
            });
            }
            return;
        }
        if self.mode == "save-tab"
            && self.edit.is_none()
            && self.notice.is_empty()
            && let Some(row) = self.items.first().cloned()
        {
            self.begin_edit(app, row);
        }
        if self.edit.is_some() {
            self.form(ui, app);
            return;
        }
        if self.items.is_empty() {
            ui.weak("No items found. Check permissions or refresh.");
            return;
        }
        let input = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Filter titles, names or addresses")
                .desired_width(f32::INFINITY)
                .char_limit(256),
        );
        if self.focus {
            input.request_focus();
            self.focus = false;
        }
        if input.changed() {
            self.selected = 0;
            self.confirm = None;
        }
        let ranked = browser::rank(&self.items, &self.search);
        let (up, down, enter) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
            )
        });
        if up || down {
            self.confirm = None;
            self.selected = if up {
                self.selected.saturating_sub(1)
            } else {
                self.selected + 1
            };
        }
        self.selected = self.selected.min(ranked.len().saturating_sub(1));
        let Some(&index) = ranked.get(self.selected) else {
            ui.weak("No matches");
            return;
        };
        let mut row = self.items[index].clone();
        let primary = match self.mode.as_str() {
            "menus" => "invoke",
            "save-tab" => "save",
            _ => "focus",
        };
        let mut op = if enter && (input.has_focus() || input.lost_focus()) && self.confirm.is_none()
        {
            Some(primary)
        } else {
            None
        };
        let enabled = !self.demo && self.job.is_none();
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{} of {}", self.selected + 1, ranked.len()));
            if let Some(confirm) = self.confirm {
                ui.label(if confirm == "invoke" {
                    "Invoke selected menu item?"
                } else {
                    "Close selected item?"
                });
                if ui.button("Confirm").clicked() {
                    op = Some(confirm);
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
            } else {
                let label = match primary {
                    "invoke" => "Invoke…",
                    "save" => "Review",
                    _ => "Switch",
                };
                if ui
                    .add_enabled(enabled || primary == "save", egui::Button::new(label))
                    .clicked()
                {
                    op = Some(primary);
                }
                if self.mode == "windows"
                    && ui
                        .add_enabled(enabled, egui::Button::new("Minimize"))
                        .clicked()
                {
                    op = Some("minimize");
                }
                if matches!(self.mode.as_str(), "tabs" | "windows")
                    && ui
                        .add_enabled(enabled, egui::Button::new("Close…"))
                        .clicked()
                {
                    op = Some("close");
                }
                if self.mode == "tabs" && !row.url.is_empty() {
                    if ui.button("Save Quicklink").clicked() {
                        op = Some("save");
                    }
                    if ui
                        .add_enabled(enabled, egui::Button::new("Copy URL"))
                        .clicked()
                    {
                        ui.ctx().copy_text(row.url.clone());
                    }
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, &idx) in ranked.iter().enumerate() {
                    let item = &self.items[idx];
                    let title = if item.title.is_empty() {
                        item.url.as_str()
                    } else {
                        item.title.as_str()
                    };
                    let label = format!(
                        "{}  ·  {}{}",
                        title,
                        item.app,
                        if item.active { "  ·  Active" } else { "" }
                    );
                    let response = ui.add_sized(
                        [ui.available_width(), 30.],
                        egui::Button::selectable(
                            i == self.selected,
                            RichText::new(label).size(15.),
                        )
                        .truncate(),
                    );
                    if i == self.selected && (up || down) {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        self.selected = i;
                        self.confirm = None;
                        if response.double_clicked() && primary == "focus" && enabled {
                            row = item.clone();
                            op = Some("focus");
                        }
                    }
                    if !item.url.is_empty() {
                        ui.add(egui::Label::new(RichText::new(&item.url).weak()).truncate());
                    }
                }
            });
        if let Some(op) = op {
            if op == "save" {
                self.begin_edit(app, row)
            } else {
                self.act(ui.ctx(), row, op)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(panel: &mut BrowserPanel, app: &mut Launcher) {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
        });
    }
    #[test]
    fn all_demo_modes_are_offline_and_live_waits_for_load() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = BrowserPanel::default();
        for mode in ["tabs", "windows", "menus", "save-tab"] {
            app.mode = mode.into();
            frame(&mut panel, &mut app);
            assert!(panel.loaded && !panel.items.is_empty() && panel.job.is_none());
        }
        assert_eq!(panel.edit.as_ref().unwrap().1, "switchblade");
        app.demo = false;
        frame(&mut panel, &mut app);
        assert!(
            !panel.loaded && panel.job.is_none() && panel.items.is_empty() && panel.edit.is_none()
        );
    }
    #[test]
    fn invoke_and_close_require_a_second_action() {
        let ctx = egui::Context::default();
        let mut panel = BrowserPanel::default();
        let row = browser::snapshot("menus", true).unwrap().pop().unwrap();
        panel.act(&ctx, row, "invoke");
        assert_eq!(panel.confirm, Some("invoke"));
        assert!(panel.job.is_none());
        let row = browser::snapshot("tabs", true).unwrap().pop().unwrap();
        panel.act(&ctx, row, "close");
        assert_eq!(panel.confirm, Some("close"));
        assert!(panel.job.is_none());
    }
}
