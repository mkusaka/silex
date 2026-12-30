//! Inline price display. Typing a query only reads local state.
use eframe::egui::{self, Align2, Color32, FontId, Stroke, Ui, pos2, vec2};
use serde_json::Value;
use silex::{Launcher, online::quotes};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const WHITE: Color32 = Color32::from_rgb(241, 243, 245);
const MUTED: Color32 = Color32::from_gray(158);
const GREEN: Color32 = Color32::from_rgb(73, 203, 107);
const RED: Color32 = Color32::from_rgb(255, 106, 116);
const LABELS: [&str; 6] = ["1D", "1W", "1M", "3M", "1Y", "5Y"];
#[derive(Default)]
pub struct Quotes {
    symbol: String,
    follow: bool,
    range: usize,
    previous_ranges: [Value; LABELS.len()],
    demo: bool,
    card: String,
    data: Value,
    pending: Option<Receiver<Result<Value, String>>>,
    error: String,
}
impl Quotes {
    pub(crate) fn take_follow(&mut self) -> bool {
        std::mem::take(&mut self.follow)
    }

    fn select_range(&mut self, app: &Launcher, index: usize) {
        if self.range == index || self.pending.is_some() {
            return;
        }
        self.previous_ranges[self.range] = self.data.take();
        self.range = index;
        self.data = self.previous_ranges[index].take();
        if self.data.is_null() {
            self.data = quotes::view(app, &self.symbol, index);
        }
        self.error.clear();
    }

