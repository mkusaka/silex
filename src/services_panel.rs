//! Desktop views for optional provider requests and local media.
mod chat;
mod dictionary;
mod gallery;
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

const DICTIONARY_INPUT: &str = "dictionary-live-query";
const ACCENT: Color32 = Color32::from_rgb(139, 226, 201);
const AMBER: Color32 = Color32::from_rgb(255, 202, 133);
enum Reply {
    Notice(String),
    Chat(String, String, Option<services::QuickSession>),
    Handoff(Option<services::QuickSession>),
    Models(Vec<String>),
    Word(Entry),
    Library(Vec<Gif>),
    Movie(std::path::PathBuf, Vec<u8>),
    PasteGif(std::path::PathBuf, u64),
    Created(String, Vec<Gif>),
}
struct Task {
    prompt: Option<String>,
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
    selection: bool,
    attachment: chat::context::Attachment,
    chat_focus: bool,
    chat_actions: bool,
    chat_cursor: usize,
    parked: Option<Instant>,
    chat_profile: std::path::PathBuf,
    quick_session: Option<services::QuickSession>,
    confirm_open: bool,
    suspended: Option<Box<ServicesPanel>>,
    dictionary: Option<Entry>,
    navigation: dictionary::Navigation,
    providers: [bool; 3],
    recent: Vec<Entry>,
    tab: usize,
    gifs: Vec<Gif>,
    gallery: gallery::State,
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
            Ok(_) => {
                self.task = Some(Task {
                    prompt: None,
                    cancel,
                    incoming,
                })
            }
            Err(_) => self.notice = "Could not start worker.".into(),
        }
    }
    fn cancel_chat(&mut self) {
        if self.history.is_empty() {
            self.attachment = Default::default();
        }
        if let Some(mut task) = self.task.take()
            && self.query.is_empty()
            && let Some(prompt) = task.prompt.take()
        {
            self.query = prompt;
        }
    }
    fn poll(&mut self) {
        let Some(t) = &self.task else { return };
        let reply = match t.incoming.try_recv() {
            Ok(data) => data,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Worker stopped.".into()),
        };
        if reply.is_err() {
            self.cancel_chat();
        } else {
            self.task = None;
        }
        match reply {
            Err(e) => self.notice = e,
            Ok(Reply::Notice(message)) => self.notice = message,
            Ok(Reply::Handoff(retry)) => {
                self.quick_session = retry;
                if self.quick_session.is_some() {
                    self.notice =
                        "Could not open OpenCode. Check the installed app or terminal and retry."
                            .into();
                } else {
                    self.history.clear();
                    self.attachment = Default::default();
                    self.selection = false;
                    self.notice = "Requested OpenCode launch. Session retained.".into();
                }
                self.chat_focus = false;
            }
            Ok(Reply::Chat(q, a, session)) => {
                self.quick_session = session;
                self.history.push((q, a));
                if self.history.len() > 8 {
                    self.history.remove(0);
                    self.attachment = Default::default();
                }
            }
            Ok(Reply::Models(v)) => self.models = v,
            Ok(Reply::Word(item)) => self.remember(item),
            Ok(Reply::Created(message, items)) => {
                self.notice = message;
                self.gallery.invalidate();
                self.gifs = items;
                self.editing = false;
                self.clip = Default::default();
                self.select(None);
                self.query.clear();
            }
            Ok(Reply::Library(items)) => {
                let selected = self
                    .selected
                    .and_then(|i| self.gifs.get(i))
                    .and_then(|old| items.iter().position(|item| item.path == old.path));
                self.gallery.invalidate();
                self.gifs = items;
                self.select(selected);
            }
            Ok(Reply::PasteGif(path, sequence)) => {
                self.gallery.copied = Some((path, sequence));
            }
            Ok(Reply::Movie(path, data)) => {
                if self
                    .selected
                    .and_then(|i| self.gifs.get(i))
                    .is_none_or(|gif| gif.path != path)
                {
                    return;
                }
                self.movie = Some((data, Instant::now()));
                self.last_frame = None;
            }
        }
    }
    fn remember(&mut self, entry: Entry) {
        self.navigation.index = 0;
        self.editing = false;
        let key = entry.word.to_lowercase();
        self.recent.retain(|e| e.word.to_lowercase() != key);
        self.recent.insert(0, entry.clone());
        self.recent.truncate(16);
        self.dictionary = Some(entry);
    }
    fn select(&mut self, id: Option<usize>) {
        self.selected = id;
        self.texture = None;
        self.movie = None;
        self.last_frame = None;
    }
    /// Link destinations prepare editors, never requests or conversations.
    pub(crate) fn navigation_query(&mut self, app: &Launcher, query: String) {
        if !matches!(app.mode.as_str(), "dictionary" | "ai") {
            return;
        }
        self.initialize(app);
        if app.mode == "ai" {
            self.selection = false;
            self.attachment = Default::default();
            self.history.clear();
            self.query = query;
        } else {
            self.query = query.chars().take(96).collect();
            self.tab = services::dictionary_query(&self.query).0;
            self.recent.clear();
            self.cached_edit();
        }
    }

    fn enter(&mut self, app: &Launcher, ctx: &egui::Context) {
        self.initialize(app);
        if !self.demo {
            match self.mode.as_str() {
                "dictionary" => {
                    ctx.memory_mut(|m| m.request_focus(egui::Id::new(DICTIONARY_INPUT)))
                }
                "gif" => self.scan(ctx, app),
                _ => (),
            }
        }
    }

    fn initialize(&mut self, app: &Launcher) {
        *self = Self {
            mode: app.mode.clone(),
            providers: [true; 3],
            demo: app.demo,
            ..Default::default()
        };
        match self.mode.as_str() {
            "ai" | "ai-model" if !self.demo => {
                self.chat_profile = app.home.clone();
                match Provider::configured(&app.home, &app.options) {
                    Ok(provider) => self.provider = provider,
                    Err(e) => self.notice = e,
                }
            }
            "ai" | "ai-model" => {
                self.provider.model = "local/sample".into();
                self.models = vec!["local/sample".into(), "local/editor".into()];
                if app.options.get("_card").is_some_and(|v| v == "ask-clip") {
                    self.attachment = chat::context::Attachment::sample_clip(crate::deck::SAMPLE);
                    return;
                }
                self.selection = true;
                self.attachment = chat::context::Attachment::demo();
                self.history.push((
                    "Why does this crash when the window closes?".into(),
                    chat::SAMPLE.into(),
                ));
            }
            "dictionary" => {
                self.tab = app
                    .options
                    .get("_dictionary_tab")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0)
                    .min(2) as usize;
                if self.demo {
                    self.query = "ephemeral".into();
                    self.remember(dictionary::sample());
                }
            }
            "gif" if self.demo => {
                let card = app
                    .options
                    .get("_card")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let rows = [
                    ("ship it", "launch deploy celebrate"),
                    ("this is fine", "fire incident calm"),
                    ("cat typing", "work busy keyboard"),
                    ("mind blown", "wow amazed explode"),
                    ("thumbs up", "approve lgtm yes"),
                    ("facepalm", "oops mistake ugh"),
                    ("party parrot", "dance party celebrate"),
                    ("deal with it", "sunglasses cool"),
                    ("slow clap", "applause sarcastic"),
                    ("nodding", "agree yes ok"),
                    ("shrug", "dunno whatever"),
                    ("mic drop", "done finished boom"),
                ];
                let count = match card {
                    "gif-long" => 40,
                    "gif-empty" => 0,
                    _ => rows.len(),
                };
                self.gifs=(0..count).map(|i|{
                    let (stem,tags)=rows[i%rows.len()];
                    let name=if card=="gif-long"&&i%3==0{format!("when the release build finally goes green after three days of flaky tests {i}")}else if i>=rows.len(){format!("{stem} {}",i/rows.len()+1)}else{stem.to_owned()};
                    Gif{name,tags:tags.into(),..Default::default()}
                }).collect();
                self.selected = (!self.gifs.is_empty()).then_some(0);
                self.notice = match card {
                    "gif-empty" => "Your GIF library is empty.",
                    "gif-converting" => "Converting · Reducing size to meet the 2 MiB target…",
                    "gif-failed" => "Conversion failed · FFmpeg unavailable.",
                    _ => "",
                }
                .into();
            }
            _ => (),
        }
    }
    /// Keep only finished OpenCode exchanges in memory, never a pending request,
    /// provider session handle or draft. Root receives the turn count only.
    pub(crate) fn park_for_widget(&mut self, app: &Launcher, now: Instant) -> usize {
        if self.demo
            || app.demo
            || self.mode != "ai"
            || !self.provider.opencode
            || self.history.is_empty()
            || self.task.is_some()
            || self.chat_profile != app.home
        {
            return 0;
        }
        if let Some(at) = self.parked {
            if now.saturating_duration_since(at) >= Duration::from_secs(300) {
                return 0;
            }
        } else {
            self.chat_actions = false;
            self.confirm_open = false;
            self.quick_session = None;
            self.query.clear();
            self.notice.clear();
            self.attachment.discard_draft();
            self.parked = Some(now);
        }
        self.history.len()
    }

    pub(crate) fn resume_widget(&mut self, app: &Launcher) {
        if self.parked.is_some()
            && self.park_for_widget(app, Instant::now()) > 0
            && Provider::configured(&app.home, &app.options)
                .is_ok_and(|provider| provider == self.provider)
        {
            self.parked = None;
            self.chat_focus = false;
        } else {
            *self = Self::default();
        }
    }
    pub fn return_chat(&self, app: &mut Launcher) -> bool {
        self.suspended.is_some() && app.mode == "ai-model" && app.set_mode("ai").is_ok()
    }
    pub fn chat_back(&mut self) -> bool {
        if self.confirm_open {
            self.confirm_open = false;
            self.chat_focus = false;
        } else if self.chat_actions {
            self.chat_actions = false;
            self.chat_focus = false;
        } else if self.attachment.reviewing() {
            self.attachment.discard_draft();
            self.notice.clear();
            self.chat_focus = false;
        } else if self.task.is_some() {
            self.cancel_chat();
            self.notice = "Cancelled".into();
        } else {
            self.attachment.discard_draft();
            return false;
        }
        true
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if self.parked.is_some() {
            // Only the explicit Resume action restores a previous conversation.
            *self = Self::default();
        }
        if self.mode != app.mode || self.demo != app.demo {
            if app.mode == "ai"
                && self.mode == "ai-model"
                && self.demo == app.demo
                && let Some(previous) = self.suspended.take()
            {
                *self = *previous;
                if !self.demo
                    && let Ok(provider) = Provider::configured(&app.home, &app.options)
                {
                    if provider.endpoint != self.provider.endpoint
                        || provider.opencode != self.provider.opencode
                    {
                        self.history.clear();
                        self.attachment = Default::default();
                        self.quick_session = None;
                        self.notice = "Provider changed. Earlier messages were cleared.".into();
                    }
                    self.provider = provider;
                }
                self.chat_focus = false;
            } else if app.mode == "ai-model" && self.mode == "ai" && self.demo == app.demo {
                let mut previous = std::mem::take(self);
                previous.chat_actions = false;
                previous.cancel_chat();
                self.enter(app, ui.ctx());
                self.suspended = Some(Box::new(previous));
            } else {
                self.enter(app, ui.ctx());
            }
        }
        self.poll();
        if self.mode == "gif" && !self.editing {
            self.gallery(ui, app);
            return;
        }
        if self.mode == "dictionary" {
            self.dictionary_keys(ui, app);
        }
        if self.mode == "dictionary" && self.demo {
            self.dictionary_demo(ui, app);
            return;
        }
        if self.mode == "ai" {
            self.chat(ui, app);
            return;
        }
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
        ui.add_enabled_ui(
            self.task.is_none() || self.mode == "dictionary",
            |ui| match self.mode.as_str() {
                "ai-model" => self.settings(ui, app),
                "gif" => self.library(ui, app),
                _ => self.word(ui, app),
            },
        );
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
    pub(crate) fn review_clip(&mut self, app: &Launcher, ctx: &egui::Context, text: String) {
        self.prefill_prompt(app, ctx, "");
        self.chat_focus = false;
        if app.demo {
            self.attachment = chat::context::Attachment::sample_clip(&text);
        } else if let Err(reason) = self.attachment.stage(app, text) {
            self.notice = reason.into();
        }
    }

    pub fn prefill_prompt(&mut self, app: &Launcher, ctx: &egui::Context, prompt: &str) {
        self.enter(app, ctx);
        self.history.clear();
        self.attachment = Default::default();
        self.selection = false;
        self.query = prompt.trim().to_owned();
        self.chat_focus = true;
    }
    pub(crate) fn enter_dictionary_tab(&mut self, app: &Launcher, ctx: &egui::Context, tab: usize) {
        self.enter(app, ctx);
        self.tab = tab;
    }
    pub fn prefill_dictionary(&mut self, app: &Launcher, ctx: &egui::Context, word: &str) {
        self.enter(app, ctx);
        let (tab, term) = services::dictionary_query(word);
        self.tab = tab;
        self.query = term.into();
        self.dictionary = if app.demo {
            dictionary::demo_entry(word)
        } else {
            None
        };
        if !app.demo
            && let Ok(entry) = services::local_dictionary(&app.home, word)
        {
            self.remember(entry);
        }
    }
    fn word(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.horizontal_wrapped(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(egui::Id::new(DICTIONARY_INPUT))
                    .hint_text("Word, syn … or etym …")
                    .char_limit(96),
            );
            if edit.changed() {
                self.cached_edit();
            }
            if let Some(previous) = self.previous_word()
                && ui.button("← Back").on_hover_text(previous).clicked()
            {
                self.dictionary_back();
                return;
            }
            if self.task.is_some() {
                ui.disable();
            }
            if ui.button("Local lookup").clicked() {
                self.local_lookup(app);
            }
            if ui
                .add_enabled(
                    !self.demo && self.providers.contains(&true),
                    egui::Button::new("Look up online"),
                )
                .clicked()
            {
                self.tab = services::dictionary_query(&self.query).0;
                let q = self.query.clone();
                let providers = self.providers;
                self.start(ui.ctx(), move |stop| {
                    services::lookup_with(&q, providers, stop).map(Reply::Word)
                });
            }
        });
        if self.task.is_some() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak("Send to");
            for (flag, name) in
                self.providers
                    .iter_mut()
                    .zip(["Dictionary API", "Datamuse", "Wiktionary"])
            {
                ui.checkbox(flag, name);
            }
        });
        if self.dictionary.is_none() && self.notice.is_empty() && !self.query.trim().is_empty() {
            ui.weak("Press Enter to look up this word locally.");
            let mut picked = None;
            ui.horizontal_wrapped(|ui| {
                for entry in self.recent_suggestions() {
                    if ui.small_button(&entry.word).clicked() {
                        picked = Some(entry.clone());
                    }
                }
            });
            if let Some(entry) = picked {
                self.query = entry.word.clone();
                self.remember(entry);
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Definitions", "Thesaurus", "Etymology"].iter().enumerate() {
                if ui.selectable_value(&mut self.tab, i, *label).clicked() {
                    self.navigation.reset_scroll = true;
                }
            }
            if ui.button("Actions").clicked() {
                self.navigation.open();
            }
        });
        let Some(item) = &self.dictionary else { return };
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new(&item.word).color(ACCENT));
            ui.weak(&item.syllables);
            ui.weak(&item.pronunciation);
            ui.weak(&item.source);
        });
        let mut follow = None;
        let mut body = egui::ScrollArea::vertical().id_salt((&item.word, self.tab));
        if std::mem::take(&mut self.navigation.reset_scroll) {
            body = body.vertical_scroll_offset(0.);
        }
        body.show(ui, |ui| {
            let delta = std::mem::take(&mut self.navigation.scroll);
            if delta != 0. {
                ui.scroll_with_delta(egui::vec2(0., delta));
            }
            if self.tab == 1 {
                let mut i = 0;
                for (name, terms) in [
                    ("Related words", &item.synonyms),
                    ("Antonyms", &item.antonyms),
                ] {
                    ui.label(name);
                    ui.horizontal_wrapped(|ui| {
                        for term in terms {
                            let row = ui.selectable_label(i == self.navigation.index, term);
                            if i == self.navigation.index
                                && std::mem::take(&mut self.navigation.reveal)
                            {
                                row.scroll_to_me(None);
                            }
                            if row.clicked() {
                                self.navigation.index = i;
                                follow = Some(term.clone());
                            }
                            i += 1;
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
                if self.tab == 0 && !item.derivatives.is_empty() {
                    ui.weak(format!("Derivatives · {}", item.derivatives.join(" · ")));
                }
                for line in lines
                    .iter()
                    .chain(item.notes.iter().filter(|_| self.tab == 0))
                {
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
        if let Some(word) = follow {
            self.follow_word(app, word);
        }
    }
    fn scan(&mut self, ctx: &egui::Context, app: &Launcher) {
        let home = app.home.clone();
        self.start(ctx, move |_| services::gifs(&home).map(Reply::Library));
    }
    fn library(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.editing && !self.demo {
            ui.label("Local file, direct HTTPS media link or X post · up to 64 MiB");
            if self.clip.source.contains("://") {
                ui.colored_label(AMBER,"Saving requests this URL. Public X posts use api.fxtwitter.com and video.twimg.com.");
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.clip.source)
                    .hint_text("Absolute file path or HTTPS media link"),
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_stages_a_fresh_unsent_prompt_or_an_idle_dictionary_input() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        app.set_mode("ai").unwrap();
        panel.enter(&app, &ctx);
        let cancel = Cancel::default();
        panel.task = Some(Task {
            prompt: Some("old".into()),
            cancel: cancel.clone(),
            incoming: mpsc::channel().1,
        });
        for (mode, query) in [("ai", "Please review this"), ("dictionary", "syn Harbor")] {
            app.set_mode(mode).unwrap();
            panel.navigation_query(&app, query.into());
            assert!(cancel.load(Ordering::Relaxed));
            assert!(panel.task.is_none() && panel.dictionary.is_none());
            for _ in 0..2 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
                });
                assert_eq!(panel.query, query);
                assert!(panel.history.is_empty() && panel.task.is_none());
                assert!(!panel.selection && !panel.attachment.reviewing());
            }
        }
        assert_eq!(panel.tab, 1);
    }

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
        assert_eq!(panel.gifs.len(), 12);
    }
    #[test]
    fn root_widget_expires_and_rechecks_the_provider_without_requests() {
        let mut app = Launcher::new(Default::default(), false);
        app.options
            .insert("opencode.url".into(), "http://127.0.0.1:4096".into());
        let mut panel = ServicesPanel {
            mode: "ai".into(),
            provider: Provider::configured(&app.home, &app.options).unwrap(),
            history: vec![("private question".into(), "answer".into())],
            query: "draft".into(),
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(panel.park_for_widget(&app, now), 1);
        assert!(panel.query.is_empty());
        panel.resume_widget(&app);
        assert!(panel.parked.is_none() && panel.history.len() == 1 && panel.task.is_none());
        assert_eq!(panel.park_for_widget(&app, now), 1);
        assert_eq!(
            panel.park_for_widget(&app, now + Duration::from_secs(299)),
            1
        );
        assert_eq!(
            panel.park_for_widget(&app, now + Duration::from_secs(300)),
            0
        );
        app.options
            .insert("opencode.url".into(), "http://127.0.0.1:4097".into());
        panel.resume_widget(&app);
        assert!(panel.history.is_empty() && panel.task.is_none());
    }

    #[test]
    fn chat_shortcuts_and_draft_restore() {
        use egui::{Key, Modifiers};
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "ai".into();
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        let frame = |panel: &mut ServicesPanel, app: &mut Launcher, key: Option<Key>| {
            let mut input = egui::RawInput::default();
            if let Some(key) = key {
                input.modifiers = Modifiers::COMMAND;
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
            });
        };
        frame(&mut panel, &mut app, None);
        panel.query = "Pending question".into();
        frame(&mut panel, &mut app, Some(Key::K));
        assert!(panel.chat_back());
        frame(&mut panel, &mut app, Some(Key::M));
        assert_eq!(app.mode, "ai-model");
        frame(&mut panel, &mut app, None);
        assert!(panel.return_chat(&mut app));
        frame(&mut panel, &mut app, None);
        assert_eq!(panel.query, "Pending question");
        frame(&mut panel, &mut app, Some(Key::Enter));
        assert!(panel.notice.is_empty() && panel.task.is_none());
        frame(&mut panel, &mut app, Some(Key::N));
        assert!(panel.query.is_empty() && panel.history.is_empty());
    }
    #[test]
    fn chat_menu_takes_enter_before_the_composer() {
        use egui::{Key, Modifiers};
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "ai".into();
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        let draw = |panel: &mut ServicesPanel, app: &mut Launcher, key: Option<Key>| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Default::default(),
                    egui::vec2(750., 460.),
                )),
                ..Default::default()
            };
            if let Some(key) = key {
                input.modifiers = if matches!(key, Key::K | Key::J) {
                    Modifiers::COMMAND
                } else {
                    Modifiers::NONE
                };
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: input.modifiers,
                });
            }
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
            });
            assert!(output.platform_output.commands.is_empty());
            assert!(panel.task.is_none());
        };
        draw(&mut panel, &mut app, None);
        panel.query = "Unsent draft".into();
        for key in [
            Key::K,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowUp,
            Key::Enter,
        ] {
            draw(&mut panel, &mut app, Some(key));
        }
        assert_eq!(app.mode, "ai-model");
        assert!(!panel.chat_actions && panel.notice.is_empty());
        draw(&mut panel, &mut app, None);
        assert!(panel.return_chat(&mut app));
        draw(&mut panel, &mut app, None);
        assert_eq!(panel.query, "Unsent draft");
        draw(&mut panel, &mut app, Some(Key::J));
        assert!(panel.notice.contains("not launched"));
        draw(&mut panel, &mut app, Some(Key::K));
        assert_eq!(panel.chat_cursor, 0);
        draw(&mut panel, &mut app, Some(Key::Enter));
        assert_eq!(panel.query, "Unsent draft");
        assert!(!panel.chat_actions);
    }

    #[test]
    fn cancellation_disconnects_and_late_results_cannot_be_delivered() {
        let (tx, incoming) = mpsc::sync_channel(1);
        let cancel = Cancel::default();
        let mut panel = ServicesPanel {
            task: Some(Task {
                prompt: None,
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
