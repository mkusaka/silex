use eframe::egui::{self, Color32, Key, RichText, ViewportCommand};
use silex::{Action, Launcher, Row};

pub fn show(app: Launcher, query: String) -> Result<(), String> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([750., 460.])
            .with_min_inner_size([400., 280.])
            .with_always_on_top()
            .with_decorations(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Silex",
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            let mut p = Panel::new(app);
            #[cfg(feature = "hotkeys")]
            if !p.app.demo && std::env::var_os("SILEX_NO_HOTKEY").is_none() {
                match crate::hotkeys::Shortcut::register(&cc.egui_ctx, &p.app.home.join("config")) {
                    Ok(key) => p.shortcut = Some(key),
                    Err(_) => p.notice = "Hotkey unavailable".into(),
                }
            }
            p.query = query;
            p.refresh();
            Ok(Box::new(p))
        }),
    )
    .map_err(|e| e.to_string())
}
struct Panel {
    app: Launcher,
    query: String,
    rows: Vec<Row>,
    selected: usize,
    actions: bool,
    notice: String,
    inspector: crate::inspector::Inspector,
    preferences: crate::preferences::Preferences,
    #[cfg(feature = "hotkeys")]
    shortcut: Option<crate::hotkeys::Shortcut>,
}
impl Panel {
    fn new(app: Launcher) -> Self {
        let rows = app.search("", 50);
        Self {
            app,
            query: String::new(),
            rows,
            selected: 0,
            actions: false,
            notice: String::new(),
            inspector: Default::default(),
            preferences: Default::default(),
            #[cfg(feature = "hotkeys")]
            shortcut: None,
        }
    }
    fn refresh(&mut self) {
        self.selected = 0;
        self.actions = false;
        self.rows = self.app.search(&self.query, 50);
    }
    fn dismiss(&self, ctx: &egui::Context) {
        #[cfg(feature = "hotkeys")]
        if let Some(key) = &self.shortcut {
            key.hide(ctx);
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::Close)
    }
    fn activate(&mut self, ctx: &egui::Context) {
        let Some(row) = self.rows.get(self.selected).cloned() else {
            return;
        };
        self.actions = false;
        match &row.action {
            Action::Mode(mode) => {
                if self.app.set_mode(mode).is_ok() {
                    self.query.clear();
                    self.refresh();
                }
                return;
            }
            Action::Open(target) => {
                if self.app.demo {
                    self.notice = "Demo · launch disabled".into();
                    return;
                }
                if let Err(e) = silex::platform::open(target) {
                    self.notice = e;
                    return;
                }
                self.notice = "Opened".into();
                self.dismiss(ctx);
            }
            Action::Timer(q) => {
                if self.app.demo {
                    self.notice = "Demo · timer disabled".into();
                    return;
                }
                self.notice = match silex::timers::cli(
                    &["start".into(), q.clone()],
                    &self.app.home.join("share"),
                ) {
                    Ok(_) => "Timer started".into(),
                    Err(e) => e,
                };
                return;
            }
            Action::Copy(s) => {
                ctx.copy_text(s.clone());
                self.notice = "Copied".into();
            }
        }
        if let Err(e) = self.app.remember(&row, &self.query) {
            self.notice = e;
        }
    }
    fn draw(&mut self, ctx: &egui::Context) {
        let accent = Color32::from_rgb(155, 220, 204);
        let (up, down, enter, esc, menu) = ctx.input_mut(|i| {
            let key = |k| i.key_pressed(k);
            (
                key(Key::ArrowUp),
                key(Key::ArrowDown),
                key(Key::Enter),
                key(Key::Escape),
                i.modifiers.command && key(Key::K),
            )
        });
        if esc {
            if self.actions {
                self.actions = false
            } else if !self.query.is_empty() || self.app.mode != "root" {
                let _ = self.app.set_mode("root");
                self.query.clear();
                self.refresh()
            } else {
                self.dismiss(ctx)
            }
        }
        if matches!(self.app.mode.as_str(), "monitor" | "storage" | "settings") {
            egui::CentralPanel::default().show(ctx, |ui| {
                if ui.button("← Back").clicked() {
                    let _ = self.app.set_mode("root");
                    self.refresh();
                    return;
                }
                if self.app.mode == "settings" {
                    self.preferences.show(ui, &mut self.app);
                } else if self.app.demo {
                    ui.label("Live data is disabled in demo mode.");
                } else {
                    self.inspector.show(ui, &self.app.mode);
                }
            });
            return;
        }
        if menu {
            self.actions = !self.actions
        }
        if up {
            self.selected = self.selected.saturating_sub(1)
        }
        if down {
            self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1))
        }
        let mut activate = enter;
        let mut pin = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 27, 33))
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Label::new(RichText::new("◆").size(22.).color(accent))
                                .sense(egui::Sense::drag()),
                        )
                        .drag_started()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if self.app.mode != "root" {
                        ui.label(RichText::new(&self.app.mode).color(accent));
                    }
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .font(egui::FontId::proportional(22.))
                            .frame(false)
                            .hint_text("Search or calculate…")
                            .desired_width(f32::INFINITY),
                    );
                    response.request_focus();
                    if response.changed() {
                        self.notice.clear();
                        self.refresh();
                    }
                });
                ui.add_space(8.);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SILEX").strong().color(accent));
                    ui.label(&self.notice);
                    if ui.small_button("Quit").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Actions   ⌘ / Ctrl K").clicked() {
                            self.actions = !self.actions;
                        }
                        if ui.button("Open   ↵").clicked() {
                            activate = true;
                        }
                    });
                });
                if self.actions
                    && let Some(row) = self.rows.get(self.selected)
                {
                    ui.horizontal(|ui| {
                        if ui.button("Pin first").clicked() {
                            pin = Some(true)
                        }
                        if ui.button("Unpin").clicked() {
                            pin = Some(false)
                        }
                        if ui.button("Copy title").clicked() {
                            ctx.copy_text(row.title.clone());
                            self.actions = false;
                        }
                    });
                }
                ui.separator();
                if self.rows.is_empty() {
                    ui.centered_and_justified(|ui| ui.weak("No results"));
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, row) in self.rows.iter().enumerate() {
                            let selected = i == self.selected;
                            let response = ui.add_sized(
                                [ui.available_width(), 36.],
                                egui::Button::selectable(
                                    selected,
                                    RichText::new(format!("{}     ·     {}", row.title, row.kind))
                                        .size(16.),
                                )
                                .truncate(),
                            );
                            if selected && (up || down) {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() {
                                self.selected = i;
                                activate = true
                            }
                        }
                    });
            });
        if let Some(flag) = pin
            && let Some(row) = self.rows.get(self.selected)
        {
            self.notice = match self.app.pin(&row.key, flag) {
                Ok(()) => "Updated".into(),
                Err(e) => e,
            };
            self.refresh();
        } else if activate {
            self.activate(ctx);
        }
    }
}
impl eframe::App for Panel {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn render_and_type_without_display() {
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        let ctx = egui::Context::default();
        let frame = ctx.run(Default::default(), |c| panel.draw(c));
        assert!(!frame.shapes.is_empty());
        let input = egui::RawInput {
            events: vec![egui::Event::Text("20% off 150".into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |c| panel.draw(c));
        assert_eq!(panel.rows[0].title, "120");
        panel.activate(&ctx);
        assert_eq!(panel.notice, "Copied");
    }
}
