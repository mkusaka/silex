//! The customizer and empty Root share the same ordered strip and hit targets.
use super::{Color32, Duration, Launcher, Panel, egui};
use egui::{Align2, FontId, Key, Rect, Sense, Stroke, vec2};
use silex::widgets::{Config, cached_price, symbol};

#[derive(Clone, Debug)]
struct Card {
    kind: &'static str,
    title: String,
    detail: String,
    button: &'static str,
    timer: Option<u64>,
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
    enabled: bool,
    current: Vec<Card>,
    selected: Option<usize>,
    ticker: String,
    until: f64,
    paused: bool,
    muted: bool,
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
    fn resolve(&self, app: &Launcher, k: &'static str) -> Card {
        let mut card = Card {
            kind: k,
            title: name(k).into(),
            detail: String::new(),
            button: "",
            timer: None,
        };
        match k {
            "schedule" => {
                card.title = if app.demo {
                    "In 15m · Ranking & Motion Review"
                } else {
                    "Open schedule"
                }
                .into();
                card.button = if app.demo { "Join Meet" } else { "Meetings" };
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
                } else if let Some(value) = silex::online::weather_cache::load(&app.home).1 {
                    if let Some(t) = value["current"]["temperature"].as_f64() {
                        card.title = format!(
                            "{t:.0}{}",
                            value["temperature_unit"].as_str().unwrap_or("°")
                        );
                    }
                    card.detail = format!(
                        "{} · cached",
                        value["location"].as_str().unwrap_or("Weather")
                    );
                } else {
                    card.detail = "Set location".into();
                }
            }
            "clipboard" => {
                card.title = if app.demo {
                    "Quarterly review notes"
                } else {
                    "Clipboard history"
                }
                .into();
                card.detail = if app.demo { "2m ago" } else { "Open to reveal" }.into();
            }
            "opencode" => {
                card.title = "OpenCode".into();
                card.detail = "Ask anything".into();
            }
            "timer" => {
                if app.demo {
                    card.title = "14:32  ·  Focus".into();
                    card.button = if self.paused { "Resume" } else { "Pause" };
                } else if let Some(item) = silex::timers::dashboard(&app.home.join("share")) {
                    card.title = format!(
                        "{}  ·  {}",
                        item["clock"].as_str().unwrap_or_default(),
                        item["label"].as_str().unwrap_or("Timer")
                    );
                    card.timer = item["id"].as_u64();
                    card.button = match item["state"].as_str() {
                        Some("running") => "Pause",
                        Some("paused") => "Resume",
                        _ => "Dismiss",
                    };
                } else {
                    card.detail = "Start a timer".into();
                }
            }
            "now_playing" => {
                if app.demo {
                    card.title = "Midnight City".into();
                    card.detail = "M83".into();
                    card.button = if self.muted { "Play" } else { "Pause" };
                } else {
                    card.button = "Play / Pause";
                }
            }
            _ => {
                card.title = self.config.price.clone();
                card.detail = if app.demo {
                    match app.options.get("_card").and_then(|v| v.as_str()) {
                        Some("quote-unavailable") => "Unavailable",
                        Some("quote-loading") => "Fetching price",
                        _ if self.config.price == "BTC" => "$98,425.37 USD",
                        _ if self.config.price == "AAPL" => "$238.90 USD",
                        _ => "Unavailable",
                    }
                    .into()
                } else {
                    cached_price(&app.home, &self.config.price)
                        .unwrap_or_else(|| "Unavailable".into())
                };
            }
        }
        card
    }
    fn sync(&mut self, app: &Launcher, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.until > now {
            return;
        }
        self.until = now + 1.;
        self.current = self
            .config
            .slots
            .iter()
            .filter(|s| s.1)
            .take(3)
            .map(|s| self.resolve(app, s.0))
            .collect();
        self.selected = self
            .selected
            .and_then(|i| Some(i.min(self.current.len().checked_sub(1)?)));
        if !app.demo && !self.current.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
    fn show(&self, ui: &mut egui::Ui, preview: bool) -> Option<(Card, bool)> {
        let n = self.current.len();
        if n == 0 {
            return None;
        }
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        let mut x = strip.left();
        let mut activate = None;
        let strong = ui.visuals().strong_text_color();
        let quiet = ui.visuals().text_color();
        for (i, card) in self.current.iter().enumerate() {
            let w = if n == 2 && i == 0 && card.kind == "schedule" {
                strip.width() * 0.62
            } else {
                (strip.right() - x + 8.) / (n - i) as f32 - 8.
            };
            let rect = Rect::from_min_size(egui::pos2(x, strip.top()), vec2(w, 36.));
            x += w + 8.;
            let button = if card.button.is_empty() {
                0.
            } else {
                (w * 0.38).clamp(68., 104.)
            };
            let body = rect.with_max_x(rect.right() - button);
            let id = ui.make_persistent_id(("widget", card.kind));
            let r = ui.interact(body, id, Sense::click());
            let selected = !preview && self.selected == Some(i);
            if selected || r.hovered() {
                ui.painter().rect_filled(
                    rect,
                    10.,
                    strong.gamma_multiply(if selected { 0.12 } else { 0.06 }),
                );
            }
            let p = ui.painter().with_clip_rect(body.shrink2(vec2(5., 0.)));
            let left = rect.left_center();
            let icon = match card.kind {
                "schedule" => "▣",
                "weather" => "☀",
                "clipboard" => "▤",
                "timer" => "◷",
                "now_playing" => "♫",
                "opencode" => ">_",
                _ => "$",
            };
            p.text(
                left + vec2(20., 0.),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(15.),
                Color32::from_rgb(120, 171, 232),
            );
            let title = p.text(
                left + vec2(38., 0.),
                Align2::LEFT_CENTER,
                &card.title,
                FontId::proportional(14.),
                strong,
            );
            p.text(
                title.right_center() + vec2(9., 0.),
                Align2::LEFT_CENTER,
                &card.detail,
                FontId::proportional(12.),
                quiet,
            );
            if r.clicked() {
                activate = Some((card.clone(), false));
            }
            if button > 0. {
                let pill = Rect::from_min_size(
                    egui::pos2(body.right(), rect.top() + 6.),
                    vec2(button - 6., 24.),
                );
                let hit = ui.interact(pill, id.with("button"), Sense::click());
                ui.painter().rect_filled(
                    pill,
                    6.,
                    strong.gamma_multiply(if hit.hovered() { 0.20 } else { 0.09 }),
                );
                ui.painter().text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    card.button,
                    FontId::proportional(12.),
                    strong,
                );
                if hit.clicked() {
                    activate = Some((card.clone(), true));
                }
            }
        }
        ui.painter().hline(
            strip.x_range(),
            strip.bottom() + 2.,
            Stroke::new(0.5_f32, quiet.gamma_multiply(0.3)),
        );
        ui.add_space(5.);
        activate
    }
    pub(super) fn customize(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.ticker)
                    .char_limit(13)
                    .desired_width((ui.available_width() - 135.).max(80.))
                    .hint_text("Follow a stock or crypto symbol, like AAPL or BTC"),
            );
            ui.weak(format!("Following {}", self.config.price));
        });
        self.sync(app, ui.ctx());
        if self.current.is_empty() {
            ui.weak("Enable a widget to preview the strip");
        }
        let _ = self.show(ui, true);
        let mut swap = None;
        ui.spacing_mut().item_spacing.y = 4.;
        for (i, (kind, on)) in self.config.slots.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(31.);
                    if ui.checkbox(on, name(kind)).changed() {
                        self.until = 0.;
                    }
                    ui.weak(match *kind {
                        "schedule" => "Open upcoming events and meetings",
                        "weather" => "Uses your last saved forecast",
                        "timer" => "Pause or resume a countdown",
                        "clipboard" => "Open history without revealing its contents",
                        "opencode" => "Ask a question",
                        "now_playing" => "Play or pause media",
                        _ => "Cached quote for the selected symbol",
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                i + 1 < silex::widgets::KINDS.len(),
                                egui::Button::new("↓"),
                            )
                            .clicked()
                        {
                            swap = Some(i + 1);
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                            swap = Some(i);
                        }
                    });
                });
            });
        }
        if let Some(i) = swap {
            self.config.slots.swap(i - 1, i);
            self.until = 0.;
        }
        ui.weak("Root shows up to three enabled widgets in order.");
    }
}

