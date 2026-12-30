mod actions;
mod audio;
mod bluetooth;
pub(super) mod favorites;
mod icons;
use super::{Receiver, egui, mpsc};
use crate::desktop::navigation::Step;
use silex::native::devices::{self, Device, Kind, Snapshot};

/// Demo state belongs to one launcher's native UI. Never retain live names,
/// addresses, permission results or pending actions in the synthetic cache.
#[derive(Default)]
pub(super) struct DemoSnapshots(std::collections::BTreeMap<&'static str, Snapshot>);

impl DemoSnapshots {
    pub(super) fn open(&self, key: &'static str, ctx: &egui::Context, demo: bool) -> Devices {
        let mut panel = Devices::open(key, ctx, demo);
        self.restore(&mut panel);
        panel
    }

    pub(super) fn restore(&self, panel: &mut Devices) {
        if panel.demo
            && let Some(data) = self.0.get(panel.key)
        {
            panel.data = data.clone();
            panel.volume = panel.data.volume;
            panel.dirty = true;
        }
    }

    pub(super) fn remember(&mut self, panel: &Devices) {
        if panel.demo && panel.dirty {
            self.0.insert(panel.key, panel.data.clone());
        }
    }
}

pub(super) struct Devices {
    demo: bool,
    pub(super) key: &'static str,
    data: Snapshot,
    tasks: Option<Receiver<DeviceResult>>,
    filter: String,
    message: String,
    volume: Option<u8>,
    pending: Option<Device>,
    switching: Option<Device>,
    requested: Option<String>,
    selected: usize,
    actions: bool,
    menu_row: usize,
    menu_filter: String,
    dirty: bool,
    reveal: bool,
    pin: Option<(String, bool)>,
}

type DeviceResult = Result<Option<Snapshot>, String>;
enum Task {
    Refresh,
    Switch(Device),
    Both(Device, Device),
    Mute,
    Microphone,
    Volume(u8),
    Settings,
}
impl Task {
    fn run(self, key: &str) -> DeviceResult {
        match self {
            Self::Refresh => {}
            Self::Switch(device) => {
                device.switch()?;
            }
            Self::Both(output, input) => {
                if !output.active {
                    output.switch()?;
                }
                if !input.active {
                    input.switch().map_err(
                        |_| "Output selected, but input could not be changed. Refresh devices.",
                    )?;
                }
            }
            Self::Mute => silex::media::run("toggle-mute")?,
            Self::Microphone => {
                silex::native::run("mic-mute")?;
            }
            Self::Volume(v) => {
                devices::volume(v)?;
            }
            Self::Settings => {
                silex::native::run(key)?;
                return Ok(None);
            }
        }
        devices::load(key).map(Some)
    }
}

fn filtered<'a>(data: &'a Snapshot, filter: &str) -> Vec<&'a Device> {
    if data
        .devices
        .first()
        .is_some_and(|d| d.kind == Kind::Bluetooth)
    {
        bluetooth::filtered(data, filter)
    } else {
        audio::filtered(data, filter)
    }
}

fn volume_at(track: egui::Rect, x: f32) -> u8 {
    (((x - track.left()) / track.width().max(1.)).clamp(0., 1.) * 100.).round() as u8
}

fn glyph(p: &egui::Painter, c: egui::Pos2, kind: Kind, muted: bool, ink: egui::Color32) {
    use egui::{Rect, Stroke, StrokeKind, vec2};
    let stroke = Stroke::new(1.4_f32, ink);
    let at = |x, y| c + vec2(x, y);
    match kind {
        Kind::Output => {
            let body = [
                (-8., -2.5),
                (-5., -2.5),
                (-1., -6.),
                (-1., 6.),
                (-5., 2.5),
                (-8., 2.5),
            ]
            .map(|(x, y)| at(x, y));
            p.add(egui::Shape::convex_polygon(
                body.to_vec(),
                ink,
                Stroke::NONE,
            ));
            if muted {
                p.line_segment([at(2., -3.), at(8., 3.)], stroke);
                p.line_segment([at(8., -3.), at(2., 3.)], stroke);
            } else {
                for radius in [4., 7.] {
                    let points = (0..=8)
                        .map(|i| c + egui::Vec2::angled((i as f32 - 4.) * 0.2) * radius)
                        .collect();
                    p.add(egui::Shape::line(points, stroke));
                }
            }
        }
        Kind::Input => {
            p.rect_stroke(
                Rect::from_center_size(at(0., -2.), vec2(6., 10.)),
                3.,
                stroke,
                StrokeKind::Inside,
            );
            let arc = (0..=12)
                .map(|i| c + egui::Vec2::angled(i as f32 * std::f32::consts::PI / 12.) * 5.)
                .collect();
            p.add(egui::Shape::line(arc, stroke));
            p.line_segment([at(0., 5.), at(0., 8.)], stroke);
        }
        Kind::Bluetooth => {
            let points = [
                (-4., -4.),
                (0., 0.),
                (4., 4.),
                (0., 8.),
                (0., -8.),
                (4., -4.),
                (-4., 4.),
            ]
            .map(|(x, y)| at(x, y));
            p.add(egui::Shape::line(points.to_vec(), stroke));
        }
    }
}

