//! The customizer and empty Root share the same ordered strip and hit targets.
mod picker;
use super::{Color32, Duration, Launcher, Panel, egui};
use egui::{Align2, FontId, Key, Rect, Sense, Stroke, vec2};
use silex::media::{Artwork, NowPlaying, NowPlayingCache, Playback};
use silex::widgets::{Config, cached_price, symbol};
use std::sync::Arc;

#[derive(Clone, Debug)]
struct Card {
    kind: &'static str,
    title: String,
    detail: String,
    button: &'static str,
    timer: Option<serde_json::Value>,
    time: String,
    progress: Option<f32>,
    artwork: Option<Arc<Artwork>>,
    player: Option<String>,
}
fn name(kind: &str) -> &'static str {
    match kind {
        "schedule" => "Next Meeting",
        "weather" => "Live Weather",
        "clipboard" => "Latest Clip",
        "timer" => "Live Timer",
        "now_playing" => "Now Playing",
        "opencode" => "Ask OpenCode",
        _ => "Price",
    }
}
#[derive(Default, Clone)]
pub(super) struct Strip {
    config: Config,
    picker: picker::Picker,
    enabled: bool,
    current: Vec<Card>,
    selected: Option<usize>,
    ticker: String,
    until: f64,
    paused: bool,
    playback_paused: bool,
    meeting: Option<crate::people::upcoming::Meeting>,
    latest: Option<crate::deck::latest::Latest>,
    // None uses configured slots in the demo. Live slots depend on availability.
    active_timer: Option<bool>,
    has_player: Option<bool>,
    media: Option<NowPlayingCache>,
    cover: Option<(Arc<Artwork>, egui::TextureHandle)>,
    turns: usize,
    weather: Option<(String, String)>,
}

/// One to three cards sharing the same bounds for paint and hit testing.
/// A Schedule card with an action takes 446 of the 718 usable points
/// when paired at the reference panel width.
fn card_rect(strip: Rect, n: usize, i: usize, wide_first: bool) -> Rect {
    let gap = 8.;
    let usable = (strip.width() - gap * (n - 1) as f32).max(0.);
    let (left, right) = if n == 2 && wide_first {
        let split = strip.left() + usable * (446. / 718.);
        if i == 0 {
            (strip.left(), split)
        } else {
            (split + gap, strip.right())
        }
    } else {
        let width = usable / n as f32;
        let start = strip.left() + (width + gap) * i as f32;
        let snap = |x: f32| (x * 2.).round() * 0.5;
        (snap(start), snap(start + width))
    };
    Rect::from_min_max(
        egui::pos2(left, strip.top()),
        egui::pos2(right, strip.bottom()),
    )
}

fn reserved_action_width(width: f32) -> f32 {
    let preferred: f32 = if width < 280. { 88. } else { 104. };
    (preferred + 6.).min(width * 0.5)
}