impl Panel {
    fn strip_visible(&self) -> bool {
        self.app.mode == "root"
            && self.query.is_empty()
            && !self.actions
            && self.studio.strip.enabled
    }
    fn widget_action(&mut self, card: Card, primary: bool) {
        let strip = &mut self.studio.strip;
        strip.until = 0.;
        let mode = match card.kind {
            "schedule" if primary => "join-meeting",
            "opencode" => "ai",
            "timer" if primary && !card.button.is_empty() => {
                if self.app.demo {
                    strip.paused = !strip.paused;
                } else if let Some(id) = card.timer {
                    let command = match card.button {
                        "Pause" => "pause",
                        "Resume" => "resume",
                        _ => "remove",
                    };
                    let args = [command.to_owned(), id.to_string()];
                    if silex::timers::cli(&args, &self.app.home.join("share")).is_err() {
                        self.notice = "Timer changed. Open Timers to review.".into();
                    }
                }
                return;
            }
            "timer" => "timers",
            "now_playing" => {
                if self.app.demo {
                    strip.muted = !strip.muted;
                } else if silex::media::run("play-pause").is_err() {
                    self.notice = "Media control unavailable".into();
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
        strip.sync(&self.app, ui.ctx());
        if let Some((card, action)) = strip.show(ui, false) {
            self.widget_action(card, action);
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
        strip.sync(&self.app, ctx);
        if strip.current.is_empty() {
            return false;
        }
        let Some(i) = strip.selected else {
            if up && self.selected == 0 {
                strip.selected = Some(0);
                return true;
            }
            return false;
        };
        if down {
            strip.selected = None;
            self.selected = 0;
        } else if enter {
            let card = strip.current[i].clone();
            self.widget_action(card, true);
        } else {
            let (left, right) = ctx.input(|state| {
                (
                    state.key_pressed(Key::ArrowLeft),
                    state.key_pressed(Key::ArrowRight),
                )
            });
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
