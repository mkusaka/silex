//! Mouse and keyboard use the same commands and disconnect review.
use super::{Device, Devices, Kind, Task, egui, favorites};

enum Choice {
    Run(Task),
    Review(Device),
    Pin(String, bool),
    Already,
    Bluetooth,
}

impl Devices {
    fn choices(&self, pins: &[String]) -> Vec<(&'static str, Choice)> {
        let mut choices = Vec::new();
        if let Some(d) = self.current()
            && (self.demo || d.can_switch())
        {
            let title = match d.kind {
                Kind::Output => "Set as Default Output",
                Kind::Input => "Set as Default Input",
                Kind::Bluetooth if d.active => "Disconnect",
                Kind::Bluetooth => "Connect",
            };
            let choice = match (d.kind, d.active) {
                (Kind::Bluetooth, true) => Choice::Review(d.clone()),
                (_, true) => Choice::Already,
                (_, false) => Choice::Run(Task::Switch(d.clone())),
            };
            choices.push((title, choice));
            if let Some(both) = Self::pair_task(&self.data, &d) {
                choices.push((
                    "Set as Default Output & Input   Shift Enter",
                    Choice::Run(both),
                ));
            }
            if let Some((key, add)) = favorites::toggle(&self.data, &d, pins) {
                choices.push((
                    if add {
                        "Add to Favorites"
                    } else {
                        "Unpin from Favorites"
                    },
                    Choice::Pin(key, add),
                ));
            }
        }
        if self.key == "audio" {
            choices.push((
                if self.data.muted == Some(true) {
                    "Unmute"
                } else {
                    "Mute"
                },
                Choice::Run(Task::Mute),
            ));
            if let Some(volume) = self.volume {
                choices.push((
                    "Volume Up   +5%",
                    Choice::Run(Task::Volume((volume + 5).min(100))),
                ));
                choices.push((
                    "Volume Down   −5%",
                    Choice::Run(Task::Volume(volume.saturating_sub(5))),
                ));
            }
            choices.push((
                if self.data.microphone_muted == Some(true) {
                    "Unmute mic"
                } else {
                    "Toggle mic mute"
                },
                Choice::Run(Task::Microphone),
            ));
            choices.push(("Bluetooth Devices", Choice::Bluetooth));
        }
        let settings_first = self.key == "bluetooth" && cfg!(windows) && !self.demo;
        if settings_first {
            choices.push(("Open Bluetooth Settings", Choice::Run(Task::Settings)));
        }
        choices.push(("Refresh Devices", Choice::Run(Task::Refresh)));
        if !self.demo && !settings_first {
            choices.push(("System Settings", Choice::Run(Task::Settings)));
        }
        choices
    }

    pub(super) fn menu(
        &mut self,
        ui: &mut egui::Ui,
        pins: &[String],
        action: &mut Option<Task>,
        to_bluetooth: &mut bool,
    ) {
        let choices = self.choices(pins);
        let (up, down, enter, both) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
                i.modifiers.shift,
            )
        });
        self.menu_row = (self.menu_row.saturating_sub(usize::from(up)) + usize::from(down))
            .min(choices.len() - 1);
        let mut selected = None;
        egui::ScrollArea::vertical()
            .id_salt("device-actions")
            .show(ui, |ui| {
                for (index, (title, choice)) in choices.into_iter().enumerate() {
                    let highlighted = index == self.menu_row;
                    let row = ui.selectable_label(highlighted, title);
                    if highlighted && (up || down) {
                        row.scroll_to_me(None);
                    }
                    let shortcut = if both {
                        matches!(choice, Choice::Run(Task::Both(..)))
                    } else {
                        highlighted
                    };
                    if row.clicked() || (enter && shortcut && ui.is_enabled()) {
                        selected = Some(choice);
                    }
                }
            });
        if let Some(choice) = selected {
            self.actions = false;
            match choice {
                Choice::Run(task) => *action = Some(task),
                Choice::Pin(key, add) => self.pin = Some((key, add)),
                Choice::Review(device) => self.pending = Some(device),
                Choice::Already => self.message = "Already selected".into(),
                Choice::Bluetooth => *to_bluetooth = true,
            }
        }
    }
}