    pub(crate) fn range_key(
        &mut self,
        ctx: &egui::Context,
        app: &Launcher,
        query: &str,
        blocked: bool,
    ) -> bool {
        if blocked
            || self.demo != app.demo
            || self.symbol.is_empty()
            || quotes::crypto(&self.symbol)
            || quotes::symbol(query).as_ref() != Some(&self.symbol)
        {
            return false;
        }
        let step = ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab) {
                Some(LABELS.len() - 1)
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                Some(1)
            } else {
                None
            }
        });
        if let Some(step) = step {
            // Tab is commonly used for traversing controls. Only explicit
            // provider actions and range clicks can send a ticker.
            self.select_range(app, (self.range + step) % LABELS.len());
        }
        true
    }

    fn range_controls(&self, ui: &mut Ui) -> Option<usize> {
        let mut next = None;
        for (i, label) in LABELS.iter().enumerate() {
            if ui
                .add_enabled(
                    self.pending.is_none(),
                    egui::Button::new(*label)
                        .min_size(vec2(38., 23.))
                        .frame(i == self.range)
                        .selected(i == self.range)
                        .corner_radius(10.),
                )
                .clicked()
            {
                next = Some(i);
            }
        }
        next
    }

    fn request(&mut self, ctx: &egui::Context, app: &Launcher) {
        if app.demo || self.pending.is_some() {
            return;
        }
        let home = app.home.clone();
        let sym = self.symbol.clone();
        let range = self.range;
        let (tx, rx) = mpsc::sync_channel(1);
        self.pending = Some(rx);
        self.error.clear();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(quotes::refresh(&home, &sym, range));
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ui: &mut Ui, app: &Launcher, q: &str, activate: bool) -> bool {
        let Some(s) = quotes::symbol(q) else {
            if !self.symbol.is_empty() {
                *self = Self::default();
            }
            return false;
        };
        let card = app
            .options
            .get("_card")
            .and_then(Value::as_str)
            .unwrap_or("");
        if self.symbol != s || self.demo != app.demo || card != self.card {
            *self = Self {
                data: quotes::view(app, &s, 0),
                symbol: s.clone(),
                demo: app.demo,
                card: card.into(),
                ..Default::default()
            };
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(value)) => {
                    self.data = value;
                    self.pending = None;
                }
                Ok(Err(e)) => {
                    self.error = e;
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => {
                    self.error = "Price worker stopped".into();
                    self.pending = None;
                }
            }
        }
        let coin = quotes::crypto(&s);
        let mixed = coin && self.demo && self.card == "quote-mixed" && s == "BTC";
        let copy = if coin {
            self.data["copy"].as_str().unwrap_or("").to_owned()
        } else if self.data.is_null() {
            String::new()
        } else {
            quotes::format_price(
                &self.data["price"],
                self.data["currency"].as_str().unwrap_or("USD"),
            )
        };
        let mut send = activate;
        egui::TopBottomPanel::bottom("quote-footer")
            .exact_height(35.)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.weak(if mixed { "2 results" } else { "1 result" });
                    if !self.demo {
                        if ui.button("Follow on Root").clicked() {
                            self.follow = true;
                        }
                        if self.pending.is_some() {
                            ui.spinner();
                        } else if ui
                            .button(if coin {
                                "Refresh via Coinbase / CoinGecko"
                            } else {
                                "Refresh via Yahoo Finance"
                            })
                            .clicked()
                        {
                            self.request(ui.ctx(), app);
                        }
                        if !coin && ui.button("Open on Yahoo Finance").clicked() {
                            let url = format!(
                                "https://finance.yahoo.com/quote/{}",
                                s.replace('^', "%5E")
                            );
                            if silex::platform::open(&url).is_err() {
                                self.error = "Could not open this quote".into();
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !copy.is_empty() && ui.button("Copy   Enter").clicked() {
                            send = true;
                        }
                    });
                });
            });
        if send && !copy.is_empty() {
            ui.ctx().copy_text(copy);
        }
        if !self.error.is_empty() {
            ui.colored_label(RED, &self.error);
        }
        ui.add_space(if coin { 13. } else { 18. });
        if coin {
            self.coin(ui, mixed);
        } else {
            self.equity(ui, app);
        }
        true
    }
    fn coin(&self, ui: &mut Ui, mixed: bool) {
        ui.weak("  Answer");
        let (r, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 108.), egui::Sense::click());
        let p = ui.painter_at(r);
        p.rect_filled(r, 10., Color32::from_gray(37));
        let center = r.center() - vec2(0., 12.);
        let title = if self.pending.is_some() && self.data["price"].is_null() {
            "Fetching USD price"
        } else {
            self.data["title"].as_str().unwrap_or_default()
        };
        let size = (r.width() / 25.).clamp(16., 28.);
        for (x, text) in [
            (-0.25, format!("1 {}", self.symbol)),
            (0.25, title.to_owned()),
        ] {
            p.text(
                center + vec2(x * r.width(), 0.),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(size),
                WHITE,
            );
        }
        p.arrow(
            center - vec2(6., 0.),
            vec2(12., 0.),
            Stroke::new(1.8_f32, MUTED),
        );
        p.text(
            center + vec2(0., 35.),
            Align2::CENTER_CENTER,
            self.data["note"].as_str().unwrap_or_default(),
            FontId::proportional(13.),
            Color32::from_gray(189),
        );
        if resp.clicked()
            && let Some(copy) = self.data["copy"].as_str().filter(|v| !v.is_empty())
        {
            ui.ctx().copy_text(copy.into());
        }
        if mixed {
            ui.add_space(20.);
            ui.weak("  Results");
            ui.horizontal(|ui| {
                if ui.selectable_label(false, " ▤   $BTC watchlist").clicked() {
                    ui.ctx().copy_text("$BTC watchlist".into());
                }
                ui.weak("Clipboard · 2m ago");
            });
        }
    }
    fn equity(&mut self, ui: &mut Ui, app: &Launcher) {
        if self.data.is_null() {
            ui.heading(&self.symbol);
            let range = ui.horizontal(|ui| self.range_controls(ui)).inner;
            if let Some(index) = range {
                self.select_range(app, index);
                if !app.demo {
                    self.request(ui.ctx(), app);
                }
            }
            ui.weak(if self.demo {
                "Ticker not found in demo fixtures"
            } else {
                "No saved quote. Refresh to send this ticker to Yahoo Finance."
            });
            return;
        }
        let d = &self.data;
        let currency = d["currency"].as_str().unwrap_or("USD");
        let price = |k: &str| quotes::format_price(&d[k], currency);
        let value = d["price"].as_f64().unwrap_or_default();
        let prev = d["previous"].as_f64().unwrap_or_default();
        let delta = value - prev;
        let ink = if delta >= 0. { GREEN } else { RED };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 69.), egui::Sense::hover());
        let p = ui.painter_at(r);
        let tl = r.min + vec2(7., 10.);
        let name = p.with_clip_rect(r.shrink2(vec2(0., 1.))).text(
            tl,
            Align2::LEFT_TOP,
            d["name"].as_str().unwrap_or(&self.symbol),
            FontId::proportional(20.),
            WHITE,
        );
        p.text(
            name.right_center() + vec2(10., 0.),
            Align2::LEFT_CENTER,
            format!(
                "{}    {} · {currency}",
                self.symbol,
                d["exchange"].as_str().unwrap_or("")
            ),
            FontId::proportional(12.),
            MUTED,
        );
        p.text(
            r.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            price("price"),
            FontId::proportional(37.),
            WHITE,
        );
        if prev > 0. {
            let delta_text = quotes::format_delta(value, prev, currency);
            let badge = egui::Rect::from_min_size(tl + vec2(0., 27.), vec2(159., 22.));
            p.rect_filled(badge, 11., ink.gamma_multiply(0.27));
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                delta_text,
                FontId::proportional(13.),
                ink,
            );
            p.text(
                badge.right_center() + vec2(9., 0.),
                Align2::LEFT_CENTER,
                [
                    "Today",
                    "Past week",
                    "Past month",
                    "Past 3 months",
                    "Past year",
                    "Past 5 years",
                ][self.range],
                FontId::proportional(12.),
                MUTED,
            );
        }
        let mut next = None;
        ui.horizontal(|ui| {
            next = self.range_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("Prev {}", price("previous")));
                if !self.demo
                    && let Some(fetched) = d["fetched"].as_i64()
                {
                    let age = chrono::Utc::now().timestamp().saturating_sub(fetched);
                    ui.weak(if (0..60).contains(&age) {
                        "Just now"
                    } else {
                        "Stale"
                    });
                }
            });
        });
        chart(ui, d, prev, ink, self.range);
        ui.separator();
        let volume = volume_label(d["volume"].as_u64().unwrap_or_default());
        ui.columns(4, |columns| {
            for (ui, (k, v)) in columns.iter_mut().zip([
                ("DAY RANGE", format!("{} – {}", price("low"), price("high"))),
                ("PREV CLOSE", price("previous")),
                (
                    "52W RANGE",
                    format!("{} – {}", price("year_low"), price("year_high")),
                ),
                ("VOLUME", volume),
            ]) {
                ui.small(k);
                ui.label(v);
            }
        });
        if let Some(index) = next
            && index != self.range
        {
            self.select_range(app, index);
            if !app.demo {
                self.request(ui.ctx(), app);
            }
        }
    }
}
fn volume_label(value: u64) -> String {
    match value {
        0 => "—".into(),
        1..1_000 => value.to_string(),
        1_000..1_000_000 => format!("{}.{}K", value / 1_000, value / 100 % 10),
        1_000_000..1_000_000_000 => format!("{}.{}M", value / 1_000_000, value / 100_000 % 10),
        _ => format!("{}.{:02}B", value / 1_000_000_000, value / 10_000_000 % 100),
    }
}

