use super::{Receiver, egui, mpsc};
use silex::native::devices::{self, Device, Kind, Snapshot};

pub(super) struct Devices {
    demo: bool,
    key: &'static str,
    data: Snapshot,
    tasks: Option<Receiver<Result<Snapshot, String>>>,
    filter: String,
    message: String,
    volume: Option<u8>,
    pending: Option<Device>,
    selected: usize,
    actions: bool,
}

enum Task {
    Refresh,
    Switch(Device),
    Media(&'static str),
    Microphone,
    Volume(u8),
    Settings,
}
impl Task {
    fn run(self, key: &str) -> Result<Snapshot, String> {
        match self {
            Self::Refresh => {}
            Self::Switch(device) => {
                device.switch()?;
            }
            Self::Media(action) => silex::media::run(action)?,
            Self::Microphone => {
                silex::native::run("mic-mute")?;
            }
            Self::Volume(v) => {
                devices::volume(v)?;
            }
            Self::Settings => {
                silex::native::run(key)?;
            }
        }
        devices::load(key)
    }
}

impl Devices {
    pub(super) fn open(key: &'static str, ctx: &egui::Context, demo: bool) -> Self {
        let mut panel = Self {
            demo,
            key,
            data: Snapshot::default(),
            tasks: None,
            filter: String::new(),
            message: String::new(),
            volume: None,
            pending: None,
            selected: 0,
            actions: false,
        };
        panel.start(ctx, Task::Refresh);
        panel
    }
    fn simulate(&mut self, task: Task) {
        let data = &mut self.data;
        match task {
            Task::Refresh => *data = Snapshot::demo(self.key),
            Task::Switch(selected) => {
                for row in data
                    .devices
                    .iter_mut()
                    .filter(|row| row.kind == selected.kind)
                {
                    let chosen = row.label == selected.label;
                    if row.kind != Kind::Bluetooth {
                        row.active = chosen;
                    } else if chosen {
                        row.active = !row.active;
                    }
                }
            }
            Task::Media("toggle-mute") => data.muted = data.muted.map(|m| !m),
            Task::Media("volume-up") => data.volume = data.volume.map(|v| (v + 10).min(100)),
            Task::Media("volume-down") => data.volume = data.volume.map(|v| v.saturating_sub(10)),
            Task::Microphone => data.microphone_muted = data.microphone_muted.map(|m| !m),
            Task::Volume(v) => data.volume = Some(v.min(100)),
            Task::Settings | Task::Media(_) => {}
        }
        self.volume = data.volume;
    }
    fn start(&mut self, ctx: &egui::Context, task: Task) {
        if self.demo {
            self.simulate(task);
            ctx.request_repaint();
            return;
        }
        let ctx = ctx.clone();
        let key = self.key;
        let (tx, rx) = mpsc::sync_channel(1);
        self.tasks = Some(rx);
        self.message.clear();
        std::thread::spawn(move || {
            let _ = tx.send(task.run(key));
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) {
        let Some(rx) = &self.tasks else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                self.volume = data.volume;
                self.data = data;
            }
            Ok(Err(e)) => {
                self.message = e;
                self.volume = self.data.volume;
            }
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.message = "Device request interrupted".into()
            }
        }
        self.tasks = None;
    }
    fn audio(&mut self, ui: &mut egui::Ui, action: &mut Option<Task>) {
        ui.horizontal_wrapped(|ui| {
            if let Some(v) = &mut self.volume {
                let s = ui.add(egui::Slider::new(v, 0..=100).suffix("%"));
                if s.drag_stopped() || (s.changed() && !s.dragged()) {
                    *action = Some(Task::Volume(*v))
                }
            }
            for (label, key) in [
                ("−10%", "volume-down"),
                ("+10%", "volume-up"),
                (
                    if self.data.muted == Some(true) {
                        "Unmute"
                    } else {
                        "Mute"
                    },
                    "toggle-mute",
                ),
            ] {
                if ui.button(label).clicked() {
                    *action = Some(Task::Media(key))
                }
            }
            if ui
                .button(if self.data.microphone_muted == Some(true) {
                    "Unmute mic"
                } else {
                    "Toggle mic mute"
                })
                .clicked()
            {
                *action = Some(Task::Microphone)
            }
        });
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, escape: bool) -> bool {
        self.poll();
        if escape {
            if self.pending.take().is_some() {
                return false;
            }
            if self.actions {
                self.actions = false;
                return false;
            }
            return true;
        }
        let mut close = false;
        let mut action = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().corner_radius(18).inner_margin(12).fill(
                if ctx.style().visuals.dark_mode {
                    egui::Color32::from_rgb(15, 15, 16)
                } else {
                    egui::Color32::from_gray(247)
                },
            ))
            .show(ctx, |ui| {
                if let Some(device) = &self.pending {
                    ui.heading(format!("Disconnect {}?", device.label));
                    ui.label("A wireless keyboard or mouse may stop responding.");
                    if ui.button("Cancel").clicked() {
                        self.pending = None;
                    } else if ui.button("Disconnect").clicked() {
                        action = self.pending.take().map(Task::Switch);
                    }
                    return;
                }
                let audio = self.key == "audio";
                let ink = ui.visuals().text_color();
                ui.horizontal(|ui| {
                    if ui.button("‹").on_hover_text("Back").clicked() {
                        close = true;
                    }
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text(if audio {
                                "Search audio devices..."
                            } else {
                                "Search Bluetooth devices..."
                            })
                            .font(egui::FontId::proportional(19.))
                            .frame(false)
                            .desired_width(ui.available_width() - 25.),
                    );
                    if search.changed() {
                        self.selected = 0;
                    }
                    if !self.actions {
                        search.request_focus();
                    }
                    if self.tasks.is_some() {
                        ui.spinner();
                    }
                });
                ui.add_space(12.);
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
                    self.actions = !self.actions;
                }
                egui::TopBottomPanel::bottom("devices-footer")
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE)
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.weak(if audio { "Audio" } else { "Bluetooth" });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Actions   Ctrl K").clicked() {
                                        self.actions = !self.actions;
                                    }
                                    ui.weak(if audio {
                                        "Switch   Enter"
                                    } else {
                                        "Connect / disconnect   Enter"
                                    });
                                },
                            );
                        });
                    });
                ui.add_enabled_ui(self.tasks.is_none(), |ui| {
                    if self.actions {
                        ui.horizontal(|ui| {
                            if ui.button("Refresh").clicked() {
                                action = Some(Task::Refresh);
                            }
                            if !self.demo && ui.button("System Settings").clicked() {
                                action = Some(Task::Settings);
                            }
                        });
                        if audio {
                            self.audio(ui, &mut action);
                        }
                        return;
                    }
                    if audio && let Some(volume) = &mut self.volume {
                        ui.horizontal(|ui| {
                            if ui
                                .button(if self.data.muted == Some(true) {
                                    "Unmute"
                                } else {
                                    "◀"
                                })
                                .on_hover_text("Toggle mute")
                                .clicked()
                            {
                                action = Some(Task::Media("toggle-mute"));
                            }
                            ui.spacing_mut().slider_width = (ui.available_width() - 70.).max(60.);
                            let slide =
                                ui.add(egui::Slider::new(volume, 0..=100).show_value(false));
                            if slide.drag_stopped() || (slide.changed() && !slide.dragged()) {
                                action = Some(Task::Volume(*volume));
                            }
                            ui.label(format!("{}%", *volume));
                        });
                        ui.add_space(12.);
                    }
                    let filter = self.filter.to_lowercase();
                    let mut rows = self
                        .data
                        .devices
                        .iter()
                        .filter(|d| d.label.to_lowercase().contains(&filter))
                        .collect::<Vec<_>>();
                    rows.sort_by_key(|d| match d.kind {
                        Kind::Output => 0,
                        Kind::Input => 1,
                        Kind::Bluetooth if d.active => 2,
                        Kind::Bluetooth => 3,
                    });
                    if rows.is_empty() && self.tasks.is_none() {
                        ui.weak("No devices found.");
                    }
                    let (up, down, enter) = ctx.input(|i| {
                        (
                            i.key_pressed(egui::Key::ArrowUp),
                            i.key_pressed(egui::Key::ArrowDown),
                            i.key_pressed(egui::Key::Enter),
                        )
                    });
                    self.selected = (self.selected.saturating_sub(usize::from(up))
                        + usize::from(down))
                    .min(rows.len().saturating_sub(1));
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        let mut last = "";
                        for (index, d) in rows.into_iter().enumerate() {
                            let heading = match d.kind {
                                Kind::Output => "Output",
                                Kind::Input => "Input",
                                Kind::Bluetooth if d.active => "Connected",
                                Kind::Bluetooth => "Not Connected",
                            };
                            if last != heading {
                                if !last.is_empty() {
                                    ui.add_space(15.);
                                }
                                ui.weak(format!("  {heading}"));
                                ui.add_space(4.);
                                last = heading;
                            }
                            let selected = self.selected == index;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 36.),
                                egui::Sense::click(),
                            );
                            if selected && (up || down) {
                                resp.scroll_to_me(None);
                            }
                            let p = ui.painter();
                            if selected || resp.hovered() {
                                p.rect_filled(
                                    rect,
                                    8.,
                                    if ui.visuals().dark_mode {
                                        egui::Color32::from_rgb(37, 37, 39)
                                    } else {
                                        egui::Color32::from_gray(222)
                                    },
                                );
                            }
                            let c = rect.left_center() + egui::vec2(18., 0.);
                            p.circle_filled(c, 11., egui::Color32::from_gray(55));
                            let line = egui::Stroke::new(1.4_f32, egui::Color32::LIGHT_GRAY);
                            p.rect_stroke(
                                egui::Rect::from_center_size(c, egui::vec2(11., 9.)),
                                3.,
                                line,
                                egui::StrokeKind::Inside,
                            );
                            let label = p.text(
                                c + egui::vec2(21., 0.),
                                egui::Align2::LEFT_CENTER,
                                &d.label,
                                egui::FontId::proportional(15.),
                                ink,
                            );
                            let right = rect.right_center() - egui::vec2(18., 0.);
                            if d.active && !audio {
                                p.circle_filled(
                                    label.right_center() + egui::vec2(12., 0.),
                                    3.,
                                    egui::Color32::from_rgb(150, 225, 178),
                                );
                            }
                            if audio && d.active {
                                p.circle_stroke(right, 7., line);
                                p.line_segment(
                                    [right - egui::vec2(3., 0.), right + egui::vec2(0., 3.)],
                                    line,
                                );
                                p.line_segment(
                                    [right + egui::vec2(0., 3.), right + egui::vec2(4., -3.)],
                                    line,
                                );
                            } else if let Some(b) = d.battery {
                                let color = if b < 15 {
                                    egui::Color32::LIGHT_RED
                                } else if b < 30 {
                                    egui::Color32::GOLD
                                } else {
                                    ink
                                };
                                let battery =
                                    egui::Rect::from_center_size(right, egui::vec2(18., 10.));
                                p.rect_stroke(
                                    battery,
                                    2.,
                                    egui::Stroke::new(1_f32, color),
                                    egui::StrokeKind::Inside,
                                );
                                p.rect_filled(
                                    egui::Rect::from_min_size(
                                        battery.min + egui::vec2(2., 2.),
                                        egui::vec2(14. * f32::from(b) / 100., 6.),
                                    ),
                                    1.,
                                    color,
                                );
                                p.text(
                                    right - egui::vec2(14., 0.),
                                    egui::Align2::RIGHT_CENTER,
                                    format!("{b}%"),
                                    egui::FontId::proportional(14.),
                                    color,
                                );
                            }
                            if (resp.clicked() || (selected && enter && ui.is_enabled()))
                                && (self.demo || d.can_switch())
                            {
                                if d.kind == Kind::Bluetooth && d.active {
                                    self.pending = Some(d.clone());
                                } else if !d.active {
                                    action = Some(Task::Switch(d.clone()));
                                }
                            }
                        }
                    });
                });
            });
        if let Some(task) = action {
            self.start(ctx, task);
        }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simulated_controls_change_only_fixture_state_and_never_spawn() {
        let ctx = egui::Context::default();
        let mut audio = Devices::open("audio", &ctx, true);
        assert_eq!(audio.volume, Some(65));
        audio.start(&ctx, Task::Volume(99));
        audio.start(&ctx, Task::Media("volume-up"));
        assert_eq!(audio.volume, Some(100));
        audio.start(&ctx, Task::Media("volume-down"));
        audio.start(&ctx, Task::Media("toggle-mute"));
        audio.start(&ctx, Task::Microphone);
        assert_eq!(audio.volume, Some(90));
        assert_eq!(audio.data.muted, Some(true));
        assert_eq!(audio.data.microphone_muted, Some(true));
        audio.start(&ctx, Task::Switch(audio.data.devices[1].clone()));
        assert!(!audio.data.devices[0].active);
        assert!(audio.data.devices[1].active && audio.data.devices[4].active);
        audio.start(&ctx, Task::Refresh);
        assert_eq!(audio.volume, Some(65));
        audio.start(&ctx, Task::Settings);
        assert!(audio.tasks.is_none());
        let mut bt = Devices::open("bluetooth", &ctx, true);
        bt.pending = Some(bt.data.devices[0].clone());
        assert!(!bt.show(&ctx, true));
        assert!(bt.data.devices[0].active);
        bt.start(&ctx, Task::Switch(bt.data.devices[0].clone()));
        assert!(!bt.data.devices[0].active);
        assert!(bt.data.devices[1].active);
        assert!(bt.tasks.is_none());
    }

    #[test]
    fn async_snapshot_and_cancel_without_hardware() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut panel = Devices {
            demo: false,
            key: "audio",
            data: Snapshot::default(),
            tasks: Some(rx),
            filter: String::new(),
            message: String::new(),
            volume: None,
            pending: None,
            selected: 0,
            actions: false,
        };
        panel.poll();
        assert!(panel.tasks.is_some());
        tx.send(Ok(Snapshot {
            volume: Some(55),
            ..Default::default()
        }))
        .unwrap();
        let ctx = egui::Context::default();
        let frame = ctx.run(Default::default(), |ctx| {
            assert!(!panel.show(ctx, false));
        });
        assert!(!frame.shapes.is_empty());
        assert_eq!(panel.volume, Some(55));
        assert!(panel.show(&ctx, true));
    }
}
