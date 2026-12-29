//! Root providers have a separate per-command grant and never receive the
//! interactive panel's optional clipboard, storage or web capabilities.
use super::*;
use std::time::Instant;

#[derive(Default)]
pub struct RootPlugins {
    scanned: bool,
    providers: Vec<Provider>,
    last: String,
    changed: Option<Instant>,
}

struct Provider {
    key: String,
    widget: bool,
    refresh: Instant,
    panel: PluginPanel,
}

impl Provider {
    fn tick(&mut self, ui: &egui::Ui, app: &Launcher, query: &str, now: Instant) {
        let panel = &mut self.panel;
        panel.poll(ui);
        if panel.busy {
            return;
        }
        if self.widget && !panel.view.is_null() && panel.worker.is_some() {
            self.refresh = now
                + Duration::from_secs(panel.view["metadata"]["refresh_s"].as_u64().unwrap_or(60));
            panel.worker = None;
        }
        if !panel.error.is_empty() {
            return;
        }
        if panel.key.is_empty() || (self.widget && now >= self.refresh) {
            panel.start(app, &self.key, String::new(), None, true);
            ui.ctx().request_repaint();
        } else if self.widget {
            ui.ctx()
                .request_repaint_after(self.refresh.saturating_duration_since(now));
        } else if panel.query != query {
            panel.query = query.to_owned();
            panel.submit(ui, Message::Query(query.to_owned()));
        }
    }
}
impl RootPlugins {
    fn scan(&mut self, app: &Launcher) {
        self.scanned = true;
        let mut counts = [0; 2];
        for (key, seconds) in plugin::root_catalog(&app.home) {
            let widget = seconds != 0;
            let i = usize::from(widget);
            if counts[i] >= [8, 3][i] {
                continue;
            }
            let path = key.trim_start_matches("ext:");
            let slug = path.split('/').next().unwrap_or_default();
            if app
                .options
                .get("extensions.disabled")
                .and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|v| v == slug || v == path))
            {
                continue;
            }
            counts[i] += 1;
            self.providers.push(Provider {
                key,
                widget,
                refresh: Instant::now(),
                panel: PluginPanel::default(),
            });
        }
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        panel: &mut PluginPanel,
        query: &mut String,
        regular: usize,
    ) -> bool {
        if app.demo || app.mode != "root" {
            *self = Self::default();
            return false;
        }
        if !self.scanned {
            self.scan(app);
        }
        if self.providers.is_empty() {
            return false;
        }
        let now = Instant::now();
        if self.last != *query {
            self.last = query.clone();
            self.changed = Some(now);
        }
        let empty = query.trim().is_empty();
        if !empty {
            if query.len() > 4096 {
                return false;
            }
            if let Some(delay) = self
                .changed
                .and_then(|at| Duration::from_millis(120).checked_sub(now.duration_since(at)))
            {
                ui.ctx().request_repaint_after(delay);
                return false;
            }
        }
        let mut remaining = 10;
        for provider in self.providers.iter_mut().filter(|p| p.widget == empty) {
            provider.tick(ui, app, query, now);
            let guest = &mut provider.panel;
            if guest.busy || !guest.error.is_empty() {
                continue;
            }
            let meta = &guest.view["metadata"];
            if empty && guest.view["view"] == "widget" {
                let title = field(meta, "title");
                let summary = ["value", "detail", "error"]
                    .map(|k| field(meta, k))
                    .join(" ");
                let cmd = field(meta, "command");
                if !cmd.is_empty()
                    && ui
                        .button(format!("{title}  ·  {}", summary.trim()))
                        .clicked()
                {
                    let key = format!("ext:{}/{}", field(&guest.view, "slug"), cmd);
                    panel.open_arg(app, &key, field(meta, "arg").to_string());
                    let _ = app.set_mode("plugin");
                    return true;
                } else if cmd.is_empty() {
                    ui.label(format!("{title}  ·  {}", summary.trim()));
                }
                continue;
            }
            if empty || guest.view["view"] != "inline" || (regular > 0 && meta["fallback"] == true)
            {
                continue;
            }
            for row in guest.view["items"]
                .as_array()
                .into_iter()
                .flatten()
                .take(remaining.min(5))
            {
                remaining -= 1;
                let mut open = false;
                let mut complete = false;
                let completion = field(row, "completion");
                let id = field(row, "id");
                ui.horizontal(|ui| {
                    open = ui.button(field(row, "title")).clicked();
                    ui.weak(field(row, "subtitle"));
                    if !completion.is_empty() {
                        complete = ui.button("Complete").clicked();
                    }
                });
                if complete {
                    *query = completion.to_owned();
                    return true;
                }
                if open {
                    let selected = id.to_owned();
                    let action = row["actions"]
                        .as_array()
                        .and_then(|a| a.iter().find(|a| a["destructive"] != true))
                        .map(|a| (field(a, "id").to_string(), field(a, "confirm").to_string()));
                    *panel = std::mem::take(guest);
                    panel.selected = selected.clone();
                    if let Some((id, confirm)) = action {
                        let msg = Message::Action(id, selected);
                        if confirm.is_empty() {
                            panel.submit(ui, msg);
                        } else {
                            panel.confirmation = Some((confirm, msg));
                        }
                    }
                    let _ = app.set_mode("plugin");
                    return true;
                }
            }
        }
        false
    }
}
