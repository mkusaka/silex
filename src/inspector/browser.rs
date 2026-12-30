//! Live storage commands resolve against the displayed report and never
//! against unsubmitted edits in the directory field.
use super::{Inspector, Value, bytes, drill::child_path, egui};
use egui::Key;
use std::{
    path::Path,
    process::{Command, Stdio},
};

#[derive(Default)]
pub(super) struct Browser {
    pub cursor: usize,
    pub message: String,
    pub actions: bool,
    pub reveal: bool,
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Explore(usize),
    Reveal(usize),
    Copy(usize),
    Mark(usize),
    Review,
    Rescan,
    Home,
    Disk,
    Parent,
}

fn reveal_command(os: &str, path: &Path) -> Option<Command> {
    if !path.is_absolute() || path.to_str()?.chars().any(char::is_control) {
        return None;
    }
    let mut command = match os {
        "macos" => {
            let mut c = Command::new("/usr/bin/open");
            c.arg("-R").arg(path);
            c
        }
        "linux" => {
            let mut c = Command::new("xdg-open");
            c.arg(path.parent()?);
            c
        }
        "windows" => {
            let mut c = Command::new("explorer.exe");
            c.arg("/select,").arg(path);
            c
        }
        _ => return None,
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Some(command)
}

pub(super) fn details(report: &Value) -> String {
    let n = |k: &str| report[k].as_u64().unwrap_or_default();
    let mut text = format!(
        "{} files · {} folders\n{} measured · {} logical",
        n("files"),
        n("folders"),
        bytes(n("bytes")),
        bytes(n("logical_bytes"))
    );
    if report.get("skipped").is_some() {
        text.push_str(&format!(
            "\n{} skipped · {} links · {} duplicates",
            n("skipped"),
            n("links"),
            n("duplicate_files")
        ));
        if report["truncated"] == true {
            text.push_str("\nScan limit reached");
        }
    }
    text
}

pub(super) fn indices(rows: &[Value], filter: &str) -> Vec<usize> {
    let filter = filter.trim().to_lowercase();
    rows.iter()
        .enumerate()
        .filter_map(|(i, r)| {
            r["name"]
                .as_str()
                .filter(|name| name.to_lowercase().contains(&filter))
                .map(|_| i)
        })
        .collect()
}

// Capture the chord before a Backspace can erase the last filter character.
pub(super) fn drill_key(ctx: &egui::Context, enabled: bool) -> Option<Key> {
    if !enabled
        || ctx
            .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
            .unwrap_or(false)
    {
        return None;
    }
    ctx.input(|i| {
        if !i.focused
            || i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Ime(_)
                )
            })
        {
            return None;
        }
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key: key @ (Key::ArrowLeft | Key::ArrowRight | Key::Backspace),
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if modifiers.is_none() => Some(*key),
            _ => None,
        })
    })
}