impl Strip {
    pub(super) fn load(app: &Launcher) -> Self {
        let mut strip = Self::default();
        if app.demo {
            if let Some(slugs) = app
                .options
                .get("_widgets")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                strip.config = Config::slugs(slugs);
                strip.enabled = true;
            }
            if app.options.get("_strip").is_some_and(|v| v == true) {
                strip.selected = Some(0);
                strip.enabled = true;
            }
        } else if let Some(cfg) = Config::load(&app.home) {
            strip.config = cfg;
            strip.enabled = true;
        }
        strip
    }
    pub(super) fn save(&mut self, app: &Launcher) -> Result<(), String> {
        if !self.ticker.trim().is_empty() {
            self.config.price = symbol(&self.ticker).ok_or("Invalid stock or crypto symbol")?;
            self.ticker.clear();
            if let Some(slot) = self.config.slots.iter_mut().find(|s| s.0 == "price") {
                slot.1 = true;
            }
        }
        if !app.demo {
            self.config
                .save(&app.home)
                .map_err(|_| "Could not save widget settings")?;
        }
        self.enabled = true;
        self.until = 0.;
        self.selected = None;
        Ok(())
    }
    fn slots(&self, probe_media: bool) -> impl Iterator<Item = &'static str> {
        self.config
            .slots
            .iter()
            .filter_map(move |&(kind, enabled)| {
                let available = match kind {
                    "timer" => self.active_timer.unwrap_or(enabled),
                    "now_playing" => enabled && (probe_media || self.has_player.unwrap_or(true)),
                    _ => enabled,
                };
                available.then_some(kind)
            })
            .take(3)
    }
    fn visible(&self, kind: &str) -> bool {
        self.enabled && self.slots(kind == "now_playing").any(|k| k == kind)
    }
    fn reads_media(&self, app: &Launcher) -> bool {
        !app.demo && self.visible("now_playing")
    }
    fn resolve(&self, app: &Launcher, k: &'static str, timer: Option<&serde_json::Value>) -> Card {
        let mut card = Card {
            kind: k,
            title: name(k).into(),
            detail: String::new(),
            button: "",
            timer: None,
            time: String::new(),
            progress: None,
            artwork: None,
            player: None,
        };
        match k {
            "schedule" => {
                if app.demo {
                    card.title = "In 15m · Ranking & Motion Review".into();
                    card.button = "Join Meet";
                } else if let Some(event) = &self.meeting {
                    card.title = event.title.clone();
                    card.detail = event.badge();
                    card.button = event.button;
                } else {
                    card.title = "Open schedule".into();
                    card.button = "Meetings";
                }
            }
            "weather" => {
                if app.demo {
                    card.title = if app.options.get("_weather_units").is_some_and(|v| v == "c") {
                        "18°C"
                    } else {
                        "64°F"
                    }
                    .into();
                    card.detail = "Partly cloudy · San Francisco".into();
                } else if let Some((title, detail)) = &self.weather {
                    card.title = title.clone();
                    card.detail = detail.clone();
                } else {
                    card.detail = "Set location".into();
                }
            }
            "clipboard" => {
                if !app.demo
                    && let Some(latest) = &self.latest
                {
                    card.title.clone_from(&latest.title);
                    card.time = latest.age();
                    return card;
                }
                card.title = if app.demo {
                    "Quarterly review notes"
                } else {
                    "Clipboard history"
                }
                .into();
                card.detail = if app.demo { "2m ago" } else { "Open to reveal" }.into();
            }
            "opencode" => {
                if self.turns > 0 {
                    card.title = "OpenCode".into();
                    card.detail = format!(
                        "{} turn{}",
                        self.turns,
                        if self.turns == 1 { "" } else { "s" }
                    );
                    card.button = "Resume";
                } else {
                    card.title = "Ask anything".into();
                    card.detail = "OpenCode".into();
                }
            }
            "timer" => {
                if app.demo {
                    card.title = "14:32  ·  Focus".into();
                    card.button = if self.paused { "Resume" } else { "Pause" };
                } else if let Some(item) = timer {
                    let label = item["label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Timer");
                    let duration =
                        silex::timers::duration(item["total_s"].as_i64().unwrap_or_default());
                    card.timer = Some(item.clone());
                    if item["state"] == "done" {
                        card.title = label.into();
                        card.detail = format!("Timer finished · {duration}");
                        card.button = "Dismiss";
                    } else {
                        card.title =
                            format!("{}  ·  {label}", item["clock"].as_str().unwrap_or_default());
                        card.progress = Some(crate::countdown::progress(item));
                        if item["state"] == "paused" {
                            card.detail = "Paused".into();
                            card.button = "Resume";
                        } else {
                            card.time = duration;
                            card.button = "Pause";
                        }
                    }
                } else {
                    card.detail = "Start a timer".into();
                }
            }
            "now_playing" => {
                let now = if app.demo { 0 } else { silex::media::now_s() };
                let track = if app.demo {
                    let mut track = NowPlaying::demo(now);
                    if self.playback_paused {
                        track.playback = Playback::Paused;
                    }
                    Some(track)
                } else {
                    self.media.as_ref().and_then(NowPlayingCache::current)
                };
                if let Some(track) = track
                    && track.playback != Playback::Stopped
                {
                    card.artwork = track.artwork.clone();
                    card.time = track.time_label(now);
                    let progress = track.progress(now);
                    card.progress = (0.0..=1.0).contains(&progress).then_some(progress);
                    let tab = track.is_browser_tab();
                    if !tab {
                        card.player = Some(track.bundle);
                    }
                    card.title = track.title;
                    card.detail = track.artist;
                    if tab {
                        if card.detail.is_empty() {
                            card.detail = track.app;
                        }
                    } else if track.playback == Playback::Paused {
                        card.button = "Play";
                        if !card.detail.is_empty() {
                            card.detail.push_str(" · ");
                        }
                        card.detail.push_str("Paused");
                    } else {
                        card.button = "Pause";
                    }
                } else {
                    card.title.clear();
                }
            }
            _ => {
                card.title = self.config.price.clone();
                card.detail = if app.demo {
                    use silex::online::quotes;
                    let value = quotes::view(app, &card.title, 0);
                    match app.options.get("_card").and_then(|v| v.as_str()) {
                        Some("quote-unavailable") => "Unavailable".into(),
                        Some("quote-loading") => "Fetching price".into(),
                        _ if value["price"].is_number() => {
                            card.time = "Just now".into();
                            if quotes::crypto(&card.title) {
                                value["title"].as_str().unwrap_or("Unavailable").into()
                            } else {
                                let currency = value["currency"].as_str().unwrap_or("USD");
                                format!(
                                    "{} {currency}",
                                    quotes::format_price(&value["price"], currency)
                                )
                            }
                        }
                        _ => "Unavailable".into(),
                    }
                } else {
                    cached_price(&app.home, &self.config.price)
                        .unwrap_or_else(|| "Unavailable".into())
                };
            }
        }
        card
    }
    fn sync(
        &mut self,
        app: &Launcher,
        ctx: &egui::Context,
        forecast: Option<&mut crate::forecast::Forecast>,
    ) {
        self.finish_price();
        let now = ctx.input(|i| i.time);
        if self.until > now {
            return;
        }
        self.until = now + 1.;
        let timer = (!app.demo && self.enabled)
            .then(|| silex::timers::dashboard(&app.home.join("share")))
            .flatten();
        self.active_timer = (!app.demo).then_some(timer.is_some());
        if self.reads_media(app) {
            self.media.get_or_insert_with(Default::default).refresh();
        } else {
            self.media = None;
        }
        // Decide all three slots from the same snapshot, even if the worker
        // finishes between resolving the player and loading the weather.
        let playing = self.resolve(app, "now_playing", None);
        self.has_player = (!app.demo).then_some(!playing.title.is_empty());
        self.weather = None;
        if !app.demo && self.visible("weather") {
            let (prefs, cache) = silex::online::weather_cache::load(&app.home);
            let data = forecast
                .and_then(|f| f.widget_reading(app, ctx, &prefs.city))
                .or(cache.as_ref());
            if let Some(value) = data
                && let Some(t) = value["current"]["temperature"].as_f64()
            {
                let temp = format!(
                    "{t:.0}{}",
                    value["temperature_unit"].as_str().unwrap_or("°")
                );
                let cond = crate::forecast::condition(&value["current"]["weather_code"]);
                let city = value["location"]
                    .as_str()
                    .unwrap_or(&prefs.city)
                    .split(',')
                    .next()
                    .unwrap_or_default();
                let suffix = if value["cached"] == true {
                    " · cached"
                } else {
                    ""
                };
                self.weather = Some((temp, format!("{cond} · {city}{suffix}")));
            }
        }

        let selected_kind = self
            .selected
            .and_then(|i| self.current.get(i))
            .map(|c| c.kind);
        self.current = self
            .slots(false)
            .map(|kind| {
                if kind == "now_playing" {
                    playing.clone()
                } else {
                    self.resolve(app, kind, timer.as_ref())
                }
            })
            .collect();
        self.sync_cover(ctx);
        // A player appearing or disappearing must not redirect Enter to a different card.
        self.selected = match selected_kind {
            Some(kind) => self.current.iter().position(|c| c.kind == kind),
            None => self.selected.filter(|&i| i < self.current.len()),
        };
        if !app.demo && (!self.current.is_empty() || self.media.is_some()) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
    fn sync_cover(&mut self, ctx: &egui::Context) {
        let Some(art) = self.current.iter().find_map(|card| card.artwork.as_ref()) else {
            self.cover = None;
            return;
        };
        if self
            .cover
            .as_ref()
            .is_some_and(|(loaded, _)| Arc::ptr_eq(loaded, art))
        {
            return;
        }
        let [w, h] = [art.width, art.height];
        if !(1..=128).contains(&w) || !(1..=128).contains(&h) || art.rgba.len() != w * h * 4 {
            self.cover = None;
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &art.rgba);
        let texture = ctx.load_texture("now-playing", image, egui::TextureOptions::LINEAR);
        self.cover = Some((art.clone(), texture));
    }

    fn show(&self, ui: &mut egui::Ui, preview: bool) -> Option<(Card, bool)> {
        let n = self.current.len();
        if n == 0 {
            return None;
        }
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        let wide_first = self.current[0].kind == "schedule" && !self.current[0].button.is_empty();
        let mut activate = None;
        let strong = ui.visuals().strong_text_color();
        let quiet = ui.visuals().text_color();
        for (i, card) in self.current.iter().enumerate() {
            let rect = card_rect(strip, n, i, wide_first);
            let button = if card.button.is_empty() {
                0.
            } else {
                reserved_action_width(rect.width())
            };
            let body = rect.with_max_x(rect.right() - button);
            let id = ui.make_persistent_id(("widget", card.kind));
            let r = (!preview).then(|| ui.interact(body, id, Sense::click()));
            let selected = !preview && self.selected == Some(i);
            if selected || r.as_ref().is_some_and(egui::Response::hovered) {
                ui.painter().rect_filled(
                    rect,
                    10.,
                    strong.gamma_multiply(if selected { 0.12 } else { 0.06 }),
                );
            }
            let p = ui.painter().with_clip_rect(body.shrink2(vec2(5., 0.)));
            let left = rect.left_center();
            let tint = match card.kind {
                "weather" => Color32::from_rgb(255, 205, 110),
                "timer" if card.button == "Dismiss" => Color32::from_rgb(112, 196, 142),
                "timer" if card.button == "Resume" => quiet,
                "timer"
                    if card
                        .timer
                        .as_ref()
                        .and_then(|t| t["left_s"].as_i64())
                        .is_some_and(|s| s <= 10) =>
                {
                    Color32::from_rgb(255, 171, 93)
                }
                "opencode" => Color32::from_rgb(152, 216, 193),
                _ => Color32::from_rgb(120, 171, 232),
            };
            let center = left + vec2(20., 0.);
            if card.kind == "now_playing"
                && let Some((_, texture)) = &self.cover
            {
                let size = texture.size_vec2();
                let uv = Rect::from_center_size(
                    egui::pos2(0.5, 0.5),
                    vec2(1., 1.) * size.x.min(size.y) / size,
                );
                let area = Rect::from_center_size(center, vec2(26., 26.));
                p.add(
                    egui::epaint::RectShape::filled(area, 4., Color32::WHITE)
                        .with_texture(texture.id(), uv),
                );
            } else {
                picker::glyph(&p, card.kind, center, 1., tint);
            }
            let stacked = !card.detail.is_empty() && body.width() < 305.;
            let start = left + vec2(38., 0.);
            let title = p.text(
                start - vec2(0., if stacked { 7. } else { 0. }),
                Align2::LEFT_CENTER,
                &card.title,
                FontId::proportional(if stacked { 13. } else { 14. }),
                strong,
            );
            let detail = p.text(
                if stacked {
                    start + vec2(0., 8.)
                } else {
                    title.right_center() + vec2(9., 0.)
                },
                Align2::LEFT_CENTER,
                &card.detail,
                FontId::proportional(if stacked { 11. } else { 12. }),
                quiet,
            );
            if !card.time.is_empty() && title.right().max(detail.right()) + 100. < body.right() {
                p.text(
                    body.right_center() - vec2(8., 0.),
                    Align2::RIGHT_CENTER,
                    &card.time,
                    FontId::proportional(12.),
                    quiet,
                );
            }
            if let Some(fraction) = card.progress {
                let left = start.x;
                let right = body.right() - 8.;
                if left < right {
                    let y = body.bottom() - 1.;
                    p.hline(
                        left..=right,
                        y,
                        Stroke::new(1_f32, quiet.gamma_multiply(0.2)),
                    );
                    p.hline(
                        left..=left + (right - left) * fraction,
                        y,
                        Stroke::new(1_f32, tint),
                    );
                }
            }
            if i + 1 < n {
                ui.painter().vline(
                    rect.right() + 4.,
                    rect.top() + 8. ..=rect.bottom() - 8.,
                    Stroke::new(0.5_f32, quiet.gamma_multiply(0.3)),
                );
            }
            if let Some(r) = r {
                if r.clicked() {
                    activate = Some((card.clone(), false));
                }
                r.on_hover_text(
                    format!("{}  {}  {}", card.title, card.detail, card.time).trim_end(),
                );
            }
            if button > 6. {
                let pill = Rect::from_min_size(
                    egui::pos2(body.right(), rect.top() + 6.),
                    vec2(button - 6., 24.),
                );
                let hit = (!preview).then(|| ui.interact(pill, id.with("button"), Sense::click()));
                ui.painter().rect_filled(
                    pill,
                    6.,
                    strong.gamma_multiply(if hit.as_ref().is_some_and(egui::Response::hovered) {
                        0.20
                    } else {
                        0.09
                    }),
                );
                ui.painter().text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    card.button,
                    FontId::proportional(12.),
                    strong,
                );
                if hit.as_ref().is_some_and(egui::Response::clicked) {
                    activate = Some((card.clone(), true));
                }
            }
        }
        if !preview {
            ui.painter().hline(
                strip.x_range(),
                strip.bottom() + 2.,
                Stroke::new(0.5_f32, quiet.gamma_multiply(0.3)),
            );
        }
        ui.add_space(5.);
        activate
    }
}

