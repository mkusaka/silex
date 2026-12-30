//! Root providers have a separate per-command grant and never receive the
//! interactive panel's optional clipboard, storage or web capabilities.
use super::*;
use std::time::Instant;

#[derive(Default)]
pub struct RootPlugins {
    scanned: bool,
    keyboard: Keyboard,
    providers: Vec<Provider>,
    last: String,
    changed: Option<Instant>,
}

#[derive(Default)]
struct Keyboard {
    visible: Vec<(String, String)>,
    index: Option<usize>,
    activate: bool,
    complete: bool,
}
impl Keyboard {
    fn navigate(&mut self, up: bool, down: bool, enter: bool, top: bool, empty: bool) -> bool {
        self.activate = false;

        if self.visible.is_empty() {
            self.index = None;
            return false;
        }
        match self.index {
            None if up && top => self.index = Some(self.visible.len() - 1),
            None if empty && (down || enter) => {
                self.index = Some(0);
                self.activate = enter;
            }
            None => return false,
            Some(i) if up => self.index = Some(i.saturating_sub(1)),
            Some(i) if down && i + 1 < self.visible.len() => self.index = Some(i + 1),
            Some(_) if down && !empty => self.index = None,
            Some(_) => self.activate = enter,
        }
        true
    }
}

struct Provider {
    key: String,
    widget: bool,
    action_pending: bool,
    refresh: Instant,
    panel: PluginPanel,
}

/// Poll everyone before partitioning. A newly returned view may change whether
/// the provider is fallback-only, and registration order breaks ties.
fn render_order(providers: &[Provider], query: &str, regular: usize) -> Vec<usize> {
    let widgets = query.trim().is_empty();
    let mut normal = Vec::new();
    let mut fallback = Vec::new();
    for (i, provider) in providers.iter().enumerate() {
        let panel = &provider.panel;
        if provider.widget != widgets
            || (panel.busy && !provider.action_pending)
            || !panel.error.is_empty()
        {
            continue;
        }
        if widgets {
            if panel.view["view"] == "widget" {
                normal.push(i);
            }
        } else if panel.query == query && panel.view["view"] == "inline" {
            if panel.view["metadata"]["fallback"] == true {
                if regular == 0 {
                    fallback.push(i);
                }
            } else {
                normal.push(i);
            }
        }
    }
    normal.extend(fallback);
    normal
}

fn primary(row: &Value) -> Option<(String, Message)> {
    // Inline rows cannot invoke a view-level action or open an empty session.
    navigation::primary(&Value::Null, Some(row))
}

fn widget_label(meta: &Value) -> String {
    let title = field(meta, "title");
    let error = field(meta, "error");
    let value = field(meta, "value");
    let detail = field(meta, "detail");
    let (summary, trail) = if meta["loading"] == true {
        ("Loading…", "")
    } else if !error.is_empty() {
        (error, "")
    } else if !value.is_empty() {
        (value, detail)
    } else {
        (detail, "")
    };
    [title, summary, trail]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ")
}

impl Provider {
    /// Return true only when the isolated worker moves to the review panel.
    fn activate(
        &mut self,
        ctx: &egui::Context,
        review: &mut PluginPanel,
        selected: String,
        confirm: String,
        msg: Message,
    ) -> bool {
        if self.panel.busy || self.action_pending {
            return false;
        }
        self.panel.selected = selected;
        if confirm.is_empty() {
            self.panel.submit(ctx, msg);
            self.action_pending = self.panel.busy;
            false
        } else {
            self.panel.confirmation = Some((confirm, msg));
            *review = std::mem::take(&mut self.panel);
            true
        }
    }

