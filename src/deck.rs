//! Explicit clipboard history actions. The UI never monitors the OS clipboard.
mod actions;
pub(crate) mod latest;
pub(crate) mod media;
mod navigation;
mod preview;
pub(crate) use preview::relative_time;
mod queue;
mod session;
mod symbol;
mod thumbnails;
mod transforms;
use eframe::egui::{self, Color32};
use silex::{
    Launcher,
    clipboard::{self, Clip, History, Kind},
    link_preview,
};

pub(crate) use silex::clipboard::demo::{SAMPLE, samples};
pub(crate) enum Draft {
    Snippet(String),
    Question(String),
}

enum Destination {
    Search(String),
    Queue,
}

#[derive(Default)]
pub struct Deck {
    deferred_navigation: Option<Destination>,
    sharing: latest::Sharing,
    pub(crate) draft: Option<Draft>,
    media: media::Media,
    thumbnails: thumbnails::Cache,
    search_view: crate::desktop::session::SearchView,
    demo: Option<bool>,
    history: History,
    links: Cards,
    query: String,
    category: usize,
    visible: Vec<usize>,
    viewport: navigation::Viewport,
    confirm_clear: bool,
    queue: Vec<usize>,
    stack: queue::Stack,
    session: session::Session,
    selected: Option<usize>,
    confirm: Option<usize>,
    markdown: bool,
    actions: bool,
    menu: actions::Menu,
    cursor: usize,
    scroll_actions: bool,
    scroll: bool,
    preview: bool,
    awaiting_paste: bool,
    prepared: Option<Result<String, String>>,
    notice: String,
}

fn online_enabled(app: &Launcher) -> bool {
    !app.demo
        && ["clipboard.enabled", "clipboard.link_previews"]
            .iter()
            .all(|key| app.options.get(*key).and_then(serde_json::Value::as_bool) != Some(false))
}
type PreviewResult = Result<link_preview::Card, String>;
#[derive(Default)]
struct Cards {
    confirming: Option<String>,
    pending: Option<(String, std::sync::mpsc::Receiver<PreviewResult>)>,
    entries: std::collections::VecDeque<(String, std::time::Instant, PreviewResult)>,
}
impl Cards {
    fn get(&self, raw: &str) -> Option<&PreviewResult> {
        self.entries.iter().find_map(|(key, at, result)| {
            let ttl = if result.is_ok() { 604800 } else { 3600 };
            (key == raw && at.elapsed().as_secs() < ttl).then_some(result)
        })
    }
    fn lookup(&self, clip: &Clip) -> Option<link_preview::Card> {
        if clip.kind != Kind::Link {
            return None;
        }
        self.get(&clip.text)
            .and_then(|r| r.as_ref().ok())
            .cloned()
            .or_else(|| link_preview::Card::decode(&clip.link))
            .or_else(|| link_preview::local(&clip.text))
    }
    fn poll(&mut self) -> bool {
        let Some((_, rx)) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Preview worker stopped".into()),
        };
        if let Some((key, _)) = self.pending.take() {
            self.entries.retain(|(url, _, _)| url != &key);
            self.entries
                .push_front((key, std::time::Instant::now(), result));
            self.entries.truncate(64);
        }
        true
    }
    fn remove(&mut self, raw: &str) {
        self.entries.retain(|(key, _, _)| key != raw);
        if self.pending.as_ref().is_some_and(|(key, _)| key == raw) {
            self.pending = None
        }
        self.confirming = None;
    }
    fn controls(&mut self, ui: &mut egui::Ui, clip: &Clip, online: bool) {
        let raw = &clip.text;
        if let Some(markdown) = self.lookup(clip).and_then(|c| c.markdown(raw))
            && ui.small_button("Copy Markdown").clicked()
        {
            ui.ctx().copy_text(markdown);
        }
        if !online {
            ui.weak("Online previews disabled");
            return;
        }
        let Some(request) = link_preview::request(raw) else {
            ui.weak("Local preview only");
            return;
        };
        if let Some((url, _)) = &self.pending {
            if url == raw {
                ui.spinner();
                ui.label("Loading public metadata…");
            }
            return;
        }
        if let Some(result) = self.get(raw) {
            if let Err(error) = result {
                ui.weak(error);
            }
            if ui.small_button("Forget preview").clicked() {
                self.remove(raw)
            }
            return;
        }
        if self.confirming.as_deref() != Some(raw) {
            if ui.small_button("Preview online…").clicked() {
                self.confirming = Some(raw.clone())
            }
            return;
        }
        ui.label("Confirm this is public before sending this identifier. No account is used.");
        ui.add(egui::Label::new(request.endpoint()).wrap());
        if ui
            .button(format!("Fetch from {}", request.provider()))
            .clicked()
        {
            self.confirming = None;
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let ctx = ui.ctx().clone();
            self.pending = Some((raw.clone(), rx));
            std::thread::spawn(move || {
                let _ = tx.send(request.fetch());
                ctx.request_repaint()
            });
        }
        if ui.small_button("Cancel").clicked() {
            self.confirming = None
        }
    }
}
impl Deck {
    pub(crate) fn benchmark_history(&mut self, history: History) {
        *self = Self {
            demo: Some(true),
            history,
            ..Default::default()
        };
        self.filter();
    }
    /// Search the stored collection only. Opening a filter never samples the
    /// system clipboard or activates a match.
    pub(crate) fn navigation_query(&mut self, app: &Launcher, query: String) {
        self.navigate(app, Destination::Search(query));
    }

