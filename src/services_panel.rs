//! Desktop views for optional provider requests and local media.
use eframe::egui::{self, Color32, RichText};
use silex::{
    Launcher,
    services::{self, Cancel, Entry, Gif, Provider},
};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

const ACCENT: Color32 = Color32::from_rgb(139, 226, 201);
const AMBER: Color32 = Color32::from_rgb(255, 202, 133);
enum Reply {
    Notice(String),
    Chat(String, String),
    Models(Vec<String>),
    Word(Entry),
    Library(Vec<Gif>),
    Movie(Vec<u8>),
    Created(String, Vec<Gif>),
}
struct Task {
    cancel: Cancel,
    incoming: Receiver<Result<Reply, String>>,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub struct ServicesPanel {
    mode: String,
    demo: bool,
    query: String,
    provider: Provider,
    models: Vec<String>,
    history: Vec<(String, String)>,
    dictionary: Option<Entry>,
    recent: Vec<Entry>,
    tab: usize,
    gifs: Vec<Gif>,
    clip: services::Clip,
    editing: bool,
    selected: Option<usize>,
    movie: Option<(Vec<u8>, Instant)>,
    texture: Option<egui::TextureHandle>,
    last_frame: Option<usize>,
    task: Option<Task>,
    notice: String,
}
impl ServicesPanel {
    fn start(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&Cancel) -> Result<Reply, String> + Send + 'static,
    ) {
        if self.demo || self.task.is_some() {
            return;
        }
        let (tx, incoming) = mpsc::sync_channel(1);
        let cancel = Cancel::default();
        let flag = cancel.clone();
        let ctx = ctx.clone();
        self.notice.clear();
        match std::thread::Builder::new()
            .name("silex-service".into())
            .spawn(move || {
                let _ = tx.send(job(&flag));
                ctx.request_repaint();
            }) {
            Ok(_) => self.task = Some(Task { cancel, incoming }),
            Err(_) => self.notice = "Could not start worker.".into(),
        }
    }
    fn poll(&mut self) {
        let Some(t) = &self.task else { return };
        let reply = match t.incoming.try_recv() {
            Ok(data) => data,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Worker stopped.".into()),
        };
        self.task = None;
        match reply {
            Err(e) => self.notice = e,
            Ok(Reply::Notice(message)) => self.notice = message,
            Ok(Reply::Chat(q, a)) => {
                self.query.clear();
                self.history.push((q, a));
                if self.history.len() > 8 {
                    self.history.remove(0);
                }
            }
            Ok(Reply::Models(v)) => self.models = v,
            Ok(Reply::Word(item)) => self.remember(item),
            Ok(Reply::Created(message, items)) => {
                self.notice = message;
                self.gifs = items;
                self.editing = false;
                self.clip = Default::default();
                self.select(None);
                self.query.clear();
            }
            Ok(Reply::Library(items)) => {
                self.gifs = items;
                self.select(None);
            }
            Ok(Reply::Movie(data)) => {
                self.movie = Some((data, Instant::now()));
                self.last_frame = None;
            }
        }
    }
    fn remember(&mut self, entry: Entry) {
        self.recent.retain(|e| e.word != entry.word);
        self.recent.insert(0, entry.clone());
        self.recent.truncate(10);
        self.dictionary = Some(entry);
    }
    fn select(&mut self, id: Option<usize>) {
        self.selected = id;
        self.texture = None;
        self.movie = None;
        self.last_frame = None;
    }
    fn enter(&mut self, app: &Launcher, ctx: &egui::Context) {
        *self = Self {
            mode: app.mode.clone(),
            demo: app.demo,
            ..Default::default()
        };
        match self.mode.as_str() {
            "ai" | "ai-model" if !self.demo => {
                match Provider::configured(&app.home, &app.options) {
                    Ok(provider) => self.provider = provider,
                    Err(e) => self.notice = e,
                }
            }
            "ai" | "ai-model" => {
                self.provider.model = "local/sample".into();
                self.models = vec!["local/sample".into(), "local/editor".into()];
                self.history.push((
                    "How can I keep a note handy?".into(),
                    "Save a snippet, then search by keyword whenever you need it.".into(),
                ));
            }
            "dictionary" if self.demo => {
                self.query = "brisk".into();
                self.remember(Entry {
                    word: "brisk".into(),
                    pronunciation: "/brɪsk/".into(),
                    definitions: vec![
                        "adjective  Quick and energetic. — Take a brisk walk.".into(),
                        "adjective  Cool and refreshing. — A brisk breeze.".into(),
                    ],
                    synonyms: vec!["lively".into(), "energetic".into(), "quick".into()],
                    antonyms: vec!["sluggish".into()],
                    etymology: vec!["Compare the French word brusque.".into()],
                });
            }
            "gif" if self.demo => {
                self.gifs = [
                    ("all done", "success finished"),
                    ("ship it", "launch deploy"),
                    ("waiting for coffee", "morning break"),
                ]
                .into_iter()
                .map(|(name, tags)| Gif {
                    name: name.into(),
                    tags: tags.into(),
                    ..Default::default()
                })
                .collect();
                self.selected = Some(1);
            }
            "gif" => self.scan(ctx, app),
            _ => (),
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if self.mode != app.mode || self.demo != app.demo {
            self.enter(app, ui.ctx());
        }
        self.poll();
        ui.horizontal_wrapped(|ui| {
            ui.heading(match self.mode.as_str() {
                "ai" => "Ask AI",
                "ai-model" => "Set Default AI Command Model",
                "gif" => "GIF",
                _ => "Dictionary & Thesaurus",
            });
            if self.demo {
                ui.weak("Demo · offline samples");
            }
            if self.task.is_some() {
                ui.spinner();
                if ui.button("Cancel").clicked() {
                    self.task = None;
                    self.notice = "Cancelled".into();
                }
            }
        });
        if !self.notice.is_empty() {
            ui.colored_label(AMBER, &self.notice);
        }
        ui.add_space(6.);
        ui.add_enabled_ui(self.task.is_none(), |ui| match self.mode.as_str() {
            "ai" => self.chat(ui, app),
            "ai-model" => self.settings(ui, app),
            "gif" => self.library(ui, app),
            _ => self.word(ui, app),
        });
    }
    fn chat(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select model").clicked() {
                let _ = app.set_mode("ai-model");
            }
            ui.colored_label(
                ACCENT,
                if self.provider.model.is_empty() {
                    if self.provider.opencode {
                        "OpenCode server default"
                    } else {
                        "No model configured"
                    }
                } else {
                    &self.provider.model
                },
            );
            if ui.button("New chat").clicked() {
                self.history.clear();
                self.query.clear();
            }
        });
        ui.weak(format!(
            "Send this message and up to eight recent exchanges to {}",
            self.provider.endpoint
        ));
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height((ui.available_height() - 130.).max(55.))
            .show(ui, |ui| {
                for (q, a) in &self.history {
                    ui.label(RichText::new(q).strong().color(ACCENT));
                    ui.add(egui::Label::new(a).wrap().selectable(true));
                    if ui
                        .add_enabled(!self.demo, egui::Button::new("Copy answer"))
                        .clicked()
                    {
                        ui.ctx().copy_text(a.clone());
                    }
                    ui.separator();
                }
            });
        ui.add(
            egui::TextEdit::multiline(&mut self.query)
                .hint_text("Write a message…")
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .char_limit(16384),
        );
        let ready = !self.demo
            && (self.provider.opencode || !self.provider.model.is_empty())
            && !self.query.trim().is_empty()
            && self.query.len() <= 16384;
        if ui.add_enabled(ready, egui::Button::new("Send")).clicked() {
            let (p, h, q) = (
                self.provider.clone(),
                self.history.clone(),
                self.query.clone(),
            );
            self.start(ui.ctx(), move |stop| {
                p.ask(&h, &q, stop).map(|a| Reply::Chat(q, a))
            });
        }
    }
    fn settings(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        ui.horizontal(|ui| {
            for (is_oc, label) in [(true, "OpenCode"), (false, "OpenAI-compatible")] {
                if ui
                    .selectable_label(self.provider.opencode == is_oc, label)
                    .clicked()
                    && self.provider.opencode != is_oc
                {
                    self.models.clear();
                    self.provider = if is_oc {
                        Provider {
                            opencode: true,
                            endpoint: "http://127.0.0.1:4096".into(),
                            model: String::new(),
                        }
                    } else {
                        Provider::default()
                    };
                }
            }
        });
        if !self.provider.opencode
            && (app.options.contains_key("opencode.url")
                || app.options.contains_key("opencode.ai_model"))
        {
            ui.colored_label(
                AMBER,
                "Saving this provider resets the OpenCode URL and model.",
            );
        }
        ui.label("Base URL · local HTTP or HTTPS");
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.provider.endpoint)
                    .desired_width(f32::INFINITY)
                    .char_limit(2048),
            )
            .changed()
        {
            self.models.clear();
        }
        ui.weak("Do not enter tokens or passwords. Use a trusted server.");
        ui.add_space(8.);
        ui.label(if self.provider.opencode {
            "Model ID · provider/model#variant or blank for server default"
        } else {
            "Model ID"
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.provider.model)
                .desired_width(f32::INFINITY)
                .hint_text("Choose a model or enter its ID")
                .char_limit(240),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.demo, egui::Button::new("Fetch models"))
                .clicked()
            {
                let provider = self.provider.clone();
                self.start(ui.ctx(), move |stop| {
                    provider.models(stop).map(Reply::Models)
                });
            }
            if ui
                .add_enabled(!self.demo, egui::Button::new("Save and open Ask AI"))
                .clicked()
            {
                match self.provider.save(&app.home) {
                    Ok(()) => {
                        let config = app.home.join("config");
                        if let Ok(map) = silex::settings::registry::overrides(&config) {
                            app.options = map;
                        }
                        let _ = app.set_mode("ai");
                    }
                    Err(e) => self.notice = e,
                }
            }
        });
        if !self.models.is_empty() {
            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Filter models"));
            let filter = self.query.to_lowercase();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for model in &self.models {
                    if model.to_lowercase().contains(&filter)
                        && ui
                            .selectable_label(&self.provider.model == model, model)
                            .clicked()
                    {
                        self.provider.model = model.clone();
                    }
                }
            });
        }
    }
    fn word(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Word, syn … or etym …")
                    .char_limit(96),
            );
            if ui
                .add_enabled(!self.demo, egui::Button::new("Local lookup"))
                .clicked()
            {
                self.tab = services::dictionary_query(&self.query).0;
                match services::local_dictionary(&app.home, &self.query) {
                    Ok(item) => {
                        self.remember(item);
                        self.notice.clear();
                    }
                    Err(e) => self.notice = e,
                }
            }
            if ui
                .add_enabled(!self.demo, egui::Button::new("Look up online"))
                .clicked()
            {
                self.tab = services::dictionary_query(&self.query).0;
                let q = self.query.clone();
                self.start(ui.ctx(), move |stop| {
                    services::lookup(&q, stop).map(Reply::Word)
                });
            }
        });
        ui.weak("Online lookup sends the word to Dictionary API, Datamuse and Wiktionary.");
        ui.horizontal_wrapped(|ui| {
            for item in &self.recent {
                if ui.small_button(&item.word).clicked() {
                    self.query = item.word.clone();
                    self.dictionary = Some(item.clone());
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Definitions", "Thesaurus", "Etymology"].iter().enumerate() {
                ui.selectable_value(&mut self.tab, i, *label);
            }
        });
        let Some(item) = &self.dictionary else { return };
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new(&item.word).color(ACCENT));
            ui.weak(&item.pronunciation);
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.tab == 1 {
                for (name, terms) in [
                    ("Related words", &item.synonyms),
                    ("Antonyms", &item.antonyms),
                ] {
                    ui.label(name);
                    ui.horizontal_wrapped(|ui| {
                        for term in terms {
                            if ui.small_button(term).clicked() {
                                self.query = term.clone();
                            }
                        }
                        if terms.is_empty() {
                            ui.weak("No matches");
                        }
                    });
                }
            } else {
                let lines = if self.tab == 0 {
                    &item.definitions
                } else {
                    &item.etymology
                };
                if lines.is_empty() {
                    ui.weak("No details available for this tab.");
                }
                for line in lines {
                    ui.add(egui::Label::new(line).wrap().selectable(true));
                    if ui
                        .add_enabled(!self.demo, egui::Button::new("Copy"))
                        .clicked()
                    {
                        ui.ctx().copy_text(line.clone());
                    }
                }
            }
        });
    }
    fn scan(&mut self, ctx: &egui::Context, app: &Launcher) {
        let home = app.home.clone();
        self.start(ctx, move |_| services::gifs(&home).map(Reply::Library));
    }
    fn library(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.editing && !self.demo {
            ui.label("Local GIF, MP4, MOV or WebM · up to 64 MiB");
            ui.add(
                egui::TextEdit::singleline(&mut self.clip.source).hint_text("Absolute file path"),
            );
            ui.label("Time range · up to 30 seconds");
            ui.add(egui::TextEdit::singleline(&mut self.clip.range).hint_text("0:02-0:08"));
            ui.add(
                egui::TextEdit::singleline(&mut self.clip.caption)
                    .hint_text("Optional caption")
                    .char_limit(120),
            );
            ui.add(egui::TextEdit::singleline(&mut self.clip.name).hint_text("New GIF name"));
            ui.horizontal(|ui| {
                if ui.button("Save new GIF to library").clicked() {
                    let clip = self.clip.clone();
                    let home = app.home.clone();
                    self.start(ui.ctx(), move |stop| {
                        let message = clip.convert(&home, stop)?;
                        Ok(Reply::Created(message, services::gifs(&home)?))
                    });
                }
                if ui.button("Back").clicked() {
                    self.editing = false
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Filter by name, filename and tags")
                        .char_limit(100),
                )
                .changed()
            {
                self.select(None);
            }
            if ui
                .add_enabled(!self.demo, egui::Button::new("Refresh"))
                .clicked()
            {
                self.scan(ui.ctx(), app);
            }
            if ui
                .add_enabled(!self.demo, egui::Button::new("Create GIF"))
                .clicked()
            {
                self.clip = Default::default();
                self.editing = true;
                self.notice.clear();
            }
        });
        let hits = services::filter(&self.gifs, &self.query);
        ui.weak(format!("{} local GIFs · Preview uses FFmpeg", hits.len()));
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical().show_rows(&mut cols[0], 26., hits.len(), |ui, range| {
                for row in range {
                    let i = hits[row];
                    if ui
                        .selectable_label(self.selected == Some(i), &self.gifs[i].name)
                        .clicked()
                    {
                        self.select(Some(i));
                    }
                }
            });
            let ui = &mut cols[1];
            if let Some(i) = self.selected {
                let gif = self.gifs[i].clone();
                ui.heading(&gif.name);
                ui.weak(&gif.tags);
                if let Some((frames, start)) = &self.movie {
                    let count = frames.len() / services::FRAME;
                    let index = (start.elapsed().as_millis() / 125 % count as u128) as usize;
                    if self.last_frame != Some(index) {
                        let frame = &frames[index * services::FRAME..(index + 1) * services::FRAME];
                        let image = egui::ColorImage::from_rgba_unmultiplied(services::SIZE, frame);
                        if let Some(tex) = &mut self.texture {
                            tex.set(image, Default::default());
                        } else {
                            self.texture = Some(ui.ctx().load_texture(
                                "local-gif",
                                image,
                                Default::default(),
                            ));
                        }
                        self.last_frame = Some(index);
                    }
                    if let Some(tex) = &self.texture {
                        ui.add(egui::Image::new(tex).max_width(ui.available_width()));
                    }
                    if count > 1 {
                        ui.ctx().request_repaint_after(Duration::from_millis(125));
                    }
                }
                ui.add_enabled_ui(!self.demo, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Preview").clicked() {
                            let path = gif.path.clone();
                            self.start(ui.ctx(), move |stop| {
                                services::preview(&path, stop).map(Reply::Movie)
                            });
                        }
                        if ui.button("Trim or caption").clicked() {
                            self.clip = services::Clip {
                                source: gif.path.to_string_lossy().into_owned(),
                                name: format!("{} edit", gif.name),
                                ..Default::default()
                            };
                            self.editing = true;
                        }
                        if ui.button("Copy GIF file").clicked() {
                            let path = gif.path.clone();
                            self.start(ui.ctx(), move |_| {
                                silex::native::copy_file(&path).map(Reply::Notice)
                            });
                        }
                        if ui.button("Copy path").clicked() {
                            ui.ctx().copy_text(gif.path.to_string_lossy().into_owned());
                        }
                        if gif.source.starts_with("https://")
                            && ui.button("Copy source link").clicked()
                        {
                            ui.ctx().copy_text(gif.source);
                        }
                    })
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demos_are_offline_and_do_not_keep_content_across_views() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        for mode in ["ai", "ai-model", "dictionary", "gif"] {
            app.set_mode(mode).unwrap();
            let frame = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert!(!frame.shapes.is_empty());
            panel.start(&ctx, |_| panic!("demo must not dispatch jobs"));
            assert!(panel.task.is_none());
            assert_eq!(panel.history.is_empty(), !mode.starts_with("ai"));
        }
        assert_eq!(panel.gifs.len(), 3);
    }
    #[test]
    fn cancellation_disconnects_and_late_results_cannot_be_delivered() {
        let (tx, incoming) = mpsc::sync_channel(1);
        let cancel = Cancel::default();
        let mut panel = ServicesPanel {
            task: Some(Task {
                cancel: cancel.clone(),
                incoming,
            }),
            ..Default::default()
        };
        panel.poll();
        assert!(panel.task.is_some());
        panel.task = None;
        assert!(cancel.load(Ordering::Relaxed));
        assert!(tx.send(Ok(Reply::Models(vec!["stale".into()]))).is_err());
        panel.poll();
        assert!(panel.models.is_empty());
    }
}
