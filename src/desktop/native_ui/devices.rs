use super::{Receiver, egui, mpsc};
use silex::native::devices::{self, Device, Kind, Snapshot};

pub(super) struct Devices {
    key: &'static str,
    data: Snapshot,
    tasks: Option<Receiver<Result<Snapshot, String>>>,
    filter: String,
    message: String,
    volume: Option<u8>,
    pending: Option<Device>,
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
    pub(super) fn open(key: &'static str, ctx: &egui::Context) -> Self {
        let mut panel = Self {
            key,
            data: Snapshot::default(),
            tasks: None,
            filter: String::new(),
            message: String::new(),
            volume: None,
            pending: None,
        };
        panel.start(ctx, Task::Refresh);
        panel
    }
    fn start(&mut self, ctx: &egui::Context, task: Task) {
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
            return true;
        }
        let mut close = false;
        let mut action = None;
        egui::CentralPanel::default().show(ctx, |ui| {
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
            ui.horizontal(|ui| {
                if ui.button("Back").clicked() {
                    close = true
                }
                ui.heading(if self.key == "audio" {
                    "Audio & Volume"
                } else {
                    "Bluetooth"
                });
                if self.tasks.is_some() {
                    ui.spinner();
                }
            });
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
            ui.add_enabled_ui(self.tasks.is_none(), |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter).hint_text("Filter devices"),
                    );
                    if ui.button("Refresh").clicked() {
                        action = Some(Task::Refresh);
                    }
                    if ui.button("System Settings").clicked() {
                        action = Some(Task::Settings);
                    }
                });
                if self.key == "audio" {
                    self.audio(ui, &mut action);
                }
                if self.tasks.is_none() && self.data.devices.is_empty() {
                    ui.label("No devices found.");
                }
                let filter = self.filter.to_lowercase();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (kind, heading) in [
                        (Kind::Output, "Output"),
                        (Kind::Input, "Input"),
                        (Kind::Bluetooth, "Paired devices"),
                    ] {
                        let mut first = true;
                        for d in
                            self.data.devices.iter().filter(|d| {
                                d.kind == kind && d.label.to_lowercase().contains(&filter)
                            })
                        {
                            if first {
                                ui.separator();
                                ui.strong(heading);
                                first = false;
                            }
                            ui.horizontal(|ui| {
                                let is_bt = d.kind == Kind::Bluetooth;
                                let label = match (is_bt, d.active) {
                                    (true, true) if d.can_switch() => "Disconnect",
                                    (true, true) => "Connected",
                                    (true, false) if d.can_switch() => "Connect",
                                    (true, false) => "Paired",
                                    (false, true) => "Default",
                                    (false, false) => "Select",
                                };
                                if ui
                                    .add_enabled(
                                        d.can_switch() && (is_bt || !d.active),
                                        egui::Button::new(label),
                                    )
                                    .clicked()
                                {
                                    if is_bt && d.active {
                                        self.pending = Some(d.clone());
                                    } else {
                                        action = Some(Task::Switch(d.clone()));
                                    }
                                }
                                ui.label(&d.label);
                                if let Some(v) = d.battery {
                                    ui.weak(format!("Battery {v}%"));
                                }
                            });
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
    fn async_snapshot_and_cancel_without_hardware() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut panel = Devices {
            key: "audio",
            data: Snapshot::default(),
            tasks: Some(rx),
            filter: String::new(),
            message: String::new(),
            volume: None,
            pending: None,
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