impl Panel {
    pub(in crate::desktop) fn widget_focused(&self) -> bool {
        self.studio.strip.selected.is_some()
    }

    pub(crate) fn price_focused(&self) -> bool {
        let strip = &self.studio.strip;
        self.app.mode == "root"
            && self.query.is_empty()
            && strip
                .selected
                .and_then(|i| strip.current.get(i))
                .is_some_and(|card| card.kind == "price")
    }

    pub(crate) fn price_action(&mut self, refresh: bool) {
        if !self.price_focused() {
            return;
        }
        let strip = &mut self.studio.strip;
        if refresh {
            if self.app.demo {
                self.notice = "Demo prices are fixed".into();
                return;
            }
            if !strip.focus_refresh(&self.app) {
                self.notice = "Price refresh unavailable".into();
                return;
            }
        } else {
            strip.edit_price(&self.app);
        }
        strip.selected = None;
        let _ = self.app.set_mode("widgets");
        self.refresh();
    }

    pub(crate) fn follow_root_price(&mut self) {
        if self.app.mode != "root" {
            return;
        }
        let Some(ticker) = silex::online::quotes::symbol(&self.query) else {
            return;
        };
        let mut next = self.studio.strip.clone();
        if !next.enabled {
            // Following a first ticker should not opt into unrelated slots.
            for (_, enabled) in &mut next.config.slots {
                *enabled = false;
            }
        }
        next.ticker.clone_from(&ticker);
        if let Err(error) = next.save(&self.app) {
            self.notice = error;
            return;
        }
        self.notice = if next.visible("price") {
            format!("Following {ticker}")
        } else {
            format!("Following {ticker} · Move Price up in Widgets to show it")
        };
        self.studio.strip = next;
        self.query.clear();
        self.refresh();
    }