    pub fn restore(&mut self, app: &Launcher, s: &silex::dev_session::Snapshot) {
        self.load(app);
        self.query = s.query.clone();
        self.category = s.filter;
        self.filter();
        self.selected = self
            .visible
            .get(s.selected.min(self.visible.len().saturating_sub(1)))
            .copied();
        self.search_view.restore(s);
    }
    pub fn snapshot(&self, s: &mut silex::dev_session::Snapshot) {
        s.filter = self.category;
        let selected = self
            .visible
            .iter()
            .position(|id| Some(*id) == self.selected)
            .unwrap_or_default();
        self.search_view.capture(s, &self.query, selected);
    }
    /// A retained suggestion can move or expire while the search results are visible.
    pub(crate) fn review_match(&mut self, app: &Launcher, expected: &Clip) -> bool {
        if self.session.same_profile(app) && self.stack.waiting() {
            return false;
        }
        self.navigation_query(app, String::new());
        let Some(i) = self.history.items.iter().position(|clip| clip == expected) else {
            return false;
        };
        self.selected = Some(i);
        self.scroll = true;
        true
    }

    /// Use the same rich-format review and delayed paste as the full view.
    pub(crate) fn transfer_match(&mut self, ctx: &egui::Context, app: &Launcher, copy: bool) {
        if app.mode != "clipboard" || self.selected.is_none() {
            return;
        }
        self.run(
            ctx,
            app,
            if copy || !crate::clipboard_os::SUPPORTED {
                actions::Action::Copy
            } else {
                actions::Action::Paste
            },
        );
    }
    pub fn open_queue(&mut self, app: &Launcher) {
        self.navigate(app, Destination::Queue);
    }

    fn navigate(&mut self, app: &Launcher, destination: Destination) {
        // A paste receipt belongs to the current queue indices. Reconcile it
        // before reloading history or a successful paste would reappear.
        if self.session.same_profile(app) && self.stack.waiting() {
            self.deferred_navigation = Some(destination);
            self.finish_navigation(app);
        } else {
            self.deferred_navigation = None;
            self.enter_destination(app, destination, true);
        }
    }

    fn finish_navigation(&mut self, app: &Launcher) -> bool {
        let Some(destination) = self.deferred_navigation.take() else {
            return true;
        };
        if !self.session.same_profile(app) {
            self.load(app);
        } else if self.awaiting_delivery() {
            self.deferred_navigation = Some(destination);
            return false;
        } else {
            self.enter_destination(app, destination, false);
        }
        true
    }

    fn enter_destination(&mut self, app: &Launcher, destination: Destination, seed_demo: bool) {
        self.load(app);
        match destination {
            Destination::Queue if seed_demo => self.open_stack(true),
            Destination::Queue => self.reopen_stack(true),
            Destination::Search(query) => {
                self.query = query;
                self.selected = None;
                self.filter();
                self.menu.restore_focus = true;
            }
        }
    }

