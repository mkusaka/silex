//! One worker per active command. Closing the panel disconnects both channels.
mod pack;
mod speed;
use eframe::egui::{self, Color32};
use serde_json::Value;
use silex::{
    Launcher,
    plugin::{self, Event, Session},
};
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    time::Duration,
};

enum Message {
    Wake,
    Field(Value),
    Submit(Vec<Value>),
    Query(String),
    Select(String),
    Action(String, String),
    Refresh,
    Back,
    End,
}

impl Message {
    fn event(&self) -> Event<'_> {
        match self {
            Self::Field(row) => Event::Field(row),
            Self::Submit(rows) => Event::Submit(rows),
            Self::Wake => Event::Wake,
            Self::Query(q) => Event::Query(q),
            Self::Select(id) => Event::Select(id),
            Self::Action(id, row) => Event::Action(id, row),
            Self::Refresh => Event::Refresh,
            Self::Back => Event::Back,
            Self::End => Event::End,
        }
    }
}

struct Worker {
    grant: Receiver<plugin::Storage>,
    input: SyncSender<Message>,
    output: Receiver<Result<Value, String>>,
}

#[derive(Default)]
pub struct PluginPanel {
    pack: Option<pack::PackPanel>,
    worker: Option<Worker>,
    permission: Option<(plugin::Storage, bool)>,
    busy: bool,
    wake: Option<std::time::Instant>,
    error: String,
    key: String,
    query: String,
    selected: String,
    view: Value,
    confirmation: Option<(String, Message)>,
    catalog: Option<Vec<(String, String, String)>>,
}
fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
fn matches(row: &Value, query: &str) -> bool {
    let haystack = ["title", "subtitle", "accessory"]
        .map(|key| field(row, key))
        .join(" ")
        .to_lowercase();
    query
        .split_whitespace()
        .all(|word| haystack.contains(&word.to_lowercase()))
}
fn actions(
    ui: &mut egui::Ui,
    owner: &Value,
    target: &str,
    enter: bool,
) -> Option<(String, Message)> {
    let mut result = None;
    ui.horizontal_wrapped(|ui| {
        for (i, a) in owner["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let title = field(a, "title");
            if ui.button(title).clicked() || (i == 0 && enter) {
                let confirm = field(a, "confirm");
                let text = if !confirm.is_empty() {
                    confirm.into()
                } else if a["destructive"] == true {
                    format!("Confirm {title}?")
                } else {
                    String::new()
                };
                result = Some((text, Message::Action(field(a, "id").into(), target.into())));
            }
        }
    });
    result
}
fn draw_form(ui: &mut egui::Ui, fields: &mut [Value], label: &str) -> Option<Message> {
    let mut next = None;
    let mut denied = false;
    for row in fields.iter_mut() {
        ui.push_id(field(row, "id").to_owned(), |ui| {
            ui.strong(field(row, "label"));
            let mut text = field(row, "value").to_owned();
            match field(row, "type") {
                "check" => {
                    let mut checked = row["value"].as_bool().unwrap_or(false);
                    if ui.checkbox(&mut checked, "Enabled").changed() {
                        row["value"] = Value::Bool(checked)
                    }
                }
                "drop" => {
                    egui::ComboBox::from_id_salt("option")
                        .selected_text(&text)
                        .show_ui(ui, |ui| {
                            for option in row["options"].as_array().into_iter().flatten() {
                                ui.selectable_value(
                                    &mut text,
                                    field(option, "value").to_owned(),
                                    field(option, "label"),
                                );
                            }
                        });
                    row["value"] = Value::String(text);
                }
                "text" | "area" => {
                    let edit = if row["type"] == "area" {
                        egui::TextEdit::multiline(&mut text).desired_rows(3)
                    } else {
                        egui::TextEdit::singleline(&mut text)
                    };
                    ui.add(edit.char_limit(4096).hint_text(field(row, "placeholder")));
                    row["value"] = Value::String(text);
                }
                _ => {
                    ui.weak("Secret fields are unavailable in offline previews.");
                    denied = true;
                    return;
                }
            }
            if !field(row, "error").is_empty() {
                ui.colored_label(Color32::LIGHT_RED, field(row, "error"));
            }
            if ui.small_button("Apply field").clicked() {
                next = Some(Message::Field(row.clone()))
            }
        });
    }
    if !denied
        && ui
            .button(if label.is_empty() { "Submit" } else { label })
            .clicked()
    {
        next = Some(Message::Submit(fields.to_vec()))
    }
    next
}