impl Devices {
    fn volume_bar(&mut self, ui: &mut egui::Ui, action: &mut Option<Task>) {
        use egui::{Align2, FontId, Rect, Sense, vec2};
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        let track = Rect::from_min_max(
            bar.left_center() + vec2(42., -3.),
            bar.right_center() - vec2(59., -3.),
        );
        let muted = self.data.muted == Some(true);
        let fixed = self.volume.is_none();
        let quiet = muted || fixed;
        let ink = ui.visuals().text_color();
        let tone = if quiet {
            ui.visuals().weak_text_color()
        } else {
            ink
        };
        let speaker = bar.left_center() + vec2(17., 0.);
        glyph(ui.painter(), speaker, Kind::Output, muted, tone);
        let mute_rect = Rect::from_center_size(speaker, vec2(30., 30.));
        if ui
            .interact(mute_rect, ui.id().with("output-mute"), Sense::click())
            .on_hover_text(if muted { "Unmute" } else { "Mute" })
            .clicked()
        {
            *action = Some(Task::Mute);
        }
        let scrub = ui.interact(
            track.expand2(vec2(8., 10.)),
            ui.id().with("volume-strip"),
            if fixed {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        if !fixed && ui.is_enabled() {
            if (scrub.dragged() || scrub.drag_stopped() || scrub.clicked())
                && let Some(point) = scrub.interact_pointer_pos()
            {
                self.volume = Some(volume_at(track, point.x));
            }
            if (scrub.drag_stopped() || scrub.clicked())
                && let Some(level) = self.volume
                && self.data.volume != Some(level)
            {
                *action = Some(Task::Volume(level));
            }
        }
        let p = ui.painter();
        let level = f32::from(self.volume.unwrap_or_default()) / 100.;
        let center = track.left_center() + vec2(track.width() * level, 0.);
        p.rect_filled(track, 3., ink.gamma_multiply(0.15));
        if !fixed {
            let bar = Rect::from_min_size(track.min, vec2(level * track.width(), track.height()));
            p.rect_filled(bar, 3., tone.gamma_multiply(0.72));
            p.circle_filled(
                center,
                if scrub.hovered() || scrub.dragged() {
                    8.
                } else {
                    7.
                },
                tone,
            );
        }
        let label = if muted {
            "Muted".to_owned()
        } else {
            self.volume
                .map_or_else(|| "Fixed".into(), |n| format!("{n}%"))
        };
        p.text(
            bar.right_center() - vec2(7., 0.),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(13.),
            tone,
        );
        ui.add_space(2.);
    }

    #[cfg(feature = "capture")]
    pub(super) fn actions_open(&self) -> bool {
        self.actions
    }

    pub(super) fn close_actions(&mut self) -> bool {
        self.menu_filter.clear();
        self.menu_row = 0;
        std::mem::take(&mut self.actions)
    }

    fn toggle_actions(&mut self) {
        let was_open = self.close_actions();
        self.actions = !was_open;
    }
    fn current(&self) -> Option<Device> {
        filtered(&self.data, &self.filter)
            .get(self.selected)
            .copied()
            .cloned()
    }
    fn reselect(&mut self, previous: Option<Device>) {
        self.reveal = true;
        self.selected = previous
            .and_then(|old| {
                filtered(&self.data, &self.filter)
                    .iter()
                    .position(|d| d.same_endpoint(&old))
            })
            .unwrap_or(0);
    }
    fn pair_task(data: &Snapshot, d: &Device) -> Option<Task> {
        let other = data.paired(d)?.clone();
        Some(if d.kind == Kind::Input {
            Task::Both(other, d.clone())
        } else {
            Task::Both(d.clone(), other)
        })
    }
    #[cfg(feature = "hotkeys")]
    pub(super) fn guards_blur(&self) -> bool {
        self.pending.is_some() || self.tasks.is_some() || self.switching.is_some()
    }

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
            switching: None,
            requested: None,
            selected: 0,
            actions: false,
            menu_row: 0,
            menu_filter: String::new(),
            dirty: false,
            reveal: false,
            pin: None,
        };
        panel.start(ctx, Task::Refresh);
        panel
    }
    pub(super) fn request_command(&mut self, ctx: &egui::Context, key: String) {
        if self.tasks.is_some() {
            self.requested = Some(key);
            return;
        }
        let Some(target) = self.data.resolve_command(&key) else {
            self.message = "Device no longer available".into();
            return;
        };
        self.reselect(Some(target.device.clone()));
        if !self.demo && !target.device.can_switch() {
            self.message = "Manage Bluetooth devices in Settings.".into();
            self.actions = true;
        } else if target.device.active == target.connect {
            self.message = "Already selected".into();
        } else if target.device.kind == Kind::Bluetooth {
            self.pending = Some(target.device);
        } else {
            self.start(ctx, Task::Switch(target.device));
        }
    }
    fn simulate(&mut self, task: Task) {
        let data = &mut self.data;
        match task {
            Task::Refresh if data.devices.is_empty() => *data = Snapshot::demo(self.key),
            Task::Refresh => {
                self.message = if self.key == "audio" {
                    "Refreshed audio devices"
                } else {
                    "Refreshed Bluetooth devices"
                }
                .into()
            }
            Task::Switch(selected) => {
                for row in data
                    .devices
                    .iter_mut()
                    .filter(|row| row.kind == selected.kind)
                {
                    let chosen = row.same_endpoint(&selected);
                    if row.kind != Kind::Bluetooth {
                        row.active = chosen;
                    } else if chosen {
                        row.active = !row.active;
                    }
                }
            }
            Task::Both(output, input) => {
                self.simulate(Task::Switch(output));
                self.simulate(Task::Switch(input));
                return;
            }
            Task::Mute => data.muted = data.muted.map(|m| !m),
            Task::Microphone => data.microphone_muted = data.microphone_muted.map(|m| !m),
            Task::Volume(v) => {
                data.volume = Some(v.min(100));
                if v > 0 {
                    data.muted = Some(false);
                }
            }
            Task::Settings => {
                self.message = if self.key == "audio" {
                    "Sound Settings"
                } else {
                    "Bluetooth Settings"
                }
                .into()
            }
        }
        self.volume = data.volume;
    }
    fn start(&mut self, ctx: &egui::Context, task: Task) {
        self.close_actions();
        self.message.clear();
        self.switching = match &task {
            Task::Switch(device) => Some(device.clone()),
            _ => None,
        };
        if self.demo {
            let previous = self.current();
            self.simulate(task);
            self.on_snapshot();
            self.switching = None;
            self.reselect(previous);
            ctx.request_repaint();
            return;
        }
        let ctx = ctx.clone();
        let key = self.key;
        let (tx, rx) = mpsc::sync_channel(1);
        self.tasks = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(task.run(key));
            ctx.request_repaint();
        });
    }
    fn on_snapshot(&mut self) {
        self.dirty = true;
        let Some(request) = &self.switching else {
            return;
        };
        let Some(actual) = self.data.devices.iter().find(|d| d.same_endpoint(request)) else {
            self.message = "Device no longer available".into();
            return;
        };
        let status = match actual.kind {
            Kind::Bluetooth if request.active == actual.active => {
                "Connection change not yet confirmed"
            }
            Kind::Bluetooth if actual.active => "Connected",
            Kind::Bluetooth => "Disconnected",
            _ if !actual.active => "Switch not yet confirmed",
            Kind::Output => "Output",
            Kind::Input => "Input",
        };
        self.message = format!("{status}: {}", actual.label);
    }

    pub(super) fn sync_catalog(&mut self, app: &mut silex::Launcher) -> bool {
        let mut changed =
            std::mem::take(&mut self.dirty) && (self.demo || self.key == "audio" || !cfg!(windows));
        if changed {
            app.replace_devices(self.key == "audio", &self.data);
        }
        if let Some((key, add)) = self.pin.take() {
            self.close_actions();
            self.message = match app.pin(&key, add) {
                Ok(()) => {
                    changed = true;
                    if add {
                        "Added to Favorites".into()
                    } else {
                        "Unpinned from Favorites".into()
                    }
                }
                Err(error) => error,
            }
        }
        changed
    }
    fn poll(&mut self) {
        let Some(rx) = &self.tasks else { return };
        match rx.try_recv() {
            Ok(Ok(None)) => self.message = "Requested system settings.".into(),
            Ok(Ok(Some(data))) => {
                let previous = self.current();
                self.volume = data.volume;
                self.data = data;
                self.on_snapshot();
                self.reselect(previous);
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
        self.switching = None;
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, escape: bool, pins: &[String]) -> bool {
        self.poll();
        if escape {
            if self.pending.take().is_some() {
                return false;
            }
            if self.close_actions() {
                return false;
            }
            if !self.filter.is_empty() {
                self.filter.clear();
                self.selected = 0;
                return false;
            }
            return true;
        }
        if self.tasks.is_none()
            && let Some(key) = self.requested.take()
        {
            self.request_command(ctx, key);
        }
        let audio = self.key == "audio";
        let settings_only = !self.demo
            && ((!audio && cfg!(windows)) || self.current().is_some_and(|d| !d.can_switch()));
        let mut to_bluetooth = false;
        if self.pending.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
        {
            self.toggle_actions();
        }
        let step = if self.pending.is_none() && self.tasks.is_none() {
            Step::filtered_list(
                ctx,
                if self.actions {
                    !self.menu_filter.is_empty()
                } else {
                    !self.filter.is_empty()
                },
            )
        } else {
            None
        };
        if !self.actions && self.pending.is_none() && self.tasks.is_none() {
            let (command, shift, refresh, mute, bluetooth, left, right) = ctx.input(|i| {
                (
                    i.modifiers.command,
                    i.modifiers.shift,
                    i.key_pressed(egui::Key::R),
                    i.key_pressed(egui::Key::M),
                    i.key_pressed(egui::Key::B),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                )
            });
            if command && refresh {
                self.start(ctx, Task::Refresh);
            } else if audio && command && !shift && bluetooth {
                to_bluetooth = true;
            } else if audio && command && !shift && mute {
                self.start(ctx, Task::Mute);
            } else if audio
                && (command || self.filter.is_empty())
                && left != right
                && let Some(v) = self.volume
            {
                self.start(
                    ctx,
                    Task::Volume(if right {
                        (v + 5).min(100)
                    } else {
                        v.saturating_sub(5)
                    }),
                );
            }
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
                    let verb = if device.active {
                        "Disconnect"
                    } else {
                        "Connect"
                    };
                    ui.heading(format!("{verb} {}?", device.label));
                    if device.active {
                        ui.label("A wireless keyboard or mouse may stop responding.");
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending = None;
                    } else if ui.button(verb).clicked() {
                        action = self.pending.take().map(Task::Switch);
                    }
                    return;
                }

                if ui.visuals().dark_mode {
                    let visuals = ui.visuals_mut();
                    visuals.override_text_color = Some(egui::Color32::from_rgb(225, 228, 232));
                    visuals.weak_text_color = Some(egui::Color32::from_rgb(141, 147, 155));
                }
                let ink = ui.visuals().text_color();
                ui.add_space(5.);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("‹").size(21.))
                                .frame(false)
                                .min_size(egui::vec2(30., 25.)),
                        )
                        .on_hover_text("Back")
                        .clicked()
                    {
                        close = true;
                    }
                    let query = if self.actions {
                        &mut self.menu_filter
                    } else {
                        &mut self.filter
                    };
                    let search = ui.add(
                        egui::TextEdit::singleline(query)
                            .id(egui::Id::new(("device-search", self.key, self.actions)))
                            .char_limit(255)
                            .hint_text(
                                egui::RichText::new(if self.actions {
                                    "Filter actions..."
                                } else if audio {
                                    "Search audio devices…"
                                } else {
                                    "Search Bluetooth devices…"
                                })
                                .color(ui.visuals().weak_text_color()),
                            )
                            .font(egui::FontId::proportional(19.))
                            .frame(false)
                            .desired_width(ui.available_width() - 25.),
                    );
                    if search.changed() {
                        if self.actions {
                            self.menu_row = 0;
                        } else {
                            self.selected = 0;
                            self.reveal = true;
                        }
                    }
                    search.request_focus();
                    if self.tasks.is_some() {
                        ui.spinner();
                    }
                });
                ui.add_space(if audio { 15. } else { 12. });
                if !self.message.is_empty() {
                    ui.label(&self.message);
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
                                    let cmd = if cfg!(target_os = "macos") {
                                        "Cmd"
                                    } else {
                                        "Ctrl"
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(format!("Actions   {cmd} K"))
                                                .frame(false),
                                        )
                                        .clicked()
                                    {
                                        self.toggle_actions();
                                        ctx.request_repaint();
                                    }
                                    if self.actions {
                                        ui.weak("Select   Enter");
                                        return;
                                    }
                                    ui.weak(if settings_only {
                                        "Open Settings   Enter"
                                    } else if audio {
                                        "Switch   Enter"
                                    } else if self.current().is_some_and(|d| d.active) {
                                        "Disconnect   Enter"
                                    } else {
                                        "Connect   Enter"
                                    });
                                    if audio && self.volume.is_some() {
                                        ui.weak(if self.filter.is_empty() {
                                            "Volume   ←  →".to_owned()
                                        } else {
                                            format!("Volume   {cmd}  ←  →")
                                        });
                                    }
                                },
                            );
                        });
                    });
                ui.add_enabled_ui(self.tasks.is_none(), |ui| {
                    if self.actions {
                        self.menu(ui, pins, step, &mut action, &mut to_bluetooth);
                        return;
                    }
                    if audio {
                        if settings_only {
                            ui.weak(
                                "Device list is read-only. Open Sound Settings to switch devices.",
                            );
                        }
                        self.volume_bar(ui, &mut action);
                    }
                    let rows = filtered(&self.data, &self.filter);
                    if rows.is_empty() && self.tasks.is_none() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(48.);
                            ui.heading(if self.data.devices.is_empty() {
                                "No devices found"
                            } else {
                                "No matching devices"
                            });
                            if !self.filter.is_empty() {
                                ui.weak("Try another device name or clear your filter");
                            }
                        });
                        if !self.demo && ui.button("Open System Settings").clicked() {
                            action = Some(Task::Settings);
                        }
                    }
                    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter && settings_only && ui.is_enabled() {
                        action = Some(Task::Settings);
                    }
                    self.selected = self.selected.min(rows.len().saturating_sub(1));
                    if let Some(step) = step {
                        let page = (ui.available_height() / 36.).floor() as usize;
                        self.selected = step.apply(self.selected, rows.len(), page);
                        self.reveal = true;
                    }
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
                            if last != heading && self.filter.is_empty() {
                                if !last.is_empty() {
                                    ui.add_space(14.);
                                } else if audio {
                                    ui.add_space(4.);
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
                            if selected && self.reveal {
                                self.reveal = false;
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
                            let line = egui::Stroke::new(1.4_f32, ink);
                            let tile = egui::Rect::from_center_size(c, egui::vec2(23., 23.));
                            p.rect_filled(
                                tile,
                                12.,
                                ink.gamma_multiply(if d.active { 0.18 } else { 0.10 }),
                            );
                            icons::paint(p, c, d, ink);
                            let mut bounds = rect;
                            let switching = !audio
                                && self.switching.as_ref().is_some_and(|v| v.same_endpoint(d));
                            let mut parts = if audio || switching {
                                Vec::new()
                            } else {
                                d.battery_parts()
                            };
                            if rect.width() < 480. && parts.len() > 1 {
                                parts.truncate(1);
                            }
                            bounds.max.x -= if switching {
                                137.
                            } else if parts.is_empty() {
                                40.
                            } else {
                                22. + parts.len() as f32 * 92.
                            };
                            let label = p.with_clip_rect(bounds).text(
                                c + egui::vec2(21., 0.),
                                egui::Align2::LEFT_CENTER,
                                &d.label,
                                egui::FontId::proportional(15.),
                                ink,
                            );
                            if let Some(index) = self.data.ordinal(d) {
                                p.with_clip_rect(bounds).text(
                                    label.right_center() + egui::vec2(4., 0.),
                                    egui::Align2::LEFT_CENTER,
                                    index.to_string(),
                                    egui::FontId::proportional(14.),
                                    ui.visuals().weak_text_color(),
                                );
                            }
                            let right = rect.right_center() - egui::vec2(18., 0.);
                            if d.active && !audio {
                                p.circle_filled(
                                    label.right_center() + egui::vec2(12., 0.),
                                    3.,
                                    egui::Color32::from_rgb(150, 225, 178),
                                );
                            }
                            if audio && d.active {
                                p.circle_stroke(right, 6., line);
                                p.line_segment(
                                    [right - egui::vec2(3., 0.), right + egui::vec2(0., 3.)],
                                    line,
                                );
                                p.line_segment(
                                    [right + egui::vec2(0., 3.), right + egui::vec2(4., -3.)],
                                    line,
                                );
                            } else if switching {
                                p.text(
                                    right,
                                    egui::Align2::RIGHT_CENTER,
                                    if d.active {
                                        "Disconnecting…"
                                    } else {
                                        "Connecting…"
                                    },
                                    egui::FontId::proportional(14.),
                                    ink,
                                );
                            } else {
                                let mut right = right;
                                for (caption, b) in parts.into_iter().rev() {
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
                                    let text = p.text(
                                        right - egui::vec2(14., 0.),
                                        egui::Align2::RIGHT_CENTER,
                                        caption,
                                        egui::FontId::proportional(14.),
                                        color,
                                    );
                                    right.x = text.left() - 24.;
                                }
                            }
                            if resp.clicked() || (selected && enter && ui.is_enabled()) {
                                self.selected = index;
                                if !self.demo && !d.can_switch() {
                                    action = Some(Task::Settings);
                                } else if audio && ctx.input(|i| i.modifiers.shift) {
                                    action = Self::pair_task(&self.data, d);
                                    if action.is_none() {
                                        self.message =
                                            "No unambiguous matching input and output.".into();
                                    }
                                } else if d.kind == Kind::Bluetooth {
                                    self.pending = Some(d.clone());
                                } else if !d.active {
                                    action = Some(Task::Switch(d.clone()));
                                }
                            }
                        }
                    });
                });
            });
        if to_bluetooth {
            *self = Self::open("bluetooth", ctx, self.demo);
        } else if let Some(task) = action {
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
        press(
            &mut audio,
            &ctx,
            egui::Key::ArrowRight,
            egui::Modifiers::NONE,
        );
        assert_eq!(audio.volume, Some(100));
        press(
            &mut audio,
            &ctx,
            egui::Key::ArrowLeft,
            egui::Modifiers::NONE,
        );
        audio.start(&ctx, Task::Mute);
        audio.start(&ctx, Task::Microphone);
        assert_eq!(audio.volume, Some(95));
        assert_eq!(audio.data.muted, Some(true));
        assert_eq!(audio.data.microphone_muted, Some(true));
        audio.start(&ctx, Task::Switch(audio.data.devices[1].clone()));
        assert!(!audio.data.devices[0].active);
        assert!(audio.data.devices[1].active && audio.data.devices[4].active);
        audio.start(&ctx, Task::Refresh);
        assert_eq!(audio.volume, Some(95));
        assert_eq!(audio.data.microphone_muted, Some(true));
        assert!(audio.data.devices[1].active);
        audio.start(&ctx, Task::Settings);
        assert!(audio.tasks.is_none());
        let mut bt = Devices::open("bluetooth", &ctx, true);
        assert_eq!(filtered(&bt.data, "BATTERY").len(), 4);
        bt.pending = Some(bt.data.devices[0].clone());
        assert!(!bt.show(&ctx, true, &[]));
        assert!(bt.data.devices[0].active);
        bt.start(&ctx, Task::Switch(bt.data.devices[0].clone()));
        assert!(!bt.data.devices[0].active);
        assert!(bt.data.devices[1].active);
        assert!(bt.tasks.is_none());
    }

    fn press(panel: &mut Devices, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
        let input = egui::RawInput {
            modifiers,
            events: [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    physical_key: None,
                    repeat: false,
                })
                .into(),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            assert!(!panel.show(ctx, false, &[]));
        });
    }

    #[test]
    fn device_menu_has_an_independent_editor_and_owns_navigation() {
        use egui::{Key, Modifiers as M};
        let ctx = egui::Context::default();
        let mut panel = Devices::open("audio", &ctx, true);
        let type_text = |panel: &mut Devices, text: &str| {
            let output = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Text(text.into())],
                    ..Default::default()
                },
                |ctx| {
                    assert!(!panel.show(ctx, false, &[]));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        press(&mut panel, &ctx, Key::End, M::NONE);
        assert_eq!(panel.selected, 6);
        press(&mut panel, &ctx, Key::Home, M::NONE);
        assert_eq!(panel.selected, 0);
        type_text(&mut panel, "Air");
        assert_eq!(panel.current().unwrap().label, "AirPods Pro");
        press(&mut panel, &ctx, Key::K, M::COMMAND);
        type_text(&mut panel, "nonsense");
        press(&mut panel, &ctx, Key::Enter, M::NONE);
        assert!(panel.actions);
        assert_eq!(panel.menu_filter, "nonsense");
        assert_eq!(panel.filter, "Air");
        assert!(!panel.show(&ctx, true, &[]));
        press(&mut panel, &ctx, Key::K, M::COMMAND);
        assert!(panel.menu_filter.is_empty());
        type_text(&mut panel, "volume UP");
        press(&mut panel, &ctx, Key::ArrowRight, M::COMMAND);
        press(&mut panel, &ctx, Key::M, M::COMMAND);
        assert_eq!(panel.volume, Some(65));
        assert_eq!(panel.data.muted, Some(false));
        press(&mut panel, &ctx, Key::Enter, M::NONE);
        assert_eq!(panel.volume, Some(70));
        assert!(!panel.actions);
        assert_eq!(panel.filter, "Air");
        assert_eq!(panel.current().unwrap().label, "AirPods Pro");
        assert!(panel.tasks.is_none());

        let mut bt = Devices::open("bluetooth", &ctx, true);
        press(&mut bt, &ctx, Key::K, M::COMMAND);
        type_text(&mut bt, "settings");
        press(&mut bt, &ctx, Key::Enter, M::NONE);
        assert_eq!(bt.message, "Bluetooth Settings");
        assert!(bt.pending.is_none() && bt.tasks.is_none() && bt.filter.is_empty());
    }

    #[test]
    fn synthetic_devices_survive_reentry_only_in_their_own_launcher() {
        let ctx = egui::Context::default();
        let mut launcher = super::super::NativeUi::default();
        let other = super::super::NativeUi::default();
        let mut bt = launcher.demo_snapshots.open("bluetooth", &ctx, true);
        let connected = bt.current().unwrap();
        assert!(connected.active);
        let before = bt
            .data
            .commands()
            .into_iter()
            .find(|c| c.device.same_endpoint(&connected))
            .unwrap();
        bt.start(&ctx, Task::Switch(connected.clone()));
        bt.start(&ctx, Task::Refresh);
        assert!(!bt.current().unwrap().active);
        let after = bt
            .data
            .commands()
            .into_iter()
            .find(|c| c.device.same_endpoint(&connected))
            .unwrap();
        assert_ne!(before.key, after.key);
        launcher.demo_snapshots.remember(&bt);
        let mut returned = launcher.demo_snapshots.open("bluetooth", &ctx, true);
        returned.request_command(&ctx, after.key);
        assert!(
            returned
                .pending
                .as_ref()
                .is_some_and(|d| !d.active && d.same_endpoint(&connected))
        );
        assert!(returned.tasks.is_none());
        let original = other.demo_snapshots.open("bluetooth", &ctx, true);
        assert!(original.current().unwrap().same_endpoint(&connected));
        assert!(original.current().unwrap().active);
        assert!(original.pending.is_none());
        let mut audio = launcher.demo_snapshots.open("audio", &ctx, true);
        audio.start(&ctx, Task::Volume(32));
        launcher.demo_snapshots.remember(&audio);
        assert_eq!(
            launcher.demo_snapshots.open("audio", &ctx, true).volume,
            Some(32)
        );
        assert_eq!(
            other.demo_snapshots.open("audio", &ctx, true).volume,
            Some(65)
        );
        audio.demo = false;
        audio.volume = None;
        audio.data.volume = None;
        launcher.demo_snapshots.restore(&mut audio);
        assert!(audio.volume.is_none());
        launcher.demo_snapshots.remember(&audio);
        assert_eq!(
            launcher.demo_snapshots.open("audio", &ctx, true).volume,
            Some(32)
        );
    }

    #[test]
    fn keyboard_navigation_and_paired_switches_stay_inside_the_demo() {
        use egui::{Key, Modifiers as M};
        let ctx = egui::Context::default();
        let mut panel = Devices::open("audio", &ctx, true);
        press(&mut panel, &ctx, Key::ArrowRight, M::NONE);
        assert_eq!(panel.volume, Some(70));
        assert_eq!(panel.data.devices.len(), 7);
        // A duplex device is not part of the upstream seven-row demo.
        let mut microphone = panel.data.devices[5].clone();
        microphone.kind = Kind::Input;
        microphone.label = "AirPods Pro".into();
        panel.data.devices.push(microphone);
        assert_eq!(filtered(&panel.data, "air").len(), 2);
        panel.filter = "air".into();
        press(&mut panel, &ctx, Key::ArrowLeft, M::NONE);
        assert_eq!(panel.volume, Some(70));
        press(&mut panel, &ctx, Key::ArrowLeft, M::COMMAND);
        assert_eq!(panel.volume, Some(65));
        press(&mut panel, &ctx, Key::Enter, M::SHIFT);
        assert!(filtered(&panel.data, "air").iter().all(|d| d.active));
        press(&mut panel, &ctx, Key::M, M::COMMAND);
        assert_eq!(panel.data.muted, Some(true));
        press(&mut panel, &ctx, Key::R, M::COMMAND);
        assert_eq!(panel.data.muted, Some(true));
        assert!(filtered(&panel.data, "air").iter().all(|d| d.active));
        assert_eq!(panel.current().unwrap().label, "AirPods Pro");
        press(&mut panel, &ctx, Key::B, M::COMMAND);
        assert_eq!(panel.key, "bluetooth");
        assert!(panel.filter.is_empty());
        press(&mut panel, &ctx, Key::Enter, M::NONE);
        assert!(panel.pending.is_some());
        assert!(panel.tasks.is_none());
    }

    #[test]
    fn named_actions_revalidate_and_both_bluetooth_directions_require_review() {
        let ctx = egui::Context::default();
        let mut bt = Devices::open("bluetooth", &ctx, true);
        let key = bt
            .data
            .commands()
            .into_iter()
            .find(|d| d.device.active && !d.connect)
            .unwrap()
            .key;
        bt.request_command(&ctx, key.clone());
        assert!(bt.pending.is_some());
        #[cfg(feature = "hotkeys")]
        assert!(bt.guards_blur());
        assert!(!bt.show(&ctx, true, &[]));
        #[cfg(feature = "hotkeys")]
        assert!(!bt.guards_blur());
        assert!(bt.data.resolve_command(&key).unwrap().device.active);
        let connect = bt
            .data
            .commands()
            .into_iter()
            .find(|d| !d.device.active && d.connect)
            .unwrap()
            .key;
        bt.request_command(&ctx, connect.clone());
        assert!(bt.pending.as_ref().is_some_and(|d| !d.active));
        assert!(bt.tasks.is_none());
        assert!(!bt.show(&ctx, true, &[]));
        assert!(!bt.data.resolve_command(&connect).unwrap().device.active);
        bt.request_command(&ctx, "bt:disconnect:ffffffffffff".into());
        assert!(bt.pending.is_none());
        assert!(bt.tasks.is_none());
        let mut audio = Devices::open("audio", &ctx, true);
        let command = audio
            .data
            .commands()
            .into_iter()
            .find(|c| !c.device.active)
            .unwrap();
        audio.request_command(&ctx, command.key.clone());
        assert!(
            audio
                .data
                .resolve_command(&command.key)
                .unwrap()
                .device
                .active
        );
    }

    #[test]
    fn volume_track_and_layered_escape() {
        let rect = egui::Rect::from_min_size(egui::pos2(54., 75.), egui::vec2(625., 6.));
        for (point, pct) in [(46., 0), (54., 0), (366.5, 50), (679., 100), (687., 100)] {
            assert_eq!(volume_at(rect, point), pct);
        }
        let ctx = egui::Context::default();
        let mut panel = Devices::open("audio", &ctx, true);
        panel.filter = "air".into();
        panel.actions = true;
        panel.volume = None;
        press(
            &mut panel,
            &ctx,
            egui::Key::ArrowRight,
            egui::Modifiers::COMMAND,
        );
        assert_eq!(panel.volume, None);
        assert!(!panel.show(&ctx, true, &[]));
        assert!(!panel.actions);
        assert_eq!(panel.filter, "air");
        assert!(!panel.show(&ctx, true, &[]));
        assert!(panel.filter.is_empty());
        assert!(panel.show(&ctx, true, &[]));
        assert!(panel.tasks.is_none());
    }

    #[test]
    fn selection_survives_connection_order_change() {
        let ctx = egui::Context::default();
        let mut panel = Devices::open("bluetooth", &ctx, true);
        let chosen = panel.current().unwrap();
        panel.start(&ctx, Task::Switch(chosen.clone()));
        assert!(panel.current().unwrap().same_endpoint(&chosen));
        assert!(!panel.current().unwrap().active);
        assert_ne!(panel.selected, 0);
    }

    #[test]
    fn action_menu_keyboard_uses_current_row_and_reviews_both_bluetooth_directions() {
        use egui::{Key, Modifiers as M};
        let ctx = egui::Context::default();
        let mut panel = Devices::open("audio", &ctx, true);
        press(&mut panel, &ctx, Key::ArrowDown, M::NONE);
        let selected = panel.current().unwrap();
        press(&mut panel, &ctx, Key::K, M::COMMAND);
        press(&mut panel, &ctx, Key::ArrowDown, M::NONE);
        press(&mut panel, &ctx, Key::Enter, M::NONE);
        assert_eq!(panel.pin, favorites::toggle(&panel.data, &selected, &[]));
        assert!(panel.pin.is_some());
        assert!(!panel.actions);
        let mut bt = Devices::open("bluetooth", &ctx, true);
        press(&mut bt, &ctx, Key::K, M::COMMAND);
        press(&mut bt, &ctx, Key::Enter, M::NONE);
        assert!(bt.pending.is_some());
        assert!(bt.current().unwrap().active);
        assert!(bt.tasks.is_none());
        assert!(!bt.show(&ctx, true, &[]));
        bt.filter = "sony".into();
        press(&mut bt, &ctx, Key::K, M::COMMAND);
        press(&mut bt, &ctx, Key::Enter, M::NONE);
        assert!(bt.pending.as_ref().is_some_and(|d| !d.active));
        assert!(!bt.current().unwrap().active);
        assert!(bt.tasks.is_none());
    }

    #[test]
    fn snapshot_sync_updates_root_favorites_and_status_without_disk_or_provider_access() {
        let ctx = egui::Context::default();
        let mut app = silex::Launcher::new(std::path::PathBuf::new(), true);
        let mut panel = Devices::open("audio", &ctx, true);
        let target = panel.data.devices[3].clone();
        assert!(panel.sync_catalog(&mut app));
        assert!(!panel.sync_catalog(&mut app));
        let command = panel.data.commands()[3].key.clone();
        panel.pin = favorites::toggle(&panel.data, &target, app.profile.pins());
        assert!(panel.sync_catalog(&mut app));
        assert_eq!(app.profile.pins()[0], command);
        assert!(app.search("", 50).iter().any(|row| row.key == command));
        panel.start(&ctx, Task::Switch(target.clone()));
        assert_eq!(panel.message, "Output: AirPods Pro");
        assert!(panel.sync_catalog(&mut app));
        assert!(
            app.search("AirPods", 50)
                .iter()
                .any(|row| row.key == command && row.detail.contains("Current"))
        );
        panel.pin = favorites::toggle(&panel.data, &target, app.profile.pins());
        assert!(panel.sync_catalog(&mut app));
        assert!(!app.profile.pins().contains(&command));
        panel.start(&ctx, Task::Mute);
        panel.start(&ctx, Task::Volume(0));
        assert_eq!(panel.data.muted, Some(true));
        panel.start(&ctx, Task::Volume(1));
        assert_eq!(panel.data.muted, Some(false));
        let mut bt = Devices::open("bluetooth", &ctx, true);
        let target = bt.data.devices[0].clone();
        bt.switching = Some(target.clone());
        bt.on_snapshot();
        assert!(bt.message.contains("not yet confirmed"));
        bt.start(&ctx, Task::Switch(target));
        assert!(bt.message.starts_with("Disconnected"));
        assert!(bt.sync_catalog(&mut app));
        assert!(
            app.search("AirPods", 50)
                .iter()
                .any(|row| row.key.starts_with("bt:connect:")
                    && row.detail.contains("Not Connected"))
        );
        assert!(
            app.search("AirPods", 50)
                .iter()
                .any(|row| row.key == command)
        );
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
            switching: None,
            requested: None,
            selected: 0,
            actions: false,
            menu_row: 0,
            menu_filter: String::new(),
            dirty: false,
            reveal: false,
            pin: None,
        };
        panel.poll();
        assert!(panel.tasks.is_some());
        tx.send(Ok(Some(Snapshot {
            volume: Some(55),
            ..Default::default()
        })))
        .unwrap();
        let ctx = egui::Context::default();
        let frame = ctx.run(Default::default(), |ctx| {
            assert!(!panel.show(ctx, false, &[]));
        });
        assert!(!frame.shapes.is_empty());
        assert_eq!(panel.volume, Some(55));
        assert!(panel.show(&ctx, true, &[]));
    }
}