    fn load(&mut self, app: &Launcher) {
        self.leave(app);
        self.demo = Some(app.demo);
        if app.demo {
            self.history = samples(chrono::Utc::now().timestamp());
        } else {
            match clipboard::snapshot(&app.home.join("share")) {
                Ok(h) => self.history = h,
                Err(e) => self.notice = e,
            }
        }
        self.restore_stack(app);
        self.filter();
    }
    pub fn back(&mut self) -> bool {
        if std::mem::take(&mut self.sharing.confirming) {
            return true;
        }
        if std::mem::take(&mut self.confirm_clear) {
            return true;
        }
        if self.preview && self.stack.back() {
            return true;
        }
        if self.back_actions() {
            return true;
        }
        if self.media.import || self.media.index.is_some() {
            self.media = Default::default();
        } else if self.awaiting_paste {
            self.awaiting_paste = false;
        } else if self.confirm.take().is_some() || self.links.confirming.take().is_some() {
            self.notice.clear();
        } else if self.preview {
            self.prepared = None;
            self.close_stack();
        } else if !self.query.is_empty() {
            self.query.clear();
            self.filter();
        } else if self.category != 0 {
            self.category = 0;
            self.filter();
        } else {
            return false;
        }
        true
    }
    fn filter(&mut self) {
        let now = chrono::Local::now();
        self.visible = self.history.search_with_metadata(
            &self.query,
            now.timestamp(),
            i64::from(now.offset().local_minus_utc()),
            |c| self.links.lookup(c).map(|m| m.search_terms()),
        );
        self.visible.retain(|&i| {
            let item = &self.history.items[i];
            match self.category {
                1 => item.pinned,
                2 => item.kind == Kind::Link,
                3 => item.kind == Kind::Code,
                4 => item.kind == Kind::Image,
                _ => true,
            }
        });
        if self.selected.is_none_or(|i| !self.visible.contains(&i)) {
            self.selected = self.visible.first().copied();
        }
        self.confirm = None;
        self.links.confirming = None;
    }
    fn edit(&mut self, app: &Launcher, i: usize, delete: bool) {
        self.confirm = None;
        if !app.demo
            && let Err(e) =
                clipboard::edit_selected(&app.home.join("share"), i, &self.history.items[i], delete)
        {
            self.notice = e;
            return;
        }
        if delete {
            self.thumbnails = Default::default();
            self.prepared = None;
            self.links.remove(&self.history.items[i].text);
            self.history.items.remove(i);
            self.queue.retain(|&n| n != i);
            for n in &mut self.queue {
                if *n > i {
                    *n -= 1;
                }
            }
            self.selected = None;
        } else {
            self.history.items[i].pinned = !self.history.items[i].pinned;
        }
        self.notice.clear();
        self.filter();
    }
    fn clear_unpinned(&mut self, app: &Launcher) {
        if !std::mem::take(&mut self.confirm_clear) {
            return;
        }
        if !app.demo
            && let Err(error) = clipboard::clear_unpinned(&app.home.join("share"), &self.history)
        {
            self.notice = error;
            return;
        }
        let mut kept = 0;
        let mapping: Vec<_> = self
            .history
            .items
            .iter()
            .map(|item| {
                item.pinned.then(|| {
                    kept += 1;
                    kept - 1
                })
            })
            .collect();
        self.queue = self.queue.iter().filter_map(|&i| mapping[i]).collect();
        self.thumbnails = Default::default();
        self.history.items.retain(|item| item.pinned);
        self.links = Cards::default();
        self.prepared = None;
        self.selected = None;
        self.filter();
        self.scroll = true;
        self.notice = "Cleared unpinned clips".into();
    }
    fn toggle(&mut self, id: usize) {
        self.prepared = None;
        if let Some(pos) = self.queue.iter().position(|&n| n == id) {
            self.queue.remove(pos);
        } else if self.history.items[id].kind != Kind::Image || self.history.items[id].has_png() {
            self.queue.push(id);
        }
    }
    fn capture(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.heading("Save one paste");
        ui.label("Paste text now to save it in local history. Avoid private information.");
        ui.weak("A successful save refreshes history and clears the deck.");
        if ui.button("Cancel").clicked() || !ui.input(|i| i.focused) || app.demo {
            self.awaiting_paste = false;
            ui.ctx().request_repaint();
            return;
        }
        let text = ui.input_mut(|i| {
            let index = i
                .events
                .iter()
                .position(|event| matches!(event, egui::Event::Paste(_)))?;
            match i.events.remove(index) {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            }
        });
        if let Some(text) = text {
            self.awaiting_paste = false;
            match clipboard::add_text(&app.home.join("share"), text) {
                Ok(()) => {
                    self.load(app);
                    if self.notice.is_empty() {
                        self.notice = "Saved one paste".into();
                    }
                }
                Err(e) => self.notice = e,
            }
            ui.ctx().request_repaint();
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let first = self.demo != Some(app.demo);
        if !self.finish_navigation(app) {
            ui.weak("Waiting for paste confirmation…");
            return;
        }
        if first {
            self.load(app);
        }
        if self.confirm_latest(ui, app) {
            return;
        }
        if self.confirm_clear {
            let count = self
                .history
                .items
                .iter()
                .filter(|item| !item.pinned)
                .count();
            ui.heading("Clear unpinned clips?");
            ui.label(format!("Remove {count} unpinned clips across all filters, including queued clips. Pinned clips will stay."));
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.confirm_clear = false;
                }
                if ui.button("Clear unpinned clips").clicked() {
                    self.clear_unpinned(app);
                }
            });
            return;
        }
        if self.awaiting_delivery() {
            ui.weak("Waiting for paste confirmation…");
            return;
        }
        if !online_enabled(app) {
            self.links = Cards::default();
        } else if self.links.poll() {
            self.filter();
        }
        if self.media.import {
            if self.media.import(ui, app) {
                self.load(app);
            }
            return;
        }
        if let Some(i) = self.media.index {
            if let Some(item) = self.history.items.get(i) {
                if self.media.inspect(ui, app, i, item) {
                    self.load(app);
                }
            } else {
                self.media = Default::default();
            }
            return;
        }
        if self.awaiting_paste {
            self.capture(ui, app);
            return;
        }
        let mut background = ui.clip_rect();
        // The shared title bar has already painted its Back button.
        background.min.y = ui.cursor().min.y + if app.demo { 40. } else { 0. };
        ui.painter()
            .rect_filled(background, 0., Color32::from_gray(15));
        ui.visuals_mut().weak_text_color = Some(Color32::from_gray(143));
        if !app.demo || self.preview {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Clipboard");
                if ui.selectable_label(!self.preview, "History").clicked() {
                    self.close_stack();
                }
                if ui
                    .selectable_label(self.preview, format!("Paste Deck · {}", self.queue.len()))
                    .clicked()
                    && !self.preview
                {
                    self.open_stack(false);
                }
                if !app.demo {
                    self.latest_button(ui, app);
                    if ui.button("Refresh").clicked() {
                        self.load(app);
                    }
                    if app.options.get("clipboard.enabled") != Some(&serde_json::Value::Bool(false))
                        && ui.button("Save PNG…").clicked()
                    {
                        self.media.import = true;
                    }
                    if ui.button("Save next paste").clicked() {
                        self.awaiting_paste = true;
                        self.confirm = None;
                        self.notice.clear();
                        ui.ctx().request_repaint();
                    }
                }
            });
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if self.preview {
            self.deck(ui, app);
            return;
        }
        let was_open = self.actions;
        let mut action = self.input(ui, app);
        let history_id = egui::Id::new("deck-history-search");
        if !self.actions && std::mem::take(&mut self.menu.restore_focus) {
            ui.memory_mut(|m| m.request_focus(history_id));
        }
        if app.demo {
            ui.add_space(7.);
        }
        let response = ui
            .horizontal(|ui| {
                if app.demo {
                    ui.add_space(39.);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id(history_id)
                        .interactive(!self.actions)
                        .desired_width(f32::INFINITY)
                        .font(egui::FontId::proportional(19.5))
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("Search clipboard…").color(Color32::from_gray(143)),
                        ),
                )
            })
            .inner;
        if app.demo {
            ui.add_space(10.);
        }
        self.search_view.enabled = app.demo;
        self.search_view.edit(&response, &self.query);
        if first && !self.actions {
            response.request_focus();
        }
        if response.changed() {
            self.actions = false;
            action = None;
            self.filter();
        }
        ui.horizontal(|ui| {
            ui.add_space(11.);
            ui.spacing_mut().item_spacing.x = 4.5;
            for (i, title) in ["All", "Pinned", "Links", "Code", "Images"]
                .into_iter()
                .enumerate()
            {
                let selected = self.category == i;
                let label = ui.painter().layout_no_wrap(
                    title.into(),
                    egui::FontId::proportional(12.),
                    Color32::from_gray(if selected { 228 } else { 146 }),
                );
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(label.size().x + 21., 22.),
                    egui::Sense::click(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        selected,
                        title,
                    )
                });
                if selected || response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(
                        rect,
                        11.,
                        Color32::from_gray(if selected { 74 } else { 39 }),
                    );
                }
                ui.painter()
                    .galley(rect.center() - label.size() * 0.5, label, Color32::WHITE);
                if response.clicked() && !self.actions && !selected {
                    self.category = i;
                    self.filter();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(11.);
                let count = self.visible.len();
                ui.weak(
                    egui::RichText::new(if count == 1 {
                        "1 item".into()
                    } else {
                        format!("{count} items")
                    })
                    .size(12.),
                );
            });
        });
        if self.visible.is_empty() {
            if self.queue.is_empty() {
                self.actions = false;
            }
            self.links.confirming = None;
            let (title, message) = if !self.query.is_empty() {
                clipboard::empty_search_hint(&self.query)
            } else if self.category != 0 {
                (
                    "No clips in this filter",
                    "Choose another category or add matching clips.",
                )
            } else if app.options.get("clipboard.enabled") == Some(&serde_json::Value::Bool(false))
            {
                (
                    "Clipboard History is paused",
                    "Enable Clipboard History in Settings to save new clips.",
                )
            } else {
                (
                    "Clipboard is empty",
                    "Use Save next paste or Save PNG to add clips.",
                )
            };
            ui.add_space((ui.available_height() / 2. - 32.).max(0.));
            ui.vertical_centered(|ui| {
                ui.heading(title);
                ui.weak(message);
            });
            if !self.queue.is_empty() {
                ui.add_space((ui.available_height() - 34.).max(0.));
            }
            if let Some(
                a @ (actions::Action::Review
                | actions::Action::Next
                | actions::Action::Together(_)
                | actions::Action::ClearStack),
            ) = self.footer(ui, was_open, app).or(action)
            {
                self.run(ui.ctx(), app, a);
            }
            return;
        }
        ui.add_space(if app.demo { 6. } else { 8. });
        let height = (ui.available_height() - 34.).max(110.);
        let width = ui.available_width() - 11.;
        self.thumbnails.poll(ui.ctx());
        let focused_image = self.selected.and_then(|id| {
            self.thumbnails
                .get(ui.ctx(), id, &self.history.items[id])
                .cloned()
        });
        let reveal = std::mem::take(&mut self.scroll);
        ui.horizontal_top(|ui| {
            ui.set_max_height(height);
            ui.spacing_mut().item_spacing.x = 10.5;
            ui.allocate_ui_with_layout(
                egui::vec2(width * 0.43, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(width * 0.43);
                    let mut scroll = self.search_view.list();
                    if reveal
                        && let Some(index) =
                            self.visible.iter().position(|&i| Some(i) == self.selected)
                    {
                        scroll = scroll
                            .vertical_scroll_offset((index as f32 * 36. - height * 0.5).max(0.));
                    }
                    ui.spacing_mut().item_spacing.y = 0.;
                    let list = scroll
                        .id_salt("history-list")
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show_rows(ui, 36., self.visible.len(), |ui, range| {
                            for i in range {
                                let id = self.visible[i];
                                let item = &self.history.items[id];
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 36.),
                                    egui::Sense::click(),
                                );
                                let p = ui.painter_at(rect);
                                let selected = self.selected == Some(id);
                                if selected || response.hovered() {
                                    p.rect_filled(
                                        egui::Rect::from_min_max(
                                            rect.min + egui::vec2(4., 0.),
                                            rect.max - egui::vec2(1., 0.),
                                        ),
                                        9.,
                                        Color32::from_gray(if selected { 37 } else { 28 }),
                                    );
                                }
                                let metadata = self.links.lookup(item);
                                let (mark, badge) = symbol::identify(
                                    item.kind,
                                    metadata.as_ref().map(|card| card.kind),
                                );
                                let spot = rect.left_center() + egui::vec2(22., 0.);
                                let mut trailing_pin = item.pinned;
                                if let Some(texture) = self.thumbnails.get(ui.ctx(), id, item) {
                                    let size = texture.size_vec2();
                                    p.image(
                                        texture.id(),
                                        egui::Rect::from_center_size(
                                            spot,
                                            size * (23. / size.x.max(size.y)),
                                        ),
                                        egui::Rect::from_min_max(
                                            egui::Pos2::ZERO,
                                            egui::pos2(1., 1.),
                                        ),
                                        Color32::WHITE,
                                    );
                                } else if let Some((ink, _, _)) = preview::swatch(item) {
                                    p.rect_filled(
                                        egui::Rect::from_center_size(spot, egui::Vec2::splat(21.)),
                                        4.,
                                        ink,
                                    );
                                    p.rect_stroke(
                                        egui::Rect::from_center_size(spot, egui::Vec2::splat(21.)),
                                        4.,
                                        egui::Stroke::new(1_f32, Color32::from_white_alpha(60)),
                                        egui::StrokeKind::Middle,
                                    );
                                } else {
                                    p.circle(
                                        spot,
                                        10.5,
                                        Color32::from_gray(if selected { 86 } else { 48 }),
                                        egui::Stroke::new(1_f32, Color32::from_white_alpha(35)),
                                    );
                                    let mark = if item.pinned {
                                        trailing_pin = false;
                                        symbol::Mark::Pin
                                    } else {
                                        mark
                                    };
                                    symbol::paint(&p, spot, mark, selected);
                                }
                                let mut badges = Vec::new();
                                let queue_index = self.queue.iter().position(|&k| k == id);
                                if !badge.is_empty() && queue_index.is_none() {
                                    badges.push(badge.to_owned());
                                }
                                if item.kind == Kind::Image
                                    && item.ocr.as_ref().is_some_and(|text| !text.is_empty())
                                {
                                    badges.push("OCR".into());
                                }
                                if trailing_pin {
                                    badges.push("★".into());
                                }
                                if let Some(index) = queue_index {
                                    badges.push(format!("#{}", index + 1));
                                }
                                let badge = badges.join("  ");
                                let inset = if badge.is_empty() {
                                    8.
                                } else {
                                    let tag = p.text(
                                        rect.right_center() - egui::vec2(8., 0.),
                                        egui::Align2::RIGHT_CENTER,
                                        badge,
                                        egui::FontId::proportional(11.),
                                        Color32::from_gray(145),
                                    );
                                    if metadata.is_some() {
                                        // Rich rows reserve a 46pt tag and a 6pt gap,
                                        // including when a queue number replaces it.
                                        8. + 52.
                                    } else {
                                        rect.right() - tag.left() + 10.
                                    }
                                };
                                let text_area = egui::Rect::from_min_max(
                                    rect.min + egui::vec2(43., 0.),
                                    rect.max - egui::vec2(inset, 0.),
                                );
                                let painter = ui.painter_at(text_area);
                                let (summary, note) = if let Some(card) = &metadata {
                                    (
                                        if card.title.is_empty() {
                                            preview::row_text(&item.text)
                                        } else {
                                            card.title.clone()
                                        },
                                        if card.subtitle.is_empty() {
                                            card.site.as_str()
                                        } else {
                                            card.subtitle.as_str()
                                        },
                                    )
                                } else if item.kind == Kind::Image {
                                    (format!("Image   {} × {}", item.width, item.height), "")
                                } else {
                                    (preview::row_text(&item.text), "")
                                };
                                let mut pos = text_area.left_center();
                                if metadata.is_some() {
                                    pos.y -= 7.;
                                    painter.text(
                                        text_area.left_center() + egui::vec2(0., 8.),
                                        egui::Align2::LEFT_CENTER,
                                        note,
                                        egui::FontId::proportional(11.5),
                                        Color32::from_gray(154),
                                    );
                                }
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    summary,
                                    egui::FontId::proportional(if metadata.is_some() {
                                        13.75
                                    } else {
                                        13.25
                                    }),
                                    Color32::from_gray(229),
                                );
                                job.wrap.max_width = text_area.width().max(1.);
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                let title = painter.layout_job(job);
                                painter.galley(
                                    pos - egui::vec2(0., title.size().y * 0.5),
                                    title,
                                    Color32::WHITE,
                                );
                                if response.clicked() && !self.actions {
                                    self.selected = Some(id);
                                    self.links.confirming = None;
                                    self.confirm = None;
                                    self.notice.clear();
                                    if response.double_clicked() {
                                        action = Some(actions::Action::Paste);
                                    }
                                }
                                if !item.app.is_empty() {
                                    response.on_hover_text(&item.app);
                                }
                            }
                        });
                    self.viewport.update(list.state.offset.y, height);
                    self.search_view.offset(list.state.offset.y);
                },
            );
            ui.scope(|ui| {
                ui.visuals_mut().widgets.noninteractive.bg_stroke.color = Color32::from_gray(29);
                ui.separator();
            });
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 11.).max(60.));
                if let Some(i) = self.selected
                    && preview::show(
                        ui,
                        &self.history.items[i],
                        height,
                        &mut self.links,
                        app,
                        focused_image.as_ref(),
                    )
                    && !self.actions
                {
                    action = Some(actions::Action::Inspect);
                }
            });
        });

        if let Some(a) = self.footer(ui, was_open, app).or(action) {
            self.run(ui.ctx(), app, a);
        }
    }
}