impl PluginPanel {
    pub fn open(&mut self, app: &Launcher, id: &str) {
        *self = Self::default();
        if app.demo {
            self.error = "Plugin execution is disabled in demo mode.".into();
            return;
        }
        let home = app.home.clone();
        self.key = id.to_owned();
        if let Some(command) = silex::extensions::command(&app.home.join("config"), id) {
            self.pack = Some(pack::PackPanel::new(command));
            return;
        }
        let key = self.key.clone();
        let (input, rx) = mpsc::sync_channel::<Message>(1);
        let (tx, output) = mpsc::sync_channel(1);
        let (permissions, grant) = mpsc::sync_channel(1);
        self.worker = Some(Worker {
            input,
            output,
            grant,
        });
        self.busy = true;
        std::thread::spawn(move || {
            let (mut session, initial) = match Session::prepare(&home, &key).and_then(|launch| {
                if let Some(storage) = launch.storage() {
                    let _ = permissions.send(storage);
                }
                launch.launch()
            }) {
                Ok(pair) => pair,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let mut initial = initial;
            initial["logs"] = serde_json::json!(session.logs().collect::<Vec<_>>());
            if tx.send(Ok(initial)).is_err() {
                return;
            }
            for message in rx {
                let mut response = session.send(message.event());
                if let Ok(view) = &mut response {
                    view["logs"] = serde_json::json!(session.logs().collect::<Vec<_>>());
                }
                let failed = response.is_err();
                if tx.send(response).is_err() || failed {
                    break;
                }
            }
        });
    }
    fn poll(&mut self, ui: &egui::Ui) {
        let Some(worker) = self.worker.as_ref().filter(|_| self.busy) else {
            return;
        };
        let response = worker.output.try_recv();
        if let Ok(storage) = worker.grant.try_recv() {
            let enabled = storage.allowed();
            self.permission = Some((storage, enabled));
        }
        match response {
            Ok(Ok(view)) => {
                self.wake = view["metadata"]["wake_ms"]
                    .as_u64()
                    .map(|n| std::time::Instant::now() + Duration::from_millis(n));
                let selected = field(&view["metadata"], "selected");
                if !selected.is_empty() {
                    self.selected = selected.into()
                }
                self.view = view;
            }
            Ok(Err(e)) => {
                self.error = e;
                self.worker = None;
            }
            Err(TryRecvError::Disconnected) => {
                self.error = "Plugin worker exited.".into();
                self.worker = None;
            }
            Err(TryRecvError::Empty) => {
                ui.ctx().request_repaint_after(Duration::from_millis(40));
                return;
            }
        }
        self.busy = false;
    }
    fn submit(&mut self, ui: &egui::Ui, msg: Message) {
        if let Some(worker) = &self.worker
            && !self.busy
        {
            if worker.input.try_send(msg).is_ok() {
                self.busy = true;
                ui.ctx().request_repaint()
            } else {
                self.error = "Could not send plugin event.".into();
                self.worker = None
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.heading("Extensions");
        if app.demo {
            *self = Self::default();
            ui.label("Plugin execution is disabled in demo mode.");
            return;
        }

        if self.key.is_empty() {
            if ui.button("Reload installed commands").clicked() {
                self.catalog = None
            }
            let catalog = self.catalog.get_or_insert_with(|| {
                let mut rows = silex::extensions::installed(&app.home.join("config"));
                rows.extend(plugin::installed(&app.home));
                rows
            });
            if catalog.is_empty() {
                ui.label("Install a local plugin with silex plugin install DIR.");
            }
            let mut activate = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (id, title, _) in catalog {
                    if ui.button(format!("{title}  ·  {id}")).clicked() {
                        activate = Some(id.clone())
                    }
                }
            });
            if let Some(id) = activate {
                self.open(app, &id)
            }
            return;
        }
        if ui.button("Close session").clicked() {
            *self = Self::default();
            return;
        }
        ui.strong(&self.key);
        if let Some(panel) = &mut self.pack {
            panel.show(ui, app);
            return;
        }
        ui.weak("Offline preview · Clipboard changes require a separate Copy click.");
        self.poll(ui);
        if !self.busy
            && let Some((storage, enabled)) = &self.permission
        {
            ui.label("Local storage · This build may read and change up to 4 MiB of this plugin’s saved data when allowed.");
            if ui
                .button(if *enabled {
                    "Revoke storage and restart"
                } else {
                    "Allow local storage and restart"
                })
                .clicked()
            {
                if storage.set(!enabled).is_ok() {
                    let key = self.key.clone();
                    self.open(app, &key);
                } else {
                    self.error =
                        "Could not change permission. Close any other sessions and retry.".into();
                }
                return;
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
            return;
        }
        if self.busy {
            ui.spinner();
            return;
        }
        if let Some((text, _)) = &self.confirmation {
            ui.label(text);
            if ui.button("Confirm action").clicked() {
                if let Some((_, msg)) = self.confirmation.take() {
                    self.submit(ui, msg)
                }
            } else if ui.button("Cancel").clicked() {
                self.confirmation = None
            }
            return;
        }
        if self.view["view"] == "form" {
            let label = field(&self.view["metadata"], "submit").to_owned();
            if let Some(rows) = self.view["metadata"]["fields"].as_array_mut()
                && let Some(msg) = egui::ScrollArea::vertical()
                    .id_salt("form")
                    .max_height(ui.available_height() * 0.65)
                    .show(ui, |ui| draw_form(ui, rows, &label))
                    .inner
            {
                self.submit(ui, msg);
                return;
            }
        }
        let meta = &self.view["metadata"];
        let host = field(meta, "filter") == "host";
        let mut next = None;
        let mut enter = false;
        ui.horizontal(|ui| {
            if meta["back"] == true && ui.button("Back").clicked() {
                next = Some(Message::Back)
            }
            if ui.button("Refresh").clicked() {
                next = Some(Message::Refresh)
            }
            if self.view["view"] == "list" && ui.button("Load more").clicked() {
                next = Some(Message::End)
            }
        });
        if matches!(field(&self.view, "view"), "list" | "grid" | "inline") {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .char_limit(4096)
                        .hint_text(field(meta, "placeholder")),
                );
                enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !host && (ui.button("Search").clicked() || enter) {
                    next = Some(Message::Query(self.query.clone()));
                    enter = false;
                }
            });
        }
        let mut action = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in self.view["previews"].as_array().into_iter().flatten() {
                ui.group(|ui| {
                    let kind = field(p, "kind");
                    ui.strong(format!("Preview · {kind}"));
                    let text = field(p, "text");
                    ui.label(text);
                    if matches!(kind, "copy" | "paste") && ui.button("Copy text").clicked() {
                        ui.ctx().copy_text(text.into())
                    }
                });
            }
            for key in ["title", "value", "detail", "error"] {
                if let Some(v) = meta[key].as_str().filter(|s| !s.is_empty()) {
                    ui.label(v);
                }
            }
            let rows: Vec<_> = self.view["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| !host || matches(row, &self.query))
                .collect();
            if !rows.iter().any(|row| field(row, "id") == self.selected) {
                self.selected = rows
                    .first()
                    .map(|row| field(row, "id"))
                    .unwrap_or_default()
                    .into();
            }
            action = actions(ui, meta, "", false);
            for row in rows {
                let id = field(row, "id");
                let selected = self.selected == id;
                let label = ["title", "subtitle", "accessory"]
                    .map(|key| field(row, key))
                    .join("  ");
                if ui.selectable_label(selected, label).clicked() && !id.is_empty() {
                    self.selected = id.into();
                    next = Some(Message::Select(id.into()))
                }
                if selected {
                    if let Some(detail) = row["detail"].as_str() {
                        ui.label(detail);
                    }
                    action = actions(ui, row, id, enter).or(action.take());
                }
            }
        });
        if let Some((text, msg)) = action {
            if text.is_empty() {
                next = Some(msg)
            } else {
                self.confirmation = Some((text, msg));
                return;
            }
        }
        if let Some(logs) = self.view["logs"].as_array().filter(|rows| !rows.is_empty()) {
            ui.collapsing("Session diagnostics", |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("session-logs")
                    .max_height(80.)
                    .show(ui, |ui| {
                        for text in logs.iter().filter_map(Value::as_str) {
                            ui.monospace(text);
                        }
                    });
            });
        }
        if let Some(msg) = next {
            self.submit(ui, msg)
        } else if let Some(at) = self.wake {
            let delay = at.saturating_duration_since(std::time::Instant::now());
            if delay.is_zero() {
                self.submit(ui, Message::Wake)
            } else {
                ui.ctx().request_repaint_after(delay)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_filter_and_demo() {
        let row = serde_json::json!({"title":"Hello","subtitle":"WORLD"});
        assert!(matches(&row, "world HEL"));
        assert!(!matches(&row, "hello bye"));
        let mut panel = PluginPanel::default();
        panel.open(&Launcher::new(Default::default(), true), "ext:test/run");
        assert!(panel.worker.is_none());
    }
}
