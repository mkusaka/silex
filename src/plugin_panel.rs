//! One worker per active command. Closing the panel disconnects both channels.
mod confirmation;
mod demo;
mod detail;
mod inline;
#[cfg(test)]
mod keyboard_test;
mod menu;
mod navigation;
mod pack;
pub use inline::RootPlugins;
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
    Request(u64, String, bool),
    PasteDone(u64, bool),
    Wake,
    Field(Value),
    Submit(Vec<Value>),
    Query(String),
    Select(String),
    Action(String, String),
    Refresh,
    Back,
    End,
    Suspend,
    Resume,
}

impl Message {
    fn event(&self) -> Event<'_> {
        match self {
            Self::Request(..) => unreachable!("handled by worker"),
            Self::Field(row) => Event::Field(row),
            Self::Submit(rows) => Event::Submit(rows),
            Self::PasteDone(id, done) => Event::PasteDone(*id, *done),
            Self::Wake => Event::Wake,
            Self::Query(q) => Event::Query(q),
            Self::Select(id) => Event::Select(id),
            Self::Action(id, row) => Event::Action(id, row),
            Self::Refresh => Event::Refresh,
            Self::Back => Event::Back,
            Self::End => Event::End,
            Self::Suspend => Event::Suspend,
            Self::Resume => Event::Resume,
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
struct Worker {
    stop: silex::services::Cancel,
    grant: Receiver<(bool, plugin::Storage)>,
    input: SyncSender<Message>,
    output: Receiver<Result<Value, String>>,
}

#[derive(Default)]
pub struct PluginPanel {
    failures: plugin::TrapHistory,
    stories: demo::Stories,
    from_root: bool,
    paste_notice: String,
    paste_receipt: Option<(u64, Receiver<()>)>,
    demo_timer: Option<std::time::Instant>,
    pack: Option<pack::PackPanel>,
    worker: Option<Worker>,
    root_permission: Option<(plugin::Storage, bool)>,
    permission: Option<(plugin::Storage, bool)>,
    busy: bool,
    suspended: bool,
    suspend_pending: bool,
    wake: Option<std::time::Instant>,
    error: String,
    key: String,
    arg: String,
    clipboard: String,
    query: String,
    selected: String,
    view: Value,
    menu: Option<menu::Menu>,
    reset_pending: bool,
    confirmation: Option<(String, Message)>,
    catalog: Option<Vec<(String, String, String)>>,
}
fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
fn may_paste(effect: &Value, from_root: bool) -> bool {
    !from_root
        && effect["kind"] == "paste"
        && effect["complete"] == true
        && !field(effect, "text").is_empty()
}

fn matches(row: &Value, query: &str) -> bool {
    let mut haystack = ["title", "subtitle", "accessory", "section"]
        .map(|key| field(row, key))
        .join(" ")
        .to_lowercase();
    for keyword in row["keywords"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        haystack.push(' ');
        haystack.push_str(&keyword.to_lowercase());
    }
    query
        .split_whitespace()
        .all(|word| haystack.contains(&word.to_lowercase()))
}
fn actions(ui: &mut egui::Ui, owner: &Value, target: &str) -> Option<(String, Message)> {
    let mut result = None;
    ui.horizontal_wrapped(|ui| {
        for a in owner["actions"].as_array().into_iter().flatten() {
            let title = field(a, "title");
            let shortcut = field(a, "shortcut");
            let label = if shortcut.is_empty() {
                title.to_owned()
            } else {
                format!("{title}  ·  {shortcut}")
            };
            if !field(a, "id").is_empty() && ui.button(label).clicked() {
                result = Some(navigation::request(a, target));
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
                    let response =
                        ui.add(edit.char_limit(4096).hint_text(field(row, "placeholder")));
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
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
    #[cfg(feature = "hotkeys")]
    pub(crate) fn showing_speedtest(&self) -> bool {
        self.pack.is_some() && self.key == "ext:speedtest/run"
    }

    pub fn speed_demo(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if app.demo
            && speed::demo(
                ui,
                app.options
                    .get("_card")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                &mut self.demo_timer,
            )
        {
            let _ = app.set_mode("root");
        }
    }
    pub fn open(&mut self, app: &Launcher, id: &str) {
        self.open_arg(app, id, String::new());
    }
    fn open_arg(&mut self, app: &Launcher, id: &str, arg: String) {
        self.start(app, id, arg, None, false)
    }
    fn start(
        &mut self,
        app: &Launcher,
        id: &str,
        arg: String,
        clipboard: Option<String>,
        root: bool,
    ) {
        let previous = std::mem::take(&mut self.failures);
        *self = Self::default();
        let history = (!root).then(|| (previous, self.failures.clone()));
        self.arg = arg.clone();
        self.from_root = root;
        if app.demo {
            self.error = "Plugin execution is disabled in demo mode.".into();
            return;
        }
        let home = app.home.clone();
        self.key = id.to_owned();
        if !root {
            // A missing or disabled speed test tool must never fall through
            // to a plugin worker, including on Retry.
            let speedtest = id == "ext:speedtest/run";
            if let Some(command) = silex::extensions::command(&app.home.join("config"), id)
                .filter(|command| !speedtest || command.speed.is_some())
            {
                self.pack = Some(pack::PackPanel::new(command));
                return;
            }
            if speedtest {
                self.error =
                    "Speed test unavailable. Check the installed tool and extension settings."
                        .into();
                return;
            }
        }
        let key = self.key.clone();
        let environment = plugin::Environment {
            light: app.options.get("appearance").is_some_and(|v| v == "light"),
            reduced_motion: app.options.contains_key("_reduced_motion"),
        };
        let (input, rx) = mpsc::sync_channel::<Message>(1);
        let (tx, output) = mpsc::sync_channel(1);
        let (permissions, grant) = mpsc::sync_channel(2);
        let stop = silex::services::Cancel::default();
        self.worker = Some(Worker {
            stop: stop.clone(),
            input,
            output,
            grant,
        });
        self.busy = true;
        std::thread::spawn(move || {
            let (mut session, initial) =
                match Session::prepare_tracked(&home, &key, &arg, environment, history).and_then(
                    |launch| {
                        if root {
                            return launch.isolated_root()?.launch();
                        }
                        if let Some(permission) = launch.root_grant() {
                            let _ = permissions.send((true, permission));
                        }
                        let launch = launch.review_requests();
                        if let Some(storage) = launch.storage() {
                            let _ = permissions.send((false, storage));
                        }
                        if let Some(text) = clipboard {
                            launch.with_clipboard(text)?.launch()
                        } else {
                            launch.launch()
                        }
                    },
                ) {
                    Ok(pair) => pair,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
            let mut initial = initial;
            initial["logs"] = serde_json::json!(session.logs().collect::<Vec<_>>());
            if tx.send(Ok(initial)).is_err() {
                session.retire();
                return;
            }
            for message in rx {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let mut response = match message {
                    Message::Request(id, url, approve) => {
                        session.review_get_with_progress(id, &url, approve, &stop, |view| {
                            // Intermediate repaints may coalesce. The worker always sends the final view.
                            let _ = tx.try_send(Ok(view));
                        })
                    }
                    _ => session.send(message.event()),
                };
                if let Ok(view) = &mut response {
                    view["logs"] = serde_json::json!(session.logs().collect::<Vec<_>>());
                }
                let failed = response.is_err();
                if tx.send(response).is_err() || failed {
                    break;
                }
            }
            // Send on the worker after disconnect, never in Drop on the UI
            // thread. A stopped or revoked session rejects further calls.
            session.retire();
        });
    }
    fn poll(&mut self, ui: &egui::Ui) {
        let Some(worker) = self.worker.as_ref().filter(|_| self.busy) else {
            return;
        };
        let response = worker.output.try_recv();
        while let Ok((root, storage)) = worker.grant.try_recv() {
            let enabled = storage.allowed();
            if root {
                self.root_permission = Some((storage, enabled));
            } else {
                self.permission = Some((storage, enabled));
            }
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
                if self.view["metadata"]["streaming"] == true {
                    ui.ctx().request_repaint_after(Duration::from_millis(40));
                    return;
                }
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
    pub(crate) fn back(&mut self, ctx: &egui::Context) -> bool {
        if std::mem::take(&mut self.reset_pending) {
            return true;
        }
        if let Some(menu) = &mut self.menu {
            if !menu.clear() {
                self.menu = None;
            }
            return true;
        }
        if self.confirmation.take().is_some() {
            return true;
        }
        if self.worker.is_some() && !self.busy && self.view["metadata"]["back"] == true {
            self.submit(ctx, Message::Back);
            return true;
        }
        false
    }
    fn submit(&mut self, ctx: &egui::Context, msg: Message) {
        if let Some(worker) = &self.worker
            && !self.busy
        {
            if worker.input.try_send(msg).is_ok() {
                self.busy = true;
                ctx.request_repaint()
            } else {
                self.error = "Could not send plugin event.".into();
                self.worker = None
            }
        }
    }
    fn poll_paste(&mut self, ctx: &egui::Context) -> bool {
        let Some((id, receipt)) = &self.paste_receipt else {
            return false;
        };
        if self.busy {
            return true;
        }
        let done = match receipt.try_recv() {
            Ok(()) => true,
            Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
                return true;
            }
        };
        let id = *id;
        self.paste_receipt = None;
        self.paste_notice = if done {
            "Paste completed."
        } else {
            "Paste cancelled or unavailable."
        }
        .into();
        self.submit(ctx, Message::PasteDone(id, done));
        true
    }

    fn sync_visibility(&mut self, ctx: &egui::Context, visible: bool) -> bool {
        if self.worker.is_none() {
            self.suspended = false;
            self.suspend_pending = false;
            return visible;
        }
        // A hide during a long request must survive a quick reopen. Discard
        // any late frame before the guest processes Suspend and then Resume.
        if !visible && !self.suspended {
            self.suspend_pending = true;
        }
        if !visible || self.suspend_pending || self.suspended {
            self.clipboard.clear();
            self.paste_receipt = None;
            self.paste_notice.clear();
            self.confirmation = None;
            self.menu = None;
            self.wake = None;
            self.reset_pending = false;
            self.view = Value::Null;
        }
        if self.suspend_pending {
            if !self.busy {
                self.submit(ctx, Message::Suspend);
                self.suspended = self.busy;
                self.suspend_pending = false;
            }
            return false;
        }
        if visible && self.suspended && !self.busy {
            self.submit(ctx, Message::Resume);
            self.suspended = false;
        }
        visible && !self.suspended
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if app.demo {
            if self.worker.is_some() || self.pack.is_some() {
                *self = Self::default();
            }
            if self.stories.show(ui) {
                let _ = app.set_mode("root");
            }
            return;
        }
        let visible = crate::hotkeys::visibility(ui.ctx()) != Some(false);
        self.poll(ui);
        if !self.sync_visibility(ui.ctx(), visible) {
            return;
        }
        if self.poll_paste(ui.ctx()) {
            ui.label(&self.paste_notice);
            return;
        }
        ui.heading("Extensions");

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
        ui.weak("Review each request before sending data or changing your clipboard.");
        if !self.busy
            && let Some((permission, enabled)) = &mut self.root_permission
        {
            let widget = self.view["view"] == "widget";
            ui.weak(if widget {
                "Allow this build to display its offline widget in Root."
            } else {
                "Allow this build to receive Root search text locally. Only allow trusted plugins."
            });
            if ui
                .button(if *enabled {
                    "Disable in Root"
                } else {
                    "Enable in Root"
                })
                .clicked()
            {
                if permission.set(!*enabled).is_ok() {
                    *enabled = !*enabled;
                } else {
                    self.error = "Could not change Root permission.".into();
                }
            }
        }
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
                    self.open_arg(app, &key, self.arg.clone());
                } else {
                    self.error =
                        "Could not change permission. Close any other sessions and retry.".into();
                }
                return;
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
            if self.worker.is_none() && !self.from_root && ui.button("Retry command").clicked() {
                // Retry the original command, never a clipboard grant or a pending effect.
                self.open_arg(app, &self.key.clone(), self.arg.clone());
            }
            return;
        }
        if self.busy {
            ui.spinner();
            if self.view["metadata"]["streaming"] != true {
                return;
            }
            ui.disable();
        }
        if self.reset_pending {
            ui.label("Clear saved data for this extension? This cannot be undone.");
            if let Some(confirmed) = confirmation::buttons(ui) {
                self.reset_pending = false;
                if confirmed {
                    if let Some((storage, true)) = &self.permission
                        && storage.reset().is_ok()
                    {
                        self.open_arg(app, &self.key.clone(), self.arg.clone());
                    } else {
                        self.error = "Unable to clear extension data.".into();
                    }
                }
            }
            return;
        }
        if let Some((text, _)) = &self.confirmation {
            ui.label(text);
            match confirmation::buttons(ui) {
                Some(true) => {
                    if let Some((_, msg)) = self.confirmation.take() {
                        self.submit(ui.ctx(), msg)
                    }
                }
                Some(false) => self.confirmation = None,
                None => {}
            }
            return;
        }
        if !self.busy && (menu::toggle(ui) || ui.button("Actions…").clicked()) {
            self.menu = if self.menu.is_some() {
                None
            } else {
                Some(menu::Menu::default())
            };
        }
        if let Some(menu) = &mut self.menu {
            if let Some(choice) = menu.show(
                ui,
                &self.view,
                &self.selected,
                &self.query,
                matches!(self.permission, Some((_, true))),
            ) {
                self.menu = None;
                match choice {
                    menu::Choice::Run(prompt, msg) if prompt.is_empty() => {
                        self.submit(ui.ctx(), msg)
                    }
                    menu::Choice::Run(prompt, msg) => self.confirmation = Some((prompt, msg)),
                    menu::Choice::Close => {}
                    menu::Choice::Reload => self.open_arg(app, &self.key.clone(), self.arg.clone()),
                    menu::Choice::Reset => self.reset_pending = true,
                }
            }
            return;
        }
        if self.view["metadata"]["clipboard_input"] == true {
            let share=ui.collapsing("Provide clipboard input",|ui|{
                ui.label("Only text you enter here is supplied to this plugin. Avoid sharing sensitive information.");
                ui.add(egui::TextEdit::multiline(&mut self.clipboard).char_limit(4096).desired_rows(2));
                ui.button("Share text and restart session").clicked()
            }).body_returned.unwrap_or(false);
            if share {
                let text = std::mem::take(&mut self.clipboard);
                self.start(app, &self.key.clone(), self.arg.clone(), Some(text), false);
                return;
            }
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
                self.submit(ui.ctx(), msg);
                return;
            }
        }
        let meta = &self.view["metadata"];
        if self.view["view"] == "widget" && !field(meta, "command").is_empty() {
            let id = format!(
                "ext:{}/{}",
                field(&self.view, "slug"),
                field(meta, "command")
            );
            if ui.button(format!("Open {id}")).clicked() {
                self.open_arg(app, &id, field(meta, "arg").to_owned());
                return;
            }
        }
        let host = field(meta, "filter") == "host";
        let mut next = None;
        let search_id = ui.make_persistent_id("plugin-query");
        let kind = field(&self.view, "view");
        let key = if matches!(kind, "list" | "grid" | "inline" | "detail") {
            navigation::key(ui, search_id, kind == "grid")
        } else {
            None
        };
        let mut enter = key == Some(egui::Key::Enter);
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
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id(search_id)
                        .char_limit(4096)
                        .hint_text(field(meta, "placeholder")),
                );
                if !host && (ui.button("Search").clicked() || enter) {
                    next = Some(Message::Query(self.query.clone()));
                    enter = false;
                }
            });
        }
        let mut close = false;
        let mut action = None;
        egui::ScrollArea::vertical()
            .stick_to_bottom(meta["pin_bottom"] == true)
            .show(ui, |ui| {
                for request in meta["requests"].as_array().into_iter().flatten() {
                    let Some(id) = request["id"].as_u64() else {
                        continue;
                    };
                    let url = field(request, "url");
                    ui.group(|ui| {
                        ui.strong(if request["stream"] == true {
                            "Send this GET request and stream the response to the plugin?"
                        } else {
                            "Send this GET request and share the response with the plugin?"
                        });
                        ui.monospace(url);
                        ui.horizontal(|ui| {
                            if ui.button("Send once").clicked() {
                                next = Some(Message::Request(id, url.into(), true));
                            }
                            if ui.button("Deny").clicked() {
                                next = Some(Message::Request(id, url.into(), false));
                            }
                        });
                    });
                }
                if !self.paste_notice.is_empty() {
                    ui.label(&self.paste_notice);
                }
                for p in self.view["previews"].as_array().into_iter().flatten() {
                    ui.group(|ui| {
                        let kind = field(p, "kind");
                        ui.strong(format!("Preview · {kind}"));
                        let text = field(p, "text");
                        ui.label(text);
                        if kind == "open"
                            && ui.button("Open URL in browser").clicked()
                            && silex::platform::open(text).is_err()
                        {
                            self.error = "Cannot open the link.".into();
                        }
                        if kind == "close" && ui.button("Close session now").clicked() {
                            close = true;
                        }
                        if matches!(kind, "copy" | "paste") && ui.button("Copy text").clicked() {
                            ui.ctx().copy_text(text.into())
                        }
                        if crate::clipboard_os::SUPPORTED
                            && may_paste(p, self.from_root)
                            && let Some(id) = p["request"].as_u64()
                            && ui.button("Copy and paste in 3 seconds").clicked()
                        {
                            match crate::clipboard_os::paste_queued(ui.ctx(), app, text) {
                                Ok(receipt) => {
                                    self.paste_receipt = Some((id, receipt));
                                    self.paste_notice =
                                        "Switch to the target window within 3 seconds".into();
                                }
                                Err(error) => {
                                    self.paste_notice = error;
                                    next = Some(Message::PasteDone(id, false));
                                }
                            }
                        }
                    });
                }
                if self.view["view"] == "detail" {
                    detail::document(ui, meta);
                } else {
                    for key in ["title", "value", "error"] {
                        if let Some(v) = meta[key].as_str().filter(|s| !s.is_empty()) {
                            ui.label(v);
                        }
                    }
                    detail::markdown(ui, field(meta, "detail"));
                    if meta["loading"] == true {
                        ui.spinner();
                    }
                    for pair in meta["attributes"].as_array().into_iter().flatten() {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(field(pair, "label"));
                            ui.label(field(pair, "value"));
                        });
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
                let grid = kind == "grid";
                let columns = if grid {
                    meta["columns"].as_u64().unwrap_or(5).clamp(2, 8) as usize
                } else {
                    1
                };
                let mut moved = false;
                if let Some(key) = key
                    && let Some(pos) = rows.iter().position(|r| field(r, "id") == self.selected)
                    && let Some(index) = navigation::destination(key, pos, rows.len(), columns)
                    && let id = field(rows[index], "id")
                    && !id.is_empty()
                {
                    self.selected = id.into();
                    next = Some(Message::Select(id.into()));
                    moved = true;
                }
                action = actions(ui, meta, "");
                if enter && action.is_none() {
                    let selected = rows
                        .iter()
                        .copied()
                        .find(|r| field(r, "id") == self.selected);
                    action = navigation::primary(meta, selected);
                }
                if rows.is_empty() && meta["loading"] != true {
                    for key in ["empty_title", "empty_message"] {
                        if let Some(text) = meta[key].as_str() {
                            ui.label(text);
                        }
                    }
                }
                if meta["split"] == true && ui.available_width() > 480. {
                    ui.columns(2, |columns| {
                        let mut section = "";
                        for row in &rows {
                            let name = field(row, "section");
                            if section != name && !name.is_empty() {
                                columns[0].strong(name);
                            }
                            section = name;
                            let id = field(row, "id");
                            let response =
                                detail::item(&mut columns[0], row, self.selected == id, false);
                            if moved && self.selected == id {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() && !id.is_empty() {
                                self.selected = id.into();
                                next = Some(Message::Select(id.into()));
                            }
                        }
                        if let Some(row) = rows.iter().find(|row| field(row, "id") == self.selected)
                        {
                            let detail = &mut columns[1];
                            detail::split(detail, row);
                            action = actions(detail, row, &self.selected).or(action.take());
                        }
                    });
                    return;
                }
                let mut last_section = "";
                for chunk in rows.chunks(columns) {
                    let section = field(chunk[0], "section");
                    if !section.is_empty() && section != last_section {
                        ui.strong(section);
                    }
                    last_section = section;
                    ui.columns(columns, |uis| {
                        for (row, ui) in chunk.iter().zip(uis) {
                            let id = field(row, "id");
                            let response = detail::item(ui, row, self.selected == id, grid);
                            if moved && self.selected == id {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() && !id.is_empty() {
                                self.selected = id.into();
                                next = Some(Message::Select(id.into()))
                            }
                        }
                    });
                    if let Some(row) = chunk.iter().find(|row| field(row, "id") == self.selected) {
                        if let Some(detail) = row["detail"].as_str() {
                            detail::markdown(ui, detail);
                        }
                        action = actions(ui, row, &self.selected).or(action.take());
                    }
                }
            });
        if close {
            *self = Self::default();
            return;
        }
        if self.paste_receipt.is_some() {
            return;
        }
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
            self.submit(ui.ctx(), msg)
        } else if let Some(at) = self.wake {
            let delay = at.saturating_duration_since(std::time::Instant::now());
            if delay.is_zero() {
                self.submit(ui.ctx(), Message::Wake)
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
    fn only_complete_manual_paste_requests_offer_forwarding() {
        let mut e = serde_json::json!({"kind":"paste","text":"mock"});
        assert!(!may_paste(&e, false));
        e["complete"] = true.into();
        assert!(may_paste(&e, false));
        assert!(!may_paste(&e, true));
        e["kind"] = "copy".into();
        assert!(!may_paste(&e, false));
    }
    #[test]
    fn host_filter_and_demo() {
        let row = serde_json::json!({"title":"Hello","subtitle":"WORLD","keywords":["alias"]});
        assert!(matches(&row, "world HEL alias"));
        assert!(!matches(&row, "hello bye"));
        let mut panel = PluginPanel::default();
        panel.open(&Launcher::new(Default::default(), true), "ext:test/run");
        assert!(panel.worker.is_none());
    }
}