#[test]
fn navigation_filters_local_history_without_pasting_or_clearing_queue() {
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.load(&app);
    assert!(!deck.history.items.is_empty());
    deck.queue.push(0);
    deck.confirm_clear = true;
    deck.actions = true;
    deck.category = 1;
    deck.navigation_query(&app, "unmatched-demo-search-6bc812".into());
    assert_eq!(deck.query, "unmatched-demo-search-6bc812");
    assert_eq!(deck.category, 0);
    assert!(deck.visible.is_empty() && deck.selected.is_none());
    assert_eq!(deck.queue, [0]);
    assert!(!deck.preview && !deck.awaiting_paste && !deck.confirm_clear && !deck.actions);
    assert!(deck.links.pending.is_none() && deck.links.confirming.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_deck_reconciles_changes() {
        let mut deck = Deck::default();
        let app = Launcher::new(std::path::PathBuf::new(), true);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
        });
        assert_eq!(deck.visible.len(), 9);
        deck.toggle(7);
        deck.toggle(0);
        deck.edit(&app, 0, true);
        assert_eq!(deck.queue, [6]);
        assert_eq!(
            deck.history.together(&deck.queue, true).unwrap(),
            "- #2E3440"
        );
        deck.edit(&app, 6, false);
        assert_eq!(deck.visible[0], 6);
        deck.query = "from:browser".into();
        deck.filter();
        assert_eq!(deck.visible, [0, 1, 2, 3]);
    }

    #[test]
    fn local_cards_and_category_filters() {
        let app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.load(&app);
        deck.category = 2;
        deck.filter();
        assert_eq!(deck.visible, [1, 2, 3, 4]);
        let mut link = deck.history.items[1].clone();
        assert!(
            deck.links
                .lookup(&link)
                .unwrap()
                .title
                .contains("clipboard")
        );
        link.link = "LP1:missing".into();
        assert!(link_preview::Card::decode(&link.link).is_none());
        deck.category = 3;
        deck.filter();
        assert_eq!(deck.visible, [0, 5, 6, 8]);
        deck.category = 4;
        deck.filter();
        assert!(deck.selected.is_none());
    }

    #[test]
    fn preview_result_belongs_only_to_requested_link() {
        let mut app = Launcher::new(Default::default(), true);
        assert!(!online_enabled(&app));
        let mut deck = Deck::default();
        deck.load(&app);
        app.demo = false;
        app.options
            .insert("clipboard.link_previews".into(), serde_json::json!(false));
        assert!(!online_enabled(&app));
        let url = deck.history.items[1].text.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        deck.links.pending = Some((url.clone(), rx));
        assert!(!deck.links.poll());
        let mut card = link_preview::local(&url).unwrap();
        card.title = "Synthetic result".into();
        tx.send(Ok(card)).unwrap();
        assert!(deck.links.poll());
        deck.query = "type:link synthetic pull request".into();
        deck.filter();
        assert_eq!(deck.visible, [1]);
        assert!(!deck.history.encode().contains("Synthetic result"));
        deck.links.remove(&url);
        deck.filter();
        assert!(deck.visible.is_empty());
        let (tx, rx) = std::sync::mpsc::channel();
        deck.links.pending = Some((url.clone(), rx));
        deck.links.remove(&url);
        assert!(tx.send(Err("late reply".into())).is_err());
    }
    #[test]
    fn split_view_keeps_rows_and_actions_inside_window() {
        let mut deck = Deck::default();
        let app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(Default::default(), egui::vec2(750., 460.));
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let _ = ui.button("Back");
                        deck.show(ui, &app);
                    });
                },
            );
            let mut expected = vec![
                "feat(clipboard)",
                "MTLRenderCommandEncoder",
                "#2E3440",
                "Post",
                "Video",
                "Clipboard",
                "Actions",
                "3 lines",
            ];
            if deck.queue.is_empty() {
                expected.extend(["Copy", "Paste", "PR"]);
            } else {
                expected.extend(["Paste Next", "Deck", "Stack", "#1"]);
                assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == "PR"
                )));
            }
            let right = |prefix: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text().starts_with(prefix) => {
                            Some(shape.clip_rect.right())
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert!((right("MTLRenderCommandEncoder") - right("feat(clipboard)") - 52.).abs() < 1.);
            assert_eq!(right("feat(clipboard)"), right("First light"));
            assert_eq!(right("feat(clipboard)"), right("Designing 120"));
            if !deck.queue.is_empty() {
                assert_eq!(deck.queue, [1]);
            }
            for needle in expected {
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(needle) && rect.intersect(s.clip_rect).intersects(t.visual_bounding_rect()))),"Missing visible text {needle}");
            }
            if deck.queue.is_empty() {
                deck.toggle(1);
            }
        }
    }

    fn frame(
        ctx: &egui::Context,
        deck: &mut Deck,
        app: &Launcher,
        focused: bool,
        events: Vec<egui::Event>,
    ) {
        let input = egui::RawInput {
            focused,
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, app));
        });
    }

    #[test]
    fn paste_requires_opt_in_and_consumes_one_text_event() {
        let home = std::env::temp_dir().join(format!("silex-deck-{}", std::process::id()));
        std::fs::create_dir(&home).unwrap();
        let app = Launcher::new(home.clone(), false);
        let root = home.join("share");
        let mut deck = Deck::default();
        let ctx = egui::Context::default();
        let paste = |text: &str| egui::Event::Paste(text.into());
        frame(&ctx, &mut deck, &app, true, vec![]);
        frame(&ctx, &mut deck, &app, true, vec![paste("search")]);
        assert_eq!(deck.query, "search");
        assert!(!root.join("clipboard.tsv").exists());
        deck.awaiting_paste = true;
        frame(&ctx, &mut deck, &app, false, vec![paste("focus lost")]);
        assert!(!deck.awaiting_paste);
        assert!(!root.join("clipboard.tsv").exists());
        deck.awaiting_paste = true;
        frame(
            &ctx,
            &mut deck,
            &app,
            true,
            vec![paste("first\n雪"), paste("second")],
        );
        assert!(!deck.awaiting_paste);
        assert_eq!(deck.visible, [0]);
        assert!(deck.query.is_empty());
        frame(&ctx, &mut deck, &app, true, vec![paste("unarmed")]);
        let saved = clipboard::snapshot(&root).unwrap();
        assert_eq!(saved.items.len(), 1);
        assert_eq!(saved.items[0].text, "first\n雪");
        deck.awaiting_paste = true;
        frame(&ctx, &mut deck, &app, true, vec![paste("  ")]);
        assert!(!deck.awaiting_paste);
        assert_eq!(deck.notice, "clipboard input rejected");
        let demo = Launcher::new(home.clone(), true);
        frame(&ctx, &mut deck, &demo, true, vec![]);
        deck.awaiting_paste = true;
        frame(&ctx, &mut deck, &demo, true, vec![paste("demo")]);
        assert_eq!(clipboard::snapshot(&root).unwrap().items, saved.items);
        std::fs::remove_dir_all(home).unwrap();
    }
}