fn chart(ui: &mut Ui, data: &Value, prev: f64, ink: Color32, range: usize) {
    let values = data["points"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .filter(|x| x.is_finite() && *x > 0.)
        .collect::<Vec<_>>();
    if values.len() < 2 {
        ui.weak("No chart data");
        return;
    }
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), (ui.available_height() - 65.).max(72.)),
        egui::Sense::hover(),
    );
    let p = ui.painter_at(r);
    let area = egui::Rect::from_min_max(r.min + vec2(7., 10.), r.max - vec2(80., 23.));
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(0., f64::max);
    let pad = ((high - low) * 0.1).max(0.01);
    let (low, high) = (low - pad, high + pad);
    let y = |n: f64| area.bottom() - ((n - low) / (high - low)) as f32 * area.height();
    let x = |i: usize| area.left() + area.width() * i as f32 / (values.len() - 1) as f32;
    for n in [low, (low + high) / 2., high] {
        p.hline(
            area.x_range(),
            y(n),
            Stroke::new(1_f32, Color32::from_gray(43)),
        );
        p.text(
            pos2(r.right() - 6., y(n)),
            Align2::RIGHT_CENTER,
            quotes::format_price(&Value::from(n), data["currency"].as_str().unwrap_or("USD")),
            FontId::proportional(11.),
            MUTED,
        );
    }
    if (low..=high).contains(&prev) {
        p.hline(area.x_range(), y(prev), Stroke::new(1_f32, MUTED));
    }
    let pts = values
        .iter()
        .enumerate()
        .map(|(i, n)| pos2(x(i), y(*n)))
        .collect::<Vec<_>>();
    let mut smooth = Vec::new();
    for i in 0..pts.len() - 1 {
        let (a, b, c, d) = (
            pts[i.saturating_sub(1)],
            pts[i],
            pts[i + 1],
            pts[(i + 2).min(pts.len() - 1)],
        );
        for step in 0..12 {
            let t = step as f32 / 12.;
            smooth.push(
                b + (c - b) * t * t * (3. - 2. * t) + (c - a) * 0.5 * t * (1. - t) * (1. - t)
                    - (d - b) * 0.5 * t * t * (1. - t),
            );
        }
    }
    let end = pts[pts.len() - 1];
    smooth.push(end);
    p.add(egui::Shape::line(smooth, Stroke::new(2.5_f32, ink)));
    p.circle_filled(end, 3., ink);
    if let Some(pos) = response.hover_pos().filter(|v| area.contains(*v)) {
        let i = ((pos.x - area.left()) / area.width() * (pts.len() - 1) as f32).round() as usize;
        if let Some(pt) = pts.get(i) {
            p.vline(pt.x, area.y_range(), Stroke::new(1_f32, MUTED));
            p.circle_filled(*pt, 4., WHITE);
            response.on_hover_text(quotes::format_price(
                &Value::from(values[i]),
                data["currency"].as_str().unwrap_or("USD"),
            ));
        }
    }
    // Fixed intraday times are only meaningful for the synthetic session.
    if range > 0 || data.get("ranges").is_some() {
        let labels = [
            ["9:30a", "11:30a", "1:30p", "4:00p"],
            ["5d ago", "3d ago", "Yesterday", "Now"],
            ["4w ago", "3w ago", "1w ago", "Now"],
            ["3m ago", "2m ago", "1m ago", "Now"],
            ["1y ago", "8m ago", "4m ago", "Now"],
            ["5y ago", "3y ago", "1y ago", "Now"],
        ];
        for (i, t) in labels[range].iter().enumerate() {
            p.text(
                pos2(
                    area.left() + area.width() * i as f32 / 3.,
                    area.bottom() + 6.,
                ),
                [
                    Align2::LEFT_TOP,
                    Align2::CENTER_TOP,
                    Align2::CENTER_TOP,
                    Align2::RIGHT_TOP,
                ][i],
                *t,
                FontId::proportional(11.),
                MUTED,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn volumes_use_compact_units_without_rounding_up_to_the_next_group() {
        for (v, label) in [
            (0, "—"),
            (999, "999"),
            (84_500, "84.5K"),
            (999_999, "999.9K"),
            (42_840_000, "42.8M"),
            (1_250_000_000, "1.25B"),
        ] {
            assert_eq!(volume_label(v), label);
        }
    }

    #[test]
    fn chart_tab_wraps_in_both_directions_without_fetching_or_stealing_other_tabs() {
        let app = Launcher::new(Default::default(), true);
        let mut panel = Quotes::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| assert!(panel.show(ui, &app, "$NVDA", false)));
        });
        let day = panel.data.clone();
        for (shift, expected) in [(true, 5), (false, 0), (false, 1), (true, 0)] {
            let modifiers = if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                assert!(!panel.range_key(ctx, &app, "$NVDA", true));
                assert!(!panel.range_key(ctx, &app, "$BTC", false));
                assert!(panel.range_key(ctx, &app, "$NVDA", false));
            });
            assert_eq!(panel.range, expected);
            assert!(panel.pending.is_none());
            assert_eq!(panel.data == day, expected == 0);
        }
    }
    #[test]
    fn root_demos_never_request_prices() {
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Quotes::default();
        let ctx = egui::Context::default();
        for (q, card) in [
            ("$BTC", "quote-mixed"),
            ("$ETH", "quote-loading"),
            ("$BTC", "quote-unavailable"),
            ("$AMZN", ""),
            ("$NVDA", ""),
            ("$ZZZ", ""),
        ] {
            app.options.insert("_card".into(), card.into());
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| assert!(panel.show(ui, &app, q, false)));
            });
            assert!(!output.shapes.is_empty());
            assert!(panel.pending.is_none());
            assert!(!panel.take_follow());
        }
    }
}