impl Browser {
    pub fn selected(
        &mut self,
        ui: &egui::Ui,
        visible: &[usize],
        path_focus: bool,
        editing: bool,
    ) -> Option<usize> {
        if !path_focus && !self.actions {
            self.reveal |=
                super::storage::navigate(ui.ctx(), &mut self.cursor, visible.len(), 7, editing);
        }
        self.cursor = self.cursor.min(visible.len().saturating_sub(1));
        visible.get(self.cursor).copied()
    }
    pub fn controls(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<usize>,
        marked: usize,
        allow_keys: bool,
    ) -> Option<Action> {
        let mut action = None;
        let cmd =
            |key| allow_keys && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
        if cmd(Key::K) {
            self.actions = !self.actions;
        }
        if cmd(Key::R) {
            action = Some(Action::Rescan);
        }
        if marked > 0 && cmd(Key::L) {
            action = Some(Action::Review);
        }
        if let Some(i) = current
            && allow_keys
        {
            if cmd(Key::Enter) {
                action = Some(Action::Reveal(i));
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                action = Some(Action::Explore(i));
            } else if ui.input(|i| {
                i.modifiers.command
                    && i.modifiers.shift
                    && (i.key_pressed(Key::C) || i.events.contains(&egui::Event::Copy))
            }) {
                action = Some(Action::Copy(i));
            } else if cfg!(target_os = "macos") && cmd(Key::D) {
                action = Some(Action::Mark(i));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Actions").clicked() {
                self.actions = !self.actions;
            }
            if marked > 0 && ui.button(format!("Review ({marked})")).clicked() {
                action = Some(Action::Review);
            }
            if !self.message.is_empty() {
                ui.weak(&self.message);
            }
        });
        if self.actions {
            egui::Area::new("storage-live-actions".into())
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-14., 52.))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let mut option = |title: &str, choice| {
                            if ui.button(title).clicked() {
                                action = Some(choice);
                            }
                        };
                        if let Some(i) = current {
                            option("Explore or reveal", Action::Explore(i));
                            option("Show in file manager", Action::Reveal(i));
                            option("Copy path", Action::Copy(i));
                            if cfg!(target_os = "macos") {
                                option("Mark or unmark for Trash", Action::Mark(i));
                            }
                        }
                        if marked > 0 {
                            option("Review marked items", Action::Review);
                        }
                        option("Rescan", Action::Rescan);
                        option("Scan Home Folder", Action::Home);
                        if cfg!(target_os = "macos") {
                            option("Scan Data Volume", Action::Disk);
                        }
                    });
                });
        }
        action
    }
}

impl Inspector {
    pub(super) fn storage_action(&mut self, ctx: &egui::Context, action: Action) {
        if self.demo || self.storage.pending.is_some() || self.cleanup.review {
            return;
        }
        self.browser.actions = false;
        self.browser.message.clear();
        match action {
            Action::Parent => {
                self.restore_directory();
            }
            Action::Review => self.cleanup.open(),
            Action::Home | Action::Disk | Action::Rescan => {
                let path = match action {
                    Action::Home => {
                        std::env::home_dir().and_then(|p| p.into_os_string().into_string().ok())
                    }
                    Action::Disk => Some("/System/Volumes/Data".into()),
                    _ => Some(self.scanned.clone()),
                };
                if let Some(path) = path.filter(|p| !p.is_empty()) {
                    if !matches!(action, Action::Rescan) {
                        self.parents.clear();
                        self.storage_filter.clear();
                    }
                    self.storage.data = None;
                    self.path = path.clone();
                    self.scanned = path.clone();
                    self.browser.cursor = 0;
                    self.scan_started = None;
                    self.storage.launch(ctx, vec!["storage".into(), path]);
                }
            }
            Action::Explore(i) | Action::Reveal(i) | Action::Copy(i) | Action::Mark(i) => {
                let Some(report) = self.storage.data.as_ref() else {
                    return;
                };
                let Some(item) = report["rows"].get(i) else {
                    return;
                };
                let Some(path) = item["name"]
                    .as_str()
                    .and_then(|name| child_path(&self.scanned, name))
                else {
                    self.browser.message = "Item name cannot be represented".into();
                    return;
                };
                match action {
                    Action::Explore(_) if item["folder"] == true => self.enter_directory(ctx, i),
                    Action::Copy(_) => {
                        ctx.copy_text(path);
                        self.browser.message = "Path copied".into();
                    }
                    Action::Mark(_) => {
                        if let Some(home) =
                            std::env::home_dir().and_then(|p| p.into_os_string().into_string().ok())
                        {
                            self.browser.message = self
                                .cleanup
                                .toggle(path, item, &home, report["partial"] == false)
                                .into();
                        }
                    }
                    _ => {
                        let command = std::path::absolute(path)
                            .ok()
                            .and_then(|p| reveal_command(std::env::consts::OS, &p));
                        if let Some(mut child) = command.and_then(|mut c| c.spawn().ok()) {
                            std::thread::spawn(move || {
                                let _ = child.wait();
                            });
                        } else {
                            self.browser.message = "File manager unavailable".into();
                        }
                    }
                }
            }
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn filtered_indices_are_tied_to_the_report() {
        let rows = [
            json!({"name":"Other"}),
            json!({"name":"Editor"}),
            json!({"name":"Video"}),
        ];
        assert_eq!(indices(&rows, " E "), vec![0, 1, 2]);
        assert_eq!(indices(&rows, "ID"), vec![2]);
        let mut panel = Inspector {
            path: "unsubmitted".into(),
            scanned: "shown".into(),
            ..Default::default()
        };
        panel.storage.data = Some(json!({"rows":rows}));
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| {
            panel.storage_action(ctx, Action::Copy(2))
        });
        assert!(out.platform_output.commands.iter().any(|cmd|matches!(cmd,egui::OutputCommand::CopyText(s) if Path::new(s)==Path::new("shown").join("Video"))));
        assert!(panel.storage.pending.is_none());
    }
    #[test]
    fn drill_requires_an_idle_empty_filter_and_fresh_input() {
        let key = |key, repeat| egui::Event::Key {
            key,
            repeat,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
            physical_key: None,
        };
        for (events, enabled, want) in [
            (vec![key(Key::Backspace, false)], false, None),
            (vec![key(Key::Backspace, true)], true, None),
            (
                vec![key(Key::ArrowRight, false), egui::Event::Text("z".into())],
                true,
                None,
            ),
            (vec![key(Key::ArrowLeft, false)], true, Some(Key::ArrowLeft)),
            (
                vec![key(Key::ArrowRight, false)],
                true,
                Some(Key::ArrowRight),
            ),
        ] {
            let ctx = egui::Context::default();
            // egui derives repeat from held keys rather than trusting the raw flag.
            if matches!(events.first(), Some(egui::Event::Key { repeat: true, .. })) {
                let _ = ctx.run(
                    egui::RawInput {
                        events: vec![key(Key::Backspace, false)],
                        ..Default::default()
                    },
                    |_| {},
                );
            }
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| assert_eq!(drill_key(ctx, enabled), want),
            );
        }
    }

