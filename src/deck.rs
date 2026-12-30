//! Explicit clipboard history actions. The UI never monitors the OS clipboard.
mod actions;
pub(crate) mod media;
mod navigation;
mod queue;
mod session;
mod transforms;
use eframe::egui::{self, Color32};
use silex::{
    Launcher,
    clipboard::{self, Clip, History, Kind},
    link_preview,
};

pub(crate) const SAMPLE: &str = "fn clamp_u64(v: u64, lo: u64, hi: u64) -> u64 {\n    if v < lo { lo } else if v > hi { hi } else { v }\n}";
pub(crate) enum Draft {
    Snippet(String),
    Question(String),
}

#[derive(Default)]
pub struct Deck {
    pub(crate) draft: Option<Draft>,
    media: media::Media,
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
    cursor: usize,
    scroll_actions: bool,
    scroll: bool,
    preview: bool,
    awaiting_paste: bool,
    prepared: Option<Result<String, String>>,
    notice: String,
}

fn samples(now: i64) -> History {
    let mut history = History::default();
    let mut add = |age: i64,
                   kind: Kind,
                   text: &str,
                   app: &str,
                   card: Option<(link_preview::Kind, &str, &str)>| {
        let mut entry = Clip::text(text.into(), now - age);
        entry.kind = kind;
        entry.app = app.into();
        if let Some((kind, site, title)) = card {
            entry.link = link_preview::Card {
                kind,
                site: site.into(),
                title: title.into(),
                ..Default::default()
            }
            .encode();
        }
        history.items.push(entry)
    };
    add(2, Kind::Code, SAMPLE, "Editor", None);
    add(
        45,
        Kind::Link,
        "https://github.com/anomalyco/switchblade/pull/42",
        "Browser",
        Some((
            link_preview::Kind::Pull,
            "anomalyco/switchblade  ·  PR #42",
            "feat(clipboard): Liquid Glass rich links",
        )),
    );
    add(
        90,
        Kind::Link,
        "https://example.org/demo-post",
        "Browser",
        Some((
            link_preview::Kind::Post,
            "@orbital_lab  ·  Post",
            "First light from the spectrometer",
        )),
    );
    add(
        180,
        Kind::Link,
        "https://example.org/demo-video",
        "Browser",
        Some((
            link_preview::Kind::Video,
            "Design Systems  ·  Video",
            "Designing 120 Hz Liquid Glass",
        )),
    );
    add(
        300,
        Kind::Link,
        "https://developer.apple.com/documentation/metal/mtlrendercommandencoder",
        "Browser",
        Some((
            link_preview::Kind::Article,
            "Apple Developer  ·  developer.apple.com",
            "MTLRenderCommandEncoder",
        )),
    );
    add(
        480,
        Kind::Code,
        "{\n  \"name\": \"switchblade\",\n  \"target\": \"arm64-apple-darwin\",\n  \"strict\": true\n}",
        "Editor",
        None,
    );
    add(
        2700,
        Kind::Code,
        "git log --oneline --graph --decorate -n 20",
        "Terminal",
        None,
    );
    add(14400, Kind::Color, "#2E3440", "Design", None);
    add(
        172800,
        Kind::Code,
        "SELECT id, slug, updated_at\nFROM builds\nWHERE status = 'passed'\nORDER BY updated_at DESC\nLIMIT 25;",
        "Editor",
        None,
    );
    history.items[0].html = "<pre>fn clamp_u64</pre>".into();
    history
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
fn color(raw: &str) -> Option<Color32> {
    let digits = raw.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn preview(ui: &mut egui::Ui, clip: &Clip, height: f32, links: &mut Cards, app: &Launcher) {
    let image = clip.kind == Kind::Image;
    let rich = !clip.html.is_empty() || !clip.rtf.is_empty();
    let kind = match clip.kind {
        Kind::Code if rich => "Code · Rich Text",
        Kind::Text if rich => "Rich Text",
        Kind::Text => "Text",
        Kind::Code => "Code",
        Kind::Link => "Link",
        Kind::Image => "Image",
        Kind::Color => "Color",
    };
    let body = if image {
        clip.ocr.as_deref().unwrap_or("Image preview unavailable")
    } else {
        clip.text.as_str()
    };
    let h = (height - 116.).max(50.);
    let width = ui.available_width();
    egui::Frame::new()
        .fill(Color32::from_gray(35))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2((width - 24.).max(60.), h - 24.));
            egui::ScrollArea::vertical()
                .id_salt(("clip-preview", clip.at))
                .max_height(h - 24.)
                .show(ui, |ui| {
                    if clip.kind == Kind::Color
                        && let Some(ink) = color(body)
                    {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 60.),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(rect, 5., ink);
                    }
                    if let Some(card) = links.lookup(clip) {
                        ui.strong(&card.title);
                        ui.weak(if card.subtitle.is_empty() {
                            &card.site
                        } else {
                            &card.subtitle
                        });
                        let meta = [
                            &card.author,
                            &card.badge,
                            &card.stats[0],
                            &card.stats[1],
                            &card.stats[2],
                            &card.date,
                        ]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("   ·   ");
                        if !meta.is_empty() {
                            ui.weak(meta);
                        }
                        if !card.body.is_empty() && card.body != card.title {
                            ui.add(egui::Label::new(&card.body).wrap());
                        }
                        ui.add_space(8.);
                    }
                    let snippet = body.chars().take(8192).collect::<String>();
                    if clip.kind == Kind::Code {
                        let mut job = egui::text::LayoutJob::default();
                        for word in snippet
                            .split_inclusive(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        {
                            let key = word
                                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                            let ink = match key {
                                "fn" | "if" | "else" | "let" | "struct" | "SELECT" | "FROM"
                                | "WHERE" | "LIMIT" => Color32::from_rgb(238, 141, 115),
                                "u64" | "i32" | "usize" | "true" | "false" => {
                                    Color32::from_rgb(139, 191, 228)
                                }
                                _ => Color32::from_gray(221),
                            };
                            job.append(
                                word,
                                0.,
                                egui::TextFormat::simple(egui::FontId::monospace(12.), ink),
                            );
                        }
                        ui.add(egui::Label::new(job).wrap());
                    } else {
                        ui.add(egui::Label::new(&snippet).wrap());
                    }
                    if clip.kind == Kind::Link && !app.demo {
                        ui.add_space(6.);
                        links.controls(ui, clip, online_enabled(app));
                    }
                    if snippet.len() != body.len() {
                        ui.weak("Preview truncated");
                    }
                });
        });
    ui.add_space(12.);
    let details = if image {
        format!("{} × {}", clip.width, clip.height)
    } else {
        format!(
            "{} lines · {} chars",
            body.lines().count(),
            body.chars().count()
        )
    };
    let age = chrono::Utc::now().timestamp().saturating_sub(clip.at);
    let time = if age < 60 {
        "just now".into()
    } else if age < 3600 {
        format!("{}m ago", age / 60)
    } else if age < 86400 {
        format!("{}h ago", age / 3600)
    } else {
        format!("{}d ago", age / 86400)
    };
    for (field, text) in [("Type", kind), ("Size", &details), ("Copied", &time)] {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(field)
                    .size(12.)
                    .color(Color32::from_gray(143)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(text)
                        .size(12.)
                        .color(Color32::from_gray(193)),
                );
            });
        });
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
    pub fn open_queue(&mut self, app: &Launcher) {
        self.load(app);
        self.open_stack(true);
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
        if std::mem::take(&mut self.confirm_clear) {
            return true;
        }
        if self.preview && self.stack.back() {
            return true;
        }
        if std::mem::take(&mut self.actions) {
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
        } else if self.history.items[id].kind != Kind::Image
            || self.history.items[id].png().is_some()
        {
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
        if first {
            self.load(app);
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
        if app.demo {
            ui.add_space(6.);
        }
        let response = ui
            .horizontal(|ui| {
                if app.demo {
                    ui.add_space(39.);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(f32::INFINITY)
                        .font(egui::FontId::proportional(19.))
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
        if first {
            response.request_focus();
        }
        if response.changed() {
            self.actions = false;
            action = None;
            self.filter();
        }
        ui.horizontal(|ui| {
            ui.add_space(11.);
            ui.spacing_mut().item_spacing.x = 6.;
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
                ui.weak(egui::RichText::new(format!("{} items", self.visible.len())).size(12.));
            });
        });
        if self.visible.is_empty() {
            self.actions = false;
            self.links.confirming = None;
            ui.weak("No matching clips");
            if let Some(
                a
                @ (actions::Action::Review | actions::Action::Next | actions::Action::Together(_)),
            ) = action
            {
                self.run(ui.ctx(), app, a);
            }
            return;
        }
        ui.add_space(8.);
        let height = (ui.available_height() - 34.).max(110.);
        let width = ui.available_width() - 11.;
        let reveal = std::mem::take(&mut self.scroll);
        ui.horizontal_top(|ui| {
            ui.set_max_height(height);
            ui.spacing_mut().item_spacing.x = 12.;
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
                                        rect.shrink2(egui::vec2(4., 0.)),
                                        9.,
                                        Color32::from_gray(if selected { 37 } else { 28 }),
                                    );
                                }
                                let metadata = self.links.lookup(item);
                                let (glyph, badge) = match metadata.as_ref().map(|card| card.kind) {
                                    Some(link_preview::Kind::Pull) => ("</>", "PR"),
                                    Some(link_preview::Kind::Post) => ("≡", "Post"),
                                    Some(link_preview::Kind::Video) => ("▶", "Video"),
                                    Some(link_preview::Kind::Issue) => ("#", "Issue"),
                                    Some(link_preview::Kind::Commit) => ("</>", "Commit"),
                                    _ => ("⊕", ""),
                                };
                                let spot = rect.left_center() + egui::vec2(22., 0.);
                                if let Some(ink) = color(&item.text) {
                                    p.rect_filled(
                                        egui::Rect::from_center_size(spot, egui::Vec2::splat(21.)),
                                        4.,
                                        ink,
                                    );
                                } else {
                                    p.circle_filled(spot, 11., Color32::from_gray(59));
                                    let tag = if item.pinned {
                                        "★".to_owned()
                                    } else if let Some(index) =
                                        self.queue.iter().position(|&k| k == id)
                                    {
                                        (index + 1).to_string()
                                    } else {
                                        match item.kind {
                                            Kind::Code => "</>",
                                            Kind::Image => "▣",
                                            Kind::Link => glyph,
                                            Kind::Text => "T",
                                            Kind::Color => "#",
                                        }
                                        .into()
                                    };
                                    p.text(
                                        spot,
                                        egui::Align2::CENTER_CENTER,
                                        tag,
                                        egui::FontId::proportional(11.),
                                        Color32::WHITE,
                                    );
                                }
                                let inset = if badge.is_empty() {
                                    12.
                                } else {
                                    let tag = p.text(
                                        rect.right_center() - egui::vec2(12., 0.),
                                        egui::Align2::RIGHT_CENTER,
                                        badge,
                                        egui::FontId::proportional(11.),
                                        Color32::from_gray(145),
                                    );
                                    rect.right() - tag.left() + 10.
                                };
                                let text_area = egui::Rect::from_min_max(
                                    rect.min + egui::vec2(43., 0.),
                                    rect.max - egui::vec2(inset, 0.),
                                );
                                let painter = ui.painter_at(text_area);
                                let (summary, note) = if let Some(card) = &metadata {
                                    (
                                        card.title.clone(),
                                        if card.subtitle.is_empty() {
                                            card.site.as_str()
                                        } else {
                                            card.subtitle.as_str()
                                        },
                                    )
                                } else if item.kind == Kind::Image {
                                    (format!("Image   {} × {}", item.width, item.height), "")
                                } else {
                                    (
                                        item.text
                                            .chars()
                                            .take(100)
                                            .collect::<String>()
                                            .replace(['\n', '\r', '\t'], " "),
                                        "",
                                    )
                                };
                                let mut pos = text_area.left_center();
                                if !note.is_empty() {
                                    pos.y -= 6.;
                                    painter.text(
                                        text_area.left_center() + egui::vec2(0., 8.),
                                        egui::Align2::LEFT_CENTER,
                                        note,
                                        egui::FontId::proportional(11.),
                                        Color32::from_gray(154),
                                    );
                                }
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    summary,
                                    egui::FontId::proportional(13.5),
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
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 11.).max(60.));
                if let Some(i) = self.selected {
                    preview(ui, &self.history.items[i], height, &mut self.links, app)
                }
            });
        });

        if let Some(a) = self.footer(ui, was_open, app).or(action) {
            self.run(ui.ctx(), app, a);
        }
    }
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
            for needle in [
                "feat(clipboard)",
                "MTLRenderCommandEncoder",
                "#2E3440",
                "PR",
                "Post",
                "Video",
                "Copy",
                "Paste",
                "Actions",
                "Add to deck",
                "3 lines",
            ] {
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(needle) && rect.intersect(s.clip_rect).intersects(t.visual_bounding_rect()))),"Missing visible text {needle}");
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