    fn review_result(&mut self, review: &mut PluginPanel) -> bool {
        if self.panel.busy
            || !std::mem::take(&mut self.action_pending)
            || !self.panel.error.is_empty()
        {
            return false;
        }
        let view = &self.panel.view;
        let requests = [&view["previews"], &view["metadata"]["requests"]];
        if requests
            .iter()
            .any(|rows| rows.as_array().is_some_and(|rows| !rows.is_empty()))
        {
            // Keep the original Root grants. Opening a new instance here would
            // rerun init and could give the guest different capabilities.
            *review = std::mem::take(&mut self.panel);
            return true;
        }
        false
    }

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
            panel.submit(ui.ctx(), Message::Query(query.to_owned()));
        }
    }
}
impl RootPlugins {
    pub fn has_rows(&self) -> bool {
        !self.keyboard.visible.is_empty()
    }
    pub fn focused(&self) -> bool {
        self.keyboard.index.is_some()
    }
    pub fn reset_selection(&mut self) {
        self.keyboard = Keyboard::default();
    }
    pub fn navigate(&mut self, up: bool, down: bool, enter: bool, top: bool, empty: bool) -> bool {
        self.keyboard.navigate(up, down, enter, top, empty)
    }
    pub fn activate(&mut self) {
        self.keyboard.activate = true;
    }
    pub fn complete(&mut self) {
        self.keyboard.complete = true;
    }
    fn scan(&mut self, app: &Launcher) {
        self.scanned = true;
        let mut counts = [0; 2];
        for (key, seconds) in plugin::root_catalog(&app.home) {
            let widget = seconds != 0;
            let i = usize::from(widget);
            if counts[i] >= [8, 3][i] {
                continue;
            }
            if app.extension_disabled(&key) {
                continue;
            }
            counts[i] += 1;
            self.providers.push(Provider {
                key,
                widget,
                action_pending: false,
                refresh: Instant::now(),
                panel: PluginPanel::default(),
            });
        }
    }
    fn input_ready(&mut self, ui: &egui::Ui, now: Instant) -> bool {
        let composing = ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        });
        if !ui.is_enabled() || composing || !ui.input(|input| input.focused) {
            self.keyboard.activate = false;
            self.keyboard.complete = false;
            if composing {
                self.changed = Some(now);
            }
            return false;
        }
        true
    }

    fn changed_query(&mut self, query: &str, now: Instant) {
        if self.last == query {
            return;
        }
        self.reset_selection();
        self.last = query.to_owned();
        self.changed = Some(now);
        // Leave the guest alive, but invalidate its last request. This also
        // forces a fresh query after clearing and retyping identical text.
        for provider in self.providers.iter_mut().filter(|p| !p.widget) {
            provider.action_pending = false;
            provider.panel.query.clear();
            provider.panel.view = Value::Null;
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
        if !self.input_ready(ui, now) {
            return false;
        }
        self.changed_query(query, now);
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
        let keys = &mut self.keyboard;
        let requested = keys.index.and_then(|n| keys.visible.get(n)).cloned();
        let activate = std::mem::take(&mut keys.activate);
        let fill = std::mem::take(&mut keys.complete);
        keys.visible.clear();
        keys.index = None;
        let repeated = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        repeat: true,
                        ..
                    }
                )
            })
        });
        let waiting = self.providers.iter().any(|p| p.action_pending);
        for provider in self.providers.iter_mut().filter(|p| p.widget == empty) {
            provider.tick(ui, app, query, now);
            if provider.review_result(panel) {
                let _ = app.set_mode("plugin");
                return true;
            }
        }
        let mut dispatch = None;
        for index in render_order(&self.providers, query, regular) {
            let provider = &mut self.providers[index];
            let guest = &mut provider.panel;
            let meta = &guest.view["metadata"];
            if empty {
                let cmd = field(meta, "command");
                let clicked = ui
                    .horizontal(|ui| {
                        let (slot, _) =
                            ui.allocate_exact_size(egui::vec2(28., 28.), egui::Sense::hover());
                        detail::tile(ui.painter(), slot, meta, ui.visuals().hyperlink_color);
                        if cmd.is_empty() {
                            ui.label(widget_label(meta));
                            false
                        } else {
                            ui.button(widget_label(meta)).clicked()
                        }
                    })
                    .inner;
                if clicked {
                    let key = format!("ext:{}/{}", field(&guest.view, "slug"), cmd);
                    panel.open_arg(app, &key, field(meta, "arg").to_string());
                    let _ = app.set_mode("plugin");
                    return true;
                }
                continue;
            }
            for row in guest.view["items"]
                .as_array()
                .into_iter()
                .flatten()
                .take(remaining.min(5))
            {
                remaining -= 1;

                let completion = field(row, "completion");
                let id = field(row, "id");
                let identity = (provider.key.clone(), id.to_owned());
                let focused = keys.index.is_none() && requested.as_ref() == Some(&identity);
                if focused {
                    keys.index = Some(keys.visible.len());
                }
                keys.visible.push(identity);
                let mut open = focused && activate;
                let mut complete = focused && fill && !completion.is_empty();
                ui.push_id(keys.visible.len(), |ui| {
                    ui.horizontal(|ui| {
                        let button = ui.selectable_label(focused, field(row, "title"));
                        if focused {
                            button.scroll_to_me(None);
                        }
                        open |= button.clicked();
                        ui.weak(field(row, "subtitle"));
                        if !completion.is_empty() {
                            complete |= ui.button("Complete").clicked();
                        }
                    })
                });
                if complete {
                    *query = completion.to_owned();
                    return true;
                }
                if open
                    && !repeated
                    && !waiting
                    && let Some((confirm, msg)) = primary(row)
                {
                    dispatch = Some((index, keys.visible.len() - 1, id.to_owned(), confirm, msg));
                }
            }
        }
        if let Some((index, position, selected, confirm, msg)) = dispatch {
            keys.index = Some(position);
            if self.providers[index].activate(ui.ctx(), panel, selected, confirm, msg) {
                let _ = app.set_mode("plugin");
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widget_loading_and_errors_replace_old_values() {
        let mut card = serde_json::json!({"title":"News","value":"Story","detail":"42 pts"});
        assert_eq!(widget_label(&card), "News  ·  Story  ·  42 pts");
        card["error"] = "Offline".into();
        assert_eq!(widget_label(&card), "News  ·  Offline");
        card["loading"] = true.into();
        assert_eq!(widget_label(&card), "News  ·  Loading…");
        let detail_only = serde_json::json!({"title":"News","detail":"Empty"});
        assert_eq!(widget_label(&detail_only), "News  ·  Empty");
    }
    #[test]
    fn crossing_regular_boundary_and_fallback_activation() {
        let mut p = RootPlugins::default();
        p.keyboard.visible = vec![("one".into(), "a".into()), ("two".into(), "a".into())];
        assert!(!p.navigate(true, false, false, false, false));
        assert!(p.navigate(true, false, false, true, false));
        assert_eq!(p.keyboard.index, Some(1));
        assert!(p.navigate(true, false, false, true, false));
        assert_eq!(p.keyboard.index, Some(0));
        for _ in 0..2 {
            assert!(p.navigate(false, true, false, true, false));
        }
        assert!(!p.focused());
        assert!(!p.navigate(false, false, true, true, false));
        assert!(p.navigate(false, false, true, true, true));
        assert!(p.keyboard.activate);
        assert_eq!(p.keyboard.index, Some(0));
        p.reset_selection();
        assert!(!p.navigate(false, false, true, true, true));
    }

    fn provider(query: &str, fallback: bool) -> Provider {
        Provider {
            key: "ext:fixture/query".into(),
            widget: false,
            action_pending: false,
            refresh: Instant::now(),
            panel: PluginPanel {
                query: query.into(),
                view: serde_json::json!({"view":"inline","metadata":{"fallback":fallback},"items":[{"id":"a"}]}),
                ..Default::default()
            },
        }
    }

    #[test]
    fn inline_normal_results_get_the_shared_budget_before_fallbacks() {
        let mut providers = vec![
            provider("q", true),
            provider("q", false),
            provider("older", false),
            provider("q", false),
            provider("q", true),
        ];
        assert_eq!(render_order(&providers, "q", 0), [1, 3, 0, 4]);
        assert_eq!(render_order(&providers, "q", 1), [1, 3]);
        providers[1].panel.busy = true;
        providers[3].panel.error = "Stopped".into();
        assert_eq!(render_order(&providers, "q", 0), [0, 4]);
        assert!(render_order(&providers, "q", 1).is_empty());
    }

    #[test]
    fn clearing_and_retyping_never_reuses_a_prior_inline_view_or_action() {
        let mut root = RootPlugins {
            last: "q".into(),
            providers: vec![provider("q", false)],
            ..Default::default()
        };
        root.keyboard
            .visible
            .push(("ext:fixture/query".into(), "a".into()));
        root.keyboard.index = Some(0);
        root.keyboard.activate = true;
        root.changed_query("   ", Instant::now());
        assert!(root.providers[0].panel.query.is_empty());
        assert!(root.providers[0].panel.view.is_null());
        assert!(!root.has_rows() && !root.focused() && !root.keyboard.activate);
        root.changed_query("q", Instant::now());
        assert!(render_order(&root.providers, "q", 0).is_empty());
    }

    #[test]
    fn inline_activation_requires_a_safe_action_for_the_selected_item() {
        let mut item =
            serde_json::json!({"id":"a","actions":[{"id":"erase","destructive":true},{"id":""}]});
        assert!(primary(&item).is_none());
        item["actions"][1] = serde_json::json!({"id":"open","confirm":"Open?"});
        assert!(
            matches!(primary(&item),Some((prompt,Message::Action(action,target)))
            if prompt=="Open?" && action=="open" && target=="a")
        );
    }

    #[test]
    fn inline_action_stays_in_root_until_a_preview_requires_review() {
        let ctx = egui::Context::default();
        let mut p = provider("q", false);
        p.panel.from_root = true;
        let (input, events) = mpsc::sync_channel(1);
        let (replies, output) = mpsc::sync_channel(1);
        let (_, grant) = mpsc::sync_channel(2);
        p.panel.worker = Some(Worker {
            input,
            output,
            grant,
            stop: Default::default(),
        });
        let mut review = PluginPanel::default();
        let action = || Message::Action("next".into(), "a".into());
        for preview in [false, true] {
            assert!(!p.activate(&ctx, &mut review, "a".into(), String::new(), action()));
            assert!(
                matches!(events.try_recv(),Ok(Message::Action(id,target)) if id=="next" && target=="a")
            );
            assert!(p.action_pending && p.panel.busy);
            assert_eq!(render_order(std::slice::from_ref(&p), "q", 0), [0]);
            assert!(!p.activate(&ctx, &mut review, "a".into(), String::new(), action()));
            assert!(events.try_recv().is_err());
            assert!(!p.review_result(&mut review));
            let mut view =
                serde_json::json!({"view":"inline","items":[{"id":"a","title":"Updated"}]});
            if preview {
                view["previews"] = serde_json::json!([{"kind":"copy","text":"fixture"}]);
            }
            replies.send(Ok(view)).unwrap();
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| p.panel.poll(ui));
            });
            assert_eq!(p.review_result(&mut review), preview);
            assert!(!p.action_pending);
            if !preview {
                assert_eq!(p.panel.view["items"][0]["title"], "Updated");
                assert_eq!(p.panel.selected, "a");
                assert!(review.worker.is_none());
            }
        }
        assert!(review.from_root && review.worker.is_some() && p.panel.worker.is_none());
        assert_eq!(review.view["previews"][0]["kind"], "copy");
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn custom_confirmation_precedes_inline_dispatch_and_query_edits_cancel_late_reviews() {
        let ctx = egui::Context::default();
        let mut review = PluginPanel::default();
        let mut p = provider("q", false);
        p.panel.from_root = true;
        assert!(p.activate(
            &ctx,
            &mut review,
            "a".into(),
            "Proceed?".into(),
            Message::Action("open".into(), "a".into())
        ));
        assert!(review.from_root && !review.busy);
        assert!(
            matches!(review.confirmation, Some((prompt,Message::Action(_,target))) if prompt=="Proceed?" && target=="a")
        );
        let mut root = RootPlugins {
            last: "q".into(),
            providers: vec![provider("q", false)],
            ..Default::default()
        };
        root.providers[0].action_pending = true;
        root.changed_query("another", Instant::now());
        let p = &mut root.providers[0];
        p.panel.view = serde_json::json!({"previews":[{"kind":"copy","text":"old"}]});
        assert!(!p.review_result(&mut PluginPanel::default()));
    }

    #[test]
    fn preedit_and_unfocused_frames_never_replay_inline_activation() {
        for (focused, composing) in [(true, true), (false, false)] {
            let ctx = egui::Context::default();
            let mut root = RootPlugins::default();
            root.activate();
            root.complete();
            let _ = ctx.run(
                egui::RawInput {
                    focused,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.data_mut(|d| {
                            d.insert_temp(egui::Id::new("silex-ime-preedit"), composing)
                        });
                        assert!(!root.input_ready(ui, Instant::now()));
                        assert!(!root.keyboard.activate && !root.keyboard.complete);
                    });
                },
            );
        }
    }
}