    #[test]
    fn keyboard_uses_visible_order_after_filtering_and_copies_snapshot_path() {
        let mut panel = Inspector {
            path: "unsubmitted".into(),
            scanned: "shown".into(),
            storage_filter: "match".into(),
            ..Default::default()
        };
        panel.storage.data = Some(json!({"bytes":30,"rows":[
            {"name":"match one","bytes":10},{"name":"other","bytes":10},{"name":"match two","bytes":10}]}));
        let ctx = egui::Context::default();
        let mut press = |key, modifiers| {
            let events = [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    physical_key: None,
                    repeat: false,
                })
                .into();
            let input = egui::RawInput {
                modifiers,
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, "storage", false, ""));
            })
        };
        press(Key::ArrowDown, egui::Modifiers::NONE);
        let out = press(Key::C, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        assert_eq!(panel.browser.cursor, 1);
        assert!(out.platform_output.commands.iter().any(|cmd|matches!(cmd,egui::OutputCommand::CopyText(s) if Path::new(s)==Path::new("shown").join("match two"))));
        assert!(panel.storage.pending.is_none());
    }
    #[test]
    fn reveal_uses_separate_arguments_and_never_opens_a_file_on_linux() {
        let root = if cfg!(windows) { "C:/Home" } else { "/Home" };
        let path = Path::new(root).join("a b.desktop");
        let cmd = reveal_command("linux", &path).unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [Path::new(root).as_os_str()]
        );
        let mac = reveal_command("macos", &path).unwrap();
        assert_eq!(mac.get_args().next().unwrap(), "-R");
        assert_eq!(mac.get_args().last().unwrap(), path.as_os_str());
        assert!(reveal_command("macos", Path::new("relative")).is_none());
    }
}