    pub(crate) fn sync_latest_clip(&mut self, ctx: &egui::Context) {
        let strip = &mut self.studio.strip;
        let visible = strip.visible("clipboard");
        if self.deck.sync_latest(&self.app, &mut strip.latest, visible) {
            strip.until = 0.;
            for card in &mut strip.current {
                if card.kind == "clipboard" {
                    card.title.clear();
                    card.time.clear();
                }
            }
            ctx.request_repaint();
        }
        if let Some(latest) = &strip.latest {
            ctx.request_repaint_after(latest.remaining());
        }
    }

    pub(crate) fn sync_meeting(&mut self, ctx: &egui::Context) {
        let strip = &mut self.studio.strip;
        let visible = !self.app.demo && strip.visible("schedule");
        if self.people.sync_meeting(&mut strip.meeting, visible) {
            strip.until = 0.;
            // Discard the rendered title even if Root is currently hidden.
            // Preserve a focused card until sync can remap it by kind.
            for card in &mut strip.current {
                if card.kind == "schedule" {
                    card.title.clear();
                    card.detail.clear();
                    card.button = "";
                }
            }
            ctx.request_repaint();
        }
        if let Some(event) = &strip.meeting {
            ctx.request_repaint_after(event.remaining());
        }
    }

    pub(crate) fn release_or_park_chat(&mut self, ctx: &egui::Context) {
        let strip = &mut self.studio.strip;
        let turns = if self.app.mode == "root" && strip.visible("opencode") {
            self.services
                .park_for_widget(&self.app, std::time::Instant::now())
        } else {
            0
        };
        if turns == 0 {
            self.services = Default::default();
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if turns != strip.turns {
            strip.turns = turns;
            strip.until = 0.;
        }
    }

    fn strip_visible(&self) -> bool {
        self.app.mode == "root"
            && self.query.is_empty()
            && !self.actions
            && self.studio.strip.enabled
    }
    pub(in crate::desktop) fn media_cache(&self) -> Option<NowPlayingCache> {
        let strip = &self.studio.strip;
        if strip.reads_media(&self.app) {
            strip.media.clone()
        } else {
            None
        }
    }
    fn widget_action(&mut self, ctx: &egui::Context, card: Card, primary: bool) {
        let strip = &mut self.studio.strip;
        strip.until = 0.;
        let mode = match card.kind {
            "schedule" if primary && !self.app.demo && strip.meeting.is_some() => {
                if let Some(event) = &strip.meeting
                    && !event.remaining().is_zero()
                    && let Some(link) = &event.link
                {
                    if silex::platform::open(link).is_err() {
                        self.notice = "Could not open the meeting link".into();
                    }
                    return;
                }
                "schedule"
            }
            "schedule" if primary => "join-meeting",
            "opencode" => {
                if primary && strip.turns > 0 {
                    self.services.resume_widget(&self.app);
                }
                strip.turns = 0;
                "ai"
            }
            "timer" if primary && !card.button.is_empty() => {
                if self.app.demo {
                    strip.paused = !strip.paused;
                } else if let Some(item) = card.timer {
                    let command = match card.button {
                        "Pause" => "pause",
                        "Resume" => "resume",
                        _ => "remove",
                    };
                    let args = [command.to_owned(), item["id"].to_string()];
                    if silex::timers::interact(&args, &self.app.home.join("share"), &[item])
                        .is_err()
                    {
                        self.notice = "Timer changed. Open Timers to review.".into();
                    } else {
                        crate::countdown::feedback(self.app.demo, command);
                    }
                }
                return;
            }
            "timer" => "timers",
            "now_playing" if card.button.is_empty() => return,
            "now_playing" => {
                if self.app.demo {
                    strip.playback_paused = !strip.playback_paused;
                } else if let Some(player) = card.player {
                    let action = if card.button == "Play" {
                        "play"
                    } else {
                        "pause"
                    };
                    self.queue_media(ctx, action, Some(player));
                }
                return;
            }
            "price" => {
                self.query = format!("${}", strip.config.price);
                strip.selected = None;
                self.refresh();
                return;
            }
            k => k,
        };
        strip.selected = None;
        if self.app.set_mode(mode).is_ok() {
            self.refresh();
        }
    }
    pub(crate) fn root_strip(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.strip_visible() {
            return false;
        }
        let strip = &mut self.studio.strip;
        strip.sync(&self.app, ui.ctx(), Some(&mut self.forecast));
        if let Some((card, action)) = strip.show(ui, false) {
            self.widget_action(ui.ctx(), card, action);
            return true;
        }
        false
    }
    pub(crate) fn strip_input(
        &mut self,
        ctx: &egui::Context,
        up: bool,
        down: bool,
        enter: bool,
    ) -> bool {
        if !self.strip_visible() {
            self.studio.strip.selected = None;
            return false;
        }
        let strip = &mut self.studio.strip;
        let focused = strip.selected.is_some();
        strip.sync(&self.app, ctx, Some(&mut self.forecast));
        if focused && strip.selected.is_none() && enter {
            // Don't activate a search result if the player closed between frames.
            return true;
        }
        if strip.current.is_empty() {
            return false;
        }
        let (mods, home, end, left, right) = ctx.input(|i| {
            (
                i.modifiers,
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
        let top = home || (up && mods.command);
        let bottom = end || (down && mods.command);
        let Some(i) = strip.selected else {
            if (top || up && !mods.alt) && self.selected == 0 {
                strip.selected = Some(0);
                return true;
            }
            if top || bottom {
                self.selected = if bottom {
                    self.rows.len().saturating_sub(1)
                } else {
                    0
                };
                return true;
            }
            return false;
        };
        if strip.current[i].kind == "price"
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::R))
        {
            self.price_action(true);
            return true;
        }
        if enter {
            let card = strip.current[i].clone();
            // The modified schedule shortcut opens the day instead of the meeting.
            let primary = card.kind != "schedule" || !mods.command;
            self.widget_action(ctx, card, primary);
        } else if bottom || down && !mods.alt {
            strip.selected = None;
            self.selected = if bottom {
                self.rows.len().saturating_sub(1)
            } else {
                0
            };
        } else if !mods.command && !mods.alt && !mods.ctrl {
            if left {
                strip.selected = Some(i.saturating_sub(1));
            }
            if right {
                strip.selected = Some((i + 1).min(strip.current.len() - 1));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn demo() -> Panel {
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert(
            "_widgets".into(),
            "weather,price:BTC,timer,clipboard".into(),
        );
        app.options.insert("_strip".into(), true.into());
        Panel::new(app)
    }
    #[test]
    fn preview_and_root_card_bounds_match_the_reference_strip() {
        let strip = Rect::from_min_size(egui::pos2(12., 76.), vec2(726., 36.));
        assert_eq!(card_rect(strip, 1, 0, false), strip);
        assert_eq!(card_rect(strip, 2, 0, true).width(), 446.);
        assert_eq!(card_rect(strip, 2, 1, true).width(), 272.);
        assert_eq!(card_rect(strip, 2, 0, false).width(), 359.);
        for (i, (left, right)) in [(12., 248.5), (256.5, 493.5), (501.5, 738.)]
            .into_iter()
            .enumerate()
        {
            let card = card_rect(strip, 3, i, false);
            assert_eq!((card.left(), card.right()), (left, right));
        }
        assert_eq!(reserved_action_width(280.), 104. + 6.);
        assert_eq!(reserved_action_width(272.), 88. + 6.);
        assert_eq!(reserved_action_width(112.), 56.);
    }

    #[test]
    fn focused_price_edit_prefills_the_symbol_and_demo_refresh_keeps_selection() {
        let mut panel = demo();
        let ctx = egui::Context::default();
        panel.studio.strip.sync(&panel.app, &ctx, None);
        panel.studio.strip.selected = Some(1);
        assert!(panel.price_focused());
        panel.price_action(true);
        assert_eq!(panel.notice, "Demo prices are fixed");
        assert!(panel.price_focused());
        panel.price_action(false);
        assert_eq!(panel.app.mode, "widgets");
        assert_eq!(panel.studio.strip.ticker, "BTC");
        assert!(!panel.price_focused());
    }

    #[test]
    fn first_follow_only_shows_the_requested_quote_and_reuses_demo_values() {
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        let ctx = egui::Context::default();
        for (symbol, value) in [
            ("NVDA", "$141.82 USD"),
            ("AMZN", "$262.47 USD"),
            ("ETH", "$3,640.00 USD"),
        ] {
            panel.query = format!("${symbol}");
            panel.follow_root_price();
            let strip = &mut panel.studio.strip;
            strip.sync(&panel.app, &ctx, None);
            assert_eq!(strip.current.len(), 1);
            assert_eq!(strip.current[0].title, symbol);
            assert_eq!(strip.current[0].detail, value);
            assert_eq!(strip.current[0].time, "Just now");
        }
    }

    #[test]
    fn follow_from_a_quote_only_accepts_cashtags_and_retains_slot_order() {
        let mut panel = demo();
        let before = panel.studio.strip.config.clone();
        panel.query = "NVDA".into();
        panel.follow_root_price();
        assert_eq!(panel.query, "NVDA");
        assert_eq!(panel.studio.strip.config, before);
        panel.query = "$nvda".into();
        panel.follow_root_price();
        assert!(panel.query.is_empty());
        assert_eq!(panel.studio.strip.config.price, "NVDA");
        assert_eq!(panel.studio.strip.config.slots, before.slots);
        assert_eq!(panel.notice, "Following NVDA");
        panel.studio.strip.config = Config::slugs("schedule,clipboard,opencode");
        panel.query = "$BTC".into();
        panel.follow_root_price();
        assert_eq!(panel.studio.strip.config.price, "BTC");
        assert!(panel.notice.contains("Move Price up"));
    }

    #[test]
    fn recent_chat_widget_only_exposes_the_count_in_a_visible_slot() {
        let mut app = Launcher::new(Default::default(), true);
        app.options
            .insert("_widgets".into(), "chat,timer,price:BTC,weather".into());
        let mut strip = Strip::load(&app);
        assert!(strip.visible("opencode"));
        assert!(!strip.visible("weather"));
        strip.turns = 2;
        let card = strip.resolve(&app, "opencode", None);
        assert_eq!(card.title, "OpenCode");
        assert_eq!(card.detail, "2 turns");
        assert_eq!(card.button, "Resume");
        strip.turns = 0;
        assert!(strip.resolve(&app, "opencode", None).button.is_empty());
    }

    #[test]
    fn strip_navigation_limits_visibility_and_opens_views() {
        let mut panel = demo();
        let ctx = egui::Context::default();
        assert!(panel.strip_input(&ctx, false, false, false));
        assert_eq!(panel.studio.strip.current.len(), 3);
        assert_eq!(panel.studio.strip.current[1].title, "BTC");
        assert!(panel.strip_input(&ctx, false, true, false));
        assert!(panel.studio.strip.selected.is_none());
        assert!(panel.strip_input(&ctx, true, false, false));
        assert!(panel.strip_input(&ctx, false, false, true));
        assert_eq!(panel.app.mode, "weather");
        assert!(!panel.strip_visible());
    }
    #[test]
    fn root_strip_boundaries_and_schedule_shortcut() {
        use egui::Modifiers;
        let ctx = egui::Context::default();
        let mut panel = demo();
        panel.studio.strip.selected = None;
        let press = |panel: &mut Panel, key: Key, modifiers: Modifiers| {
            let output = ctx.run(
                egui::RawInput {
                    modifiers,
                    events: [true, false]
                        .map(|pressed| egui::Event::Key {
                            key,
                            modifiers,
                            pressed,
                            physical_key: None,
                            repeat: false,
                        })
                        .into(),
                    ..Default::default()
                },
                |ctx| {
                    assert!(panel.strip_input(
                        ctx,
                        key == Key::ArrowUp,
                        key == Key::ArrowDown,
                        key == Key::Enter
                    ));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        panel.selected = 0;
        press(&mut panel, Key::Home, Modifiers::NONE);
        press(&mut panel, Key::ArrowLeft, Modifiers::NONE);
        press(&mut panel, Key::ArrowRight, Modifiers::ALT);
        assert_eq!(panel.studio.strip.selected, Some(0));
        for _ in 0..4 {
            press(&mut panel, Key::ArrowRight, Modifiers::NONE);
        }
        assert_eq!(panel.studio.strip.selected, Some(2));
        press(&mut panel, Key::PageDown, Modifiers::NONE);
        assert_eq!(panel.studio.strip.selected, Some(2));
        press(&mut panel, Key::End, Modifiers::NONE);
        assert!(panel.studio.strip.selected.is_none());
        assert_eq!(panel.selected, panel.rows.len().saturating_sub(1));
        panel.studio.strip.config = Config::slugs("schedule");
        panel.studio.strip.until = 0.;
        panel.studio.strip.sync(&panel.app, &ctx, None);
        panel.studio.strip.selected = Some(0);
        press(&mut panel, Key::Enter, Modifiers::COMMAND);
        assert_eq!(panel.app.mode, "schedule");
    }

    #[test]
    fn synthetic_now_playing_uses_local_controls_and_fixture_time() {
        let mut panel = demo();
        panel.studio.strip.config = Config::slugs("now_playing");
        let ctx = egui::Context::default();
        let strip = &mut panel.studio.strip;
        assert!(!strip.reads_media(&panel.app));
        strip.sync(&panel.app, &ctx, None);
        assert!(strip.media.is_none());
        let card = &strip.current[0];
        assert_eq!(
            (&*card.title, &*card.detail, card.button),
            ("Midnight City", "M83", "Pause")
        );
        assert_eq!(card.time, "1:42 / 4:03");
        assert!((card.progress.unwrap() - 102. / 243.).abs() < 0.001);
        assert!(panel.strip_input(&ctx, false, false, true));
        let strip = &mut panel.studio.strip;
        strip.sync(&panel.app, &ctx, None);
        assert_eq!(strip.current[0].button, "Play");
        assert!(strip.current[0].detail.ends_with("Paused"));
        assert!(strip.media.is_none());
        strip.until = 0.;
        strip.config = Config::slugs("schedule");
        assert!(panel.strip_input(&ctx, false, false, true));
        assert_eq!(panel.app.mode, "root");
        assert!(panel.studio.strip.selected.is_none());
    }

    #[test]
    fn media_access_requires_a_visible_live_slot_and_drops_hidden_metadata() {
        let app = Launcher::new(Default::default(), false);
        let ctx = egui::Context::default();
        let mut strip = Strip {
            config: Config::slugs("now_playing,clipboard"),
            ..Default::default()
        };
        assert!(!strip.reads_media(&app));
        strip.enabled = true;
        strip.config = Config::slugs("schedule,clipboard,opencode,now_playing");
        assert!(!strip.reads_media(&app));
        strip.config = Config::slugs("now_playing,clipboard");
        assert!(strip.reads_media(&app));
        let mut track = NowPlaying::demo(silex::media::now_s());
        track.artwork = Some(Arc::new(Artwork {
            width: 2,
            height: 1,
            rgba: vec![255; 8],
        }));
        strip.media = Some(NowPlayingCache::from_snapshot(track));
        strip.sync(&app, &ctx, None);
        let id = strip.cover.as_ref().unwrap().1.id();
        strip.until = 0.;
        strip.sync(&app, &ctx, None);
        assert_eq!(strip.current[0].title, "Midnight City");
        assert_eq!(strip.cover.as_ref().unwrap().1.id(), id);
        let frame = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = strip.show(ui, false);
            });
        });
        let meshes = ctx.tessellate(frame.shapes, frame.pixels_per_point);
        assert!(meshes.iter().any(
            |m| matches!(&m.primitive,egui::epaint::Primitive::Mesh(mesh) if mesh.texture_id==id)
        ));
        strip.selected = Some(1);
        strip.config = Config::slugs("clipboard");
        strip.until = 0.;
        strip.sync(&app, &ctx, None);
        assert!(strip.media.is_none());
        assert!(strip.cover.is_none());
        assert_eq!(strip.selected, Some(0));
        assert_eq!(strip.current[0].kind, "clipboard");
    }

    #[test]
    fn live_timer_presentations_preserve_the_exact_action_target() {
        let app = Launcher::new(Default::default(), false);
        let strip = Strip::default();
        let mut item = serde_json::json!({
            "id":3, "label":"Focus", "clock":"03:00", "state":"running",
            "left_s":180, "total_s":360
        });
        let running = strip.resolve(&app, "timer", Some(&item));
        assert_eq!(running.title, "03:00  ·  Focus");
        assert_eq!(running.button, "Pause");
        assert_eq!(running.time, "6m");
        assert_eq!(running.progress, Some(0.5));
        item["state"] = "paused".into();
        let paused = strip.resolve(&app, "timer", Some(&item));
        assert_eq!(paused.detail, "Paused");
        assert_eq!(paused.button, "Resume");
        assert_eq!(paused.progress, running.progress);
        item["state"] = "done".into();
        item["left_s"] = 0.into();
        item["clock"] = "00:00".into();
        let done = strip.resolve(&app, "timer", Some(&item));
        assert_eq!(done.title, "Focus");
        assert_eq!(done.detail, "Timer finished · 6m");
        assert_eq!(done.button, "Dismiss");
        assert_eq!(done.progress, None);
        assert_eq!(done.timer.as_ref(), Some(&item));
        assert_eq!(running.timer.unwrap()["state"], "running");
        assert_eq!(paused.timer.unwrap()["state"], "paused");
    }

    #[test]
    fn active_slots_count_available_cards_before_applying_the_limit() {
        let mut strip = Strip {
            enabled: true,
            config: Config::slugs("timer,now_playing,clipboard,opencode,weather"),
            active_timer: Some(false),
            has_player: Some(false),
            ..Default::default()
        };
        let shown = |strip: &Strip| strip.slots(false).collect::<Vec<_>>();
        assert_eq!(shown(&strip), ["clipboard", "opencode", "weather"]);
        assert!(strip.visible("weather"));
        assert!(strip.visible("now_playing")); // eligible for an asynchronous refresh
        strip.config.slots[0].1 = false;
        strip.active_timer = Some(true);
        assert_eq!(shown(&strip), ["timer", "clipboard", "opencode"]);
        assert!(!strip.visible("weather"));
        strip.has_player = Some(true);
        assert_eq!(shown(&strip), ["timer", "now_playing", "clipboard"]);
        assert!(!strip.visible("opencode"));
        strip.config.slots.swap(1, 4);
        assert!(!strip.visible("now_playing"));
        assert_eq!(shown(&strip), ["timer", "weather", "clipboard"]);
    }

    #[test]
    fn browser_snapshot_never_offers_transport_controls() {
        let app = Launcher::new(Default::default(), false);
        let mut track = NowPlaying::demo(silex::media::now_s());
        track.bundle = "com.apple.Safari".into();
        let mut strip = Strip {
            config: Config::slugs("now_playing"),
            enabled: true,
            media: Some(NowPlayingCache::from_snapshot(track)),
            ..Default::default()
        };
        strip.sync(&app, &egui::Context::default(), None);
        assert_eq!(strip.current.len(), 1);
        assert!(strip.current[0].button.is_empty());
    }

    #[test]
    fn demo_timer_button_changes_only_local_state() {
        let mut panel = demo();
        let ctx = egui::Context::default();
        panel.studio.strip.selected = Some(2);
        assert!(panel.strip_input(&ctx, false, false, true));
        assert!(panel.studio.strip.paused);
        panel.query = "x".into();
        assert!(!panel.strip_input(&ctx, false, false, true));
        assert!(panel.studio.strip.selected.is_none());
        panel.query.clear();
        let frame = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.root_strip(ui);
            });
        });
        assert!(!frame.shapes.is_empty());
        assert_eq!(panel.studio.strip.current[2].button, "Resume");
    }
    #[test]
    fn no_strip_in_plain_demo_and_customizer_does_not_write() {
        let app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        assert!(!strip.enabled);
        strip.ticker = "$eth".into();
        strip.save(&app).unwrap();
        assert!(strip.enabled);
        assert_eq!(strip.config.price, "ETH");
        strip.ticker = "A/B".into();
        assert!(strip.save(&app).is_err());
        assert_eq!(strip.config.price, "ETH");
    }
}
