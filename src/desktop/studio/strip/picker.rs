//! Layout and controls for the seven configurable Root slots.
use super::*;
use egui::{Modifiers, Pos2, RichText};
use silex::online::quotes;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Toggle,
    Up,
    Down,
    Price,
    Follow,
    Refresh,
}
#[derive(Default, Clone)]
pub(super) struct Picker {
    focus: usize,
    switch_kinds: [Option<&'static str>; silex::widgets::KINDS.len()],
    select_symbol: bool,
    menu: bool,
    menu_index: usize,
    message: String,
    pending: Option<(String, Arc<OnceLock<bool>>)>,
}

/// Only an isolated plain space is a shortcut. Keep paste, composed text
/// and multi-character input together in the ticker editor.
fn toggle_space(ui: &egui::Ui) -> bool {
    ui.input_mut(|input| {
        if input.events.iter().any(|event| match event {
            egui::Event::Text(text) => text != " ",
            egui::Event::Paste(_) | egui::Event::Ime(_) => true,
            _ => false,
        }) {
            return false;
        }
        let mut toggle = false;
        input.events.retain(|event| match event {
            egui::Event::Text(text) if text == " " => {
                toggle = true;
                false
            }
            egui::Event::Key {
                key: Key::Space,
                modifiers,
                pressed: true,
                ..
            } if modifiers.is_none() => {
                toggle = true;
                false
            }
            _ => true,
        });
        toggle
    })
}

fn price_description(ticker: &str) -> String {
    quotes::crypto_name(ticker).map_or_else(
        || "Market quote · Yahoo Finance".to_owned(),
        |name| format!("{name} · Crypto · USD"),
    )
}

pub(super) fn glyph(p: &egui::Painter, kind: &str, c: Pos2, s: f32, ink: Color32) {
    let pt = |x, y| c + vec2(x, y) * s;
    let stroke = Stroke::new(1.3 * s, ink);
    let line = |x, y, u, v| p.line_segment([pt(x, y), pt(u, v)], stroke);
    let border = |w, h| {
        p.rect_stroke(
            Rect::from_center_size(c, vec2(w, h) * s),
            2.,
            stroke,
            egui::StrokeKind::Inside,
        )
    };
    match kind {
        "schedule" => {
            border(14., 12.);
            line(-7., -2., 7., -2.);
            for x in [-4., 4.] {
                line(x, -7., x, -4.);
            }
        }
        "weather" => {
            p.circle_stroke(pt(3., -3.), 2.5 * s, stroke);
            for (x, y) in [(3., -7.), (7., -3.), (6., -6.)] {
                line(x, y, x + (x - 3.) / 4., y + (y + 3.) / 4.);
            }
            p.add(egui::Shape::line(
                [
                    (-4., 4.),
                    (-6., 3.),
                    (-6., 1.),
                    (-5., 0.),
                    (-4., 0.),
                    (-3., -2.),
                    (-1., -3.),
                    (1., -3.),
                    (3., -1.),
                    (3., 0.),
                    (5., 1.),
                    (5., 3.),
                    (4., 4.),
                    (-4., 4.),
                ]
                .map(|(x, y)| pt(x, y))
                .to_vec(),
                stroke,
            ));
        }
        "clipboard" => {
            border(11., 14.);
            line(-2., -4., 2., -4.);
            line(-3., 0., 3., 0.);
            line(-3., 3., 2., 3.);
        }
        "opencode" => {
            border(14., 12.);
            line(-4., -2., -2., 0.);
            line(-2., 0., -4., 2.);
            line(0., 2., 4., 2.);
        }
        "timer" => {
            p.circle_stroke(c, 6. * s, stroke);
            line(-2., -8., 2., -8.);
            line(0., -3., 0., 1.);
        }
        "now_playing" => {
            line(2., -6., 2., 3.);
            line(2., -6., 6., -4.);
            p.circle_filled(pt(-0.5, 4.), 2.8 * s, ink);
        }
        _ => {
            p.circle_stroke(c, 6. * s, stroke);
            p.text(
                c,
                Align2::CENTER_CENTER,
                "$",
                FontId::proportional(10. * s),
                ink,
            );
        }
    }
}
fn desc(kind: &str, demo: bool) -> &'static str {
    match kind {
        "schedule" if demo => "Your next event in the coming 30 minutes, with Join",
        "schedule" => "Open your schedule or choose a meeting to join",
        "weather" if demo => "Open Weather to set a location · Updates every 15 minutes on Root",
        "clipboard" if demo => "The last thing you copied",
        "opencode" if demo => "Your latest OpenCode chat",
        "weather" => "Save a city in Weather · Optional 15-minute refresh",
        "clipboard" => "Open the clipboard history",
        "opencode" => "Start a chat or resume it privately for five minutes",
        "timer" => "Active countdown with one-click Pause",
        "now_playing" => "Current track with Play / Pause",
        _ => "Type a stock or crypto symbol above to change it",
    }
}
const REFRESH_INDEX: usize = 4;

impl Strip {
    pub(super) fn edit_price(&mut self, app: &Launcher) {
        if let Some(index) = self.config.slots.iter().position(|s| s.0 == "price") {
            self.picker.focus = index;
            self.edit(app, Edit::Price);
        }
    }

    pub(super) fn focus_refresh(&mut self, app: &Launcher) -> bool {
        let Some(index) = self.config.slots.iter().position(|s| s.0 == "price") else {
            return false;
        };
        let before = self.picker.focus;
        self.picker.focus = index;
        if self.refresh_label(app).is_none() {
            self.picker.focus = before;
            return false;
        }
        self.picker.menu = true;
        self.picker.menu_index = REFRESH_INDEX;
        true
    }

    pub(in crate::desktop::studio) fn back(&mut self) -> bool {
        if self.picker.menu {
            self.picker.menu = false;
            true
        } else if !self.ticker.is_empty() {
            self.ticker.clear();
            self.picker.message.clear();
            true
        } else {
            self.picker.message.clear();
            false
        }
    }
    fn refresh_label(&self, app: &Launcher) -> Option<&'static str> {
        let ticker = &self.config.price;
        if app.demo
            || !self.ticker.is_empty()
            || self.picker.pending.is_some()
            || self.config.slots[self.picker.focus].0 != "price"
            || !self.visible("price")
            || quotes::symbol(&format!("${ticker}")).as_ref() != Some(ticker)
        {
            return None;
        }
        Some(if quotes::crypto(ticker) {
            "Refresh via Coinbase / CoinGecko"
        } else {
            "Refresh via Yahoo Finance"
        })
    }

    fn refresh_price(
        &mut self,
        app: &Launcher,
        ctx: &egui::Context,
        fetch: impl FnOnce(&std::path::Path, &str) -> bool + Send + 'static,
    ) {
        if self.refresh_label(app).is_none() {
            return;
        }
        self.picker.menu = false;
        let result = Arc::new(OnceLock::new());
        self.picker.pending = Some((self.config.price.clone(), result.clone()));
        let ticker = self.config.price.clone();
        let home = app.home.clone();
        let ctx = ctx.clone();
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = result.set(fetch(&home, &ticker));
                ctx.request_repaint();
            })
            .is_err()
        {
            self.picker.pending = None;
            self.picker.message = "Could not start refresh".into();
        } else {
            self.picker.message = "Refreshing price…".into();
        }
        self.until = 0.;
    }

    pub(super) fn finish_price(&mut self) {
        if let Some((ticker, result)) = &self.picker.pending
            && let Some(&success) = result.get()
        {
            if ticker == &self.config.price {
                self.picker.message = if success {
                    "Price refreshed"
                } else {
                    "Price unavailable"
                }
                .into();
                self.until = 0.;
            }
            self.picker.pending = None;
        }
    }

    fn edit(&mut self, app: &Launcher, edit: Edit) {
        self.picker.menu = false;
        let i = self.picker.focus;
        let mut next = self.clone();
        match edit {
            Edit::Refresh => return,
            Edit::Toggle => {
                next.config.slots[i].1 = !next.config.slots[i].1;
            }
            Edit::Price => {
                self.ticker.clone_from(&self.config.price);
                self.picker.select_symbol = true;
                return;
            }
            Edit::Follow => {
                if symbol(&self.ticker).is_none() {
                    return;
                }
                next.picker.focus = next
                    .config
                    .slots
                    .iter()
                    .position(|v| v.0 == "price")
                    .unwrap_or(i);
            }
            Edit::Up | Edit::Down => {
                let j = if edit == Edit::Up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(self.config.slots.len() - 1)
                };
                if i == j {
                    return;
                }
                next.config.slots.swap(i, j);
                next.picker.focus = j;
            }
        }
        if let Err(msg) = next.save(app) {
            self.picker.message = msg;
            return;
        }
        next.picker.message = if app.demo { "Preview only" } else { "Saved" }.into();
        *self = next;
    }
    pub(in crate::desktop::studio) fn customize(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let frame = ui.max_rect().expand(8.);
        let scale = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let pos =
            |x: f32, y: f32| frame.min + vec2(frame.width() * x / 750., frame.height() * y / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(pos(x, y), pos(x + w, y + h));
        let p = ui.painter().clone();
        let (ink, dim, selected, tile, disabled) = if ui.visuals().dark_mode {
            (
                Color32::from_rgb(224, 227, 231),
                Color32::from_rgb(133, 138, 143),
                Color32::from_rgb(37, 37, 38),
                Color32::from_gray(56),
                Color32::from_rgb(40, 40, 41),
            )
        } else {
            (
                Color32::from_gray(28),
                Color32::from_gray(85),
                Color32::from_gray(225),
                Color32::from_gray(210),
                Color32::from_gray(157),
            )
        };
        let quiet = if ui.visuals().dark_mode {
            Color32::from_rgb(182, 187, 193)
        } else {
            dim
        };
        let bright = if ui.visuals().dark_mode {
            Color32::from_rgb(245, 247, 251)
        } else {
            ink
        };
        let text = |x, y, align, size: f32, t: &str, c| {
            p.text(pos(x, y), align, t, FontId::proportional(size * scale), c)
        };
        for y in [24., 32.] {
            p.line_segment([pos(30., y), pos(26., 28.)], Stroke::new(1.5 * scale, ink));
        }
        if ui
            .interact(
                rect(10., 10., 34., 36.),
                ui.id().with("widgets-back"),
                Sense::click(),
            )
            .on_hover_text("Back")
            .clicked()
        {
            if !self.back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        let menu_was_open = self.picker.menu;
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        let mut action = None;
        if key(Modifiers::COMMAND, Key::K) {
            self.picker.menu = !self.picker.menu;
            self.picker.menu_index = 0;
        }
        let price_label = if self.config.slots[self.picker.focus].0 == "price" {
            "Change Price Symbol"
        } else {
            "Set Price Symbol"
        };
        let refresh = self.refresh_label(app);
        let standard = [
            (price_label, Edit::Price),
            ("Toggle widget", Edit::Toggle),
            ("Move up", Edit::Up),
            ("Move down", Edit::Down),
            (refresh.unwrap_or_default(), Edit::Refresh),
        ];
        let follow = symbol(&self.ticker).map(|ticker| format!("Follow {ticker} on Root"));
        let draft_action = [(follow.as_deref().unwrap_or_default(), Edit::Follow)];
        let menu_actions: &[(&str, Edit)] = if self.ticker.is_empty() {
            &standard[..REFRESH_INDEX + usize::from(refresh.is_some())]
        } else if follow.is_some() {
            &draft_action
        } else {
            &[]
        };
        if refresh.is_some() && key(Modifiers::COMMAND, Key::R) {
            self.focus_refresh(app);
        } else if self.picker.menu && self.picker.menu_index >= menu_actions.len() {
            // A player or timer can push Price out of the three available cards.
            // Never let a pending refresh become Move down or Follow.
            self.picker.menu = false;
        } else if self.picker.menu {
            let cursor = &mut self.picker.menu_index;
            if key(Modifiers::NONE, Key::ArrowDown) {
                *cursor += 1;
            }
            if key(Modifiers::NONE, Key::ArrowUp) {
                *cursor = cursor.saturating_sub(1);
            }
            *cursor = (*cursor).min(menu_actions.len() - 1);
            if key(Modifiers::NONE, Key::Enter) {
                action = Some(menu_actions[*cursor].1);
            }
        } else {
            if key(Modifiers::NONE, Key::Enter) {
                action = if self.ticker.is_empty() {
                    Some(Edit::Toggle)
                } else {
                    follow.as_ref().map(|_| Edit::Follow)
                };
            }
            if self.ticker.is_empty() {
                if toggle_space(ui) {
                    action = Some(Edit::Toggle);
                }
                let last = self.config.slots.len() - 1;
                if key(Modifiers::ALT, Key::ArrowUp) {
                    action = Some(Edit::Up);
                }
                if key(Modifiers::ALT, Key::ArrowDown) {
                    action = Some(Edit::Down);
                }
                if key(Modifiers::NONE, Key::ArrowUp) {
                    self.picker.focus = self.picker.focus.saturating_sub(1);
                }
                if key(Modifiers::NONE, Key::ArrowDown) {
                    self.picker.focus = (self.picker.focus + 1).min(last);
                }
                if key(Modifiers::NONE, Key::Home)
                    || key(Modifiers::COMMAND, Key::ArrowUp)
                    || key(Modifiers::NONE, Key::PageUp)
                {
                    self.picker.focus = 0;
                }
                if key(Modifiers::NONE, Key::End)
                    || key(Modifiers::COMMAND, Key::ArrowDown)
                    || key(Modifiers::NONE, Key::PageDown)
                {
                    self.picker.focus = last;
                }
            }
        }
        let input = ui.put(
            rect(47., 14.5, 550., 34.),
            egui::TextEdit::singleline(&mut self.ticker)
                .interactive(!self.picker.menu)
                .char_limit(13)
                .font(FontId::proportional(20. * scale))
                .frame(false)
                .hint_text(
                    RichText::new("Follow a stock or crypto symbol, like AAPL or BTC").color(dim),
                ),
        );
        if !self.picker.menu {
            input.request_focus();
        }
        if input.changed() {
            action = None;
            self.picker.message.clear();
        }
        text(
            731.,
            28.,
            Align2::RIGHT_CENTER,
            12.3,
            "Up to 3 on Root",
            dim,
        );
        text(19., 64., Align2::LEFT_CENTER, 11., "Preview", dim);
        self.sync(app, ui.ctx(), None);
        if self.current.is_empty() {
            let card = rect(12., 76., 726., 36.);
            p.rect_filled(card, 10., tile.gamma_multiply(0.55));
            p.rect_stroke(
                card,
                10.,
                Stroke::new(0.5 * scale, dim.gamma_multiply(0.3)),
                egui::StrokeKind::Inside,
            );
            text(
                375.,
                94.,
                Align2::CENTER_CENTER,
                13.,
                "No widgets on Root",
                dim,
            );
        } else if app.demo && !self.enabled {
            glyph(&p, "schedule", pos(30., 94.), scale, quiet);
            text(51., 94., Align2::LEFT_CENTER, 13.5, "In 15m", quiet);
            text(
                100.,
                94.5,
                Align2::LEFT_CENTER,
                13.75,
                "Switchblade Ranking & Motion Review",
                ink,
            );
            p.rect_filled(rect(628., 82., 103., 24.), 5., tile);
            let rim = Stroke::new(scale, ink);
            p.rect_stroke(rect(646., 91., 7., 6.), 1., rim, egui::StrokeKind::Inside);
            p.line_segment([pos(655., 92.), pos(655., 96.)], rim);
            text(688., 94., Align2::CENTER_CENTER, 12.5, "Join Meet", ink);
        } else {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(rect(12., 76., 726., 36.)),
                |ui| {
                    let _ = self.show(ui, true);
                },
            );
        }
        p.line_segment(
            [pos(12., 116.), pos(738., 116.)],
            Stroke::new(scale, selected),
        );
        let draft = !self.ticker.is_empty();
        let ticker = symbol(&self.ticker);
        if draft && ticker.is_none() {
            text(
                375.,
                243.,
                Align2::CENTER_CENTER,
                16.,
                "Enter a ticker symbol",
                ink,
            );
            text(
                375.,
                267.,
                Align2::CENTER_CENTER,
                13.,
                "Try AAPL for Apple or BTC for Bitcoin.",
                dim,
            );
        }
        let description = ticker.as_deref().map(price_description);
        for (i, &(kind, on)) in self.config.slots.iter().enumerate() {
            let (kind, on, title, detail) = if draft {
                let Some(ticker) = &ticker else {
                    break;
                };
                if i != 0 {
                    break;
                }
                (
                    "price",
                    true,
                    format!("Follow {ticker} on Root"),
                    description.as_deref().unwrap_or_default(),
                )
            } else {
                let title = if kind == "price" {
                    format!("Price · {}", self.config.price)
                } else {
                    name(kind).into()
                };
                (kind, on, title, desc(kind, app.demo))
            };
            let cy = 141. + 42. * i as f32;
            let r = rect(12., cy - 21., 726., 42.);
            let response = ui.interact(r, ui.id().with(("widget-config", i)), Sense::click());
            if draft || i == self.picker.focus {
                p.rect_filled(r, 9., selected);
            } else if !self.picker.menu && response.hovered() {
                p.rect_filled(r, 9., selected.gamma_multiply(0.55));
            }
            if !self.picker.menu && response.clicked() {
                if !draft {
                    self.picker.focus = i;
                }
                action = Some(if draft { Edit::Follow } else { Edit::Toggle });
            }
            let face = if on {
                Color32::from_rgb(35, 60, 140)
            } else if ui.visuals().dark_mode {
                Color32::from_rgb(47, 47, 48)
            } else {
                tile
            };
            p.circle_filled(pos(30., cy), 11. * scale, face);
            p.circle_stroke(
                pos(30., cy),
                10.5 * scale,
                Stroke::new(scale, dim.gamma_multiply(0.45)),
            );
            glyph(
                &p,
                kind,
                pos(30., cy),
                0.77 * scale,
                if on { Color32::WHITE } else { ink },
            );
            let focused = draft || self.picker.focus == i;
            text(
                51.,
                cy - 9.5,
                Align2::LEFT_CENTER,
                14.9,
                &title,
                if focused { bright } else { ink },
            );
            text(
                51.,
                cy + 9.,
                Align2::LEFT_CENTER,
                12.2,
                detail,
                if focused { quiet } else { dim },
            );
            if !draft {
                p.rect_filled(
                    rect(695., cy - 11., 36., 22.),
                    11.,
                    if on {
                        Color32::from_rgb(36, 95, 222)
                    } else {
                        disabled
                    },
                );
                if !on {
                    p.rect_stroke(
                        rect(695., cy - 11., 36., 22.),
                        11.,
                        Stroke::new(scale, dim.gamma_multiply(0.32)),
                        egui::StrokeKind::Inside,
                    );
                }
                let moved = self.picker.switch_kinds[i].replace(kind) != Some(kind);
                let duration = if moved { 0. } else { ui.style().animation_time };
                let progress = ui.ctx().animate_bool_with_time(
                    ui.id().with(("widget-switch", i)),
                    on,
                    duration,
                );
                p.circle_filled(
                    pos(706. + (28. * progress).round() * 0.5, cy),
                    9. * scale,
                    if on {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(157, 160, 166)
                    },
                );
            }
        }
        let hint = if self.picker.message.is_empty() {
            "Root Widgets"
        } else {
            &self.picker.message
        };
        for x in [21., 27.] {
            for y in [433., 439.] {
                p.rect_stroke(
                    rect(x, y, 4., 4.),
                    1.,
                    Stroke::new(scale, dim),
                    egui::StrokeKind::Inside,
                );
            }
        }
        text(39., 438., Align2::LEFT_CENTER, 12., hint, dim);
        let mut right = 731.;
        let mut footer = |label: &str, keys: &[&str]| {
            let end = right;
            for key in keys.iter().rev() {
                let width = match *key {
                    "Enter" => 20.,
                    "Ctrl" => 30.,
                    "Alt" | "Cmd" => 26.,
                    _ => 20.,
                };
                right -= width;
                p.rect_filled(rect(right, 428., width, 20.), 4., disabled);
                if *key == "Enter" {
                    let c = pos(right + width / 2., 438.);
                    let line = |x, y, u, v| {
                        p.line_segment(
                            [c + vec2(x, y) * scale, c + vec2(u, v) * scale],
                            Stroke::new(1.2 * scale, quiet),
                        )
                    };
                    line(5., -4., 5., 1.);
                    line(5., 1., -5., 1.);
                    for y in [-2., 4.] {
                        line(-2., y, -5., 1.);
                    }
                } else {
                    text(
                        right + width / 2.,
                        438.,
                        Align2::CENTER_CENTER,
                        11.5,
                        key,
                        quiet,
                    );
                }
                right -= 4.;
            }
            right -= text(
                right - 2.,
                438.,
                Align2::RIGHT_CENTER,
                12.5,
                label,
                if matches!(label, "Toggle" | "Follow") {
                    ink
                } else {
                    dim
                },
            )
            .width()
                / scale
                + 2.;
            let clicked = ui
                .interact(
                    rect(right, 422., end - right, 30.),
                    ui.id().with(("widget-footer", label)),
                    Sense::click(),
                )
                .clicked();
            right -= 18.;
            clicked
        };
        if !draft || ticker.is_some() {
            let cmd = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            if footer("Actions", &[cmd, "K"]) {
                self.picker.menu_index = 0;
                self.picker.menu = !self.picker.menu;
            }
            if !draft && footer("Reorder", &["Alt", "↑", "↓"]) {
                self.picker.menu_index = if self.picker.focus == 0 { 3 } else { 2 };
                self.picker.menu = true;
            }
            if footer(if draft { "Follow" } else { "Toggle" }, &["Enter"]) {
                action = Some(if draft { Edit::Follow } else { Edit::Toggle });
            }
        }
        if self.picker.menu && menu_was_open {
            let response = egui::Area::new("widget-actions".into())
                .movable(false)
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -38.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let width = if refresh.is_some() { 250. } else { 190. };
                        ui.set_width(width);
                        for (index, &(label, edit)) in menu_actions.iter().enumerate() {
                            if ui
                                .add_sized(
                                    [width, 26.],
                                    egui::Button::selectable(
                                        self.picker.menu_index == index,
                                        label,
                                    ),
                                )
                                .clicked()
                            {
                                action = Some(edit);
                            }
                        }
                    });
                })
                .response;
            if response.clicked_elsewhere() {
                self.picker.menu = false;
            }
        }
        if action == Some(Edit::Refresh) {
            self.refresh_price(app, ui.ctx(), |home, ticker| {
                quotes::refresh(home, ticker, 0).is_ok()
            });
        } else if let Some(edit) = action {
            self.edit(app, edit);
        }
        if std::mem::take(&mut self.picker.select_symbol) {
            use egui::text::{CCursor, CCursorRange};
            input.request_focus();
            let mut state = egui::TextEdit::load_state(ui.ctx(), input.id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(self.ticker.chars().count()),
            )));
            state.store(ui.ctx(), input.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggle_move_follow_and_cancel_preserve_target() {
        let app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        strip.edit(&app, Edit::Toggle);
        assert!(!strip.config.slots[0].1);
        strip.edit(&app, Edit::Down);
        assert_eq!(strip.config.slots[1], ("schedule", false));
        assert_eq!(strip.picker.focus, 1);
        strip.edit(&app, Edit::Toggle);
        assert_eq!(strip.config.slots[1], ("schedule", true));
        strip.ticker = "BTC".into();
        strip.edit(&app, Edit::Follow);
        assert_eq!(strip.config.price, "BTC");
        assert_eq!(strip.config.slots[strip.picker.focus], ("price", true));
        let before = strip.config.clone();
        strip.ticker = "x/y".into();
        strip.edit(&app, Edit::Follow);
        assert_eq!(strip.config, before);
        strip.picker.menu = true;
        assert!(strip.back());
        assert!(strip.back());
        assert!(!strip.back());
        assert!(strip.ticker.is_empty());
    }

    #[test]
    fn first_action_selects_existing_price_for_replacement_and_follows_new_ticker() {
        let mut app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        let ctx = egui::Context::default();
        let key = |key, modifiers| egui::Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let draw = |strip: &mut Strip, app: &mut Launcher, events| {
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| strip.customize(ui, app));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        draw(&mut strip, &mut app, vec![]);
        draw(&mut strip, &mut app, vec![key(Key::K, Modifiers::COMMAND)]);
        draw(&mut strip, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(strip.ticker, "AAPL");
        draw(&mut strip, &mut app, vec![egui::Event::Text("btc".into())]);
        assert_eq!(strip.ticker, "btc");
        draw(&mut strip, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(strip.config.price, "BTC");
        assert_eq!(strip.config.slots[strip.picker.focus], ("price", true));
        assert!(strip.ticker.is_empty());
    }

    #[test]
    fn explicit_refresh_rechecks_provider_visibility_drafts_and_pending_requests() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        let mut strip = Strip {
            enabled: true,
            config: Config::slugs("price:BTC"),
            ..Default::default()
        };
        strip.refresh_price(&app, &ctx, |_, _| panic!("demo refresh"));
        assert!(strip.picker.pending.is_none());
        assert!(!strip.focus_refresh(&app));
        app.demo = false;
        strip.config.slots[0].1 = false;
        assert!(strip.refresh_label(&app).is_none());
        strip.config.slots[0].1 = true;
        strip.ticker = "AAPL".into();
        assert!(strip.refresh_label(&app).is_none());
        strip.ticker.clear();
        assert_eq!(
            strip.refresh_label(&app),
            Some("Refresh via Coinbase / CoinGecko")
        );
        assert!(strip.focus_refresh(&app));
        assert!(strip.picker.menu);
        assert_eq!(strip.picker.menu_index, REFRESH_INDEX);
        assert!(strip.picker.pending.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        strip.refresh_price(&app, &ctx, move |_, ticker| {
            tx.send(ticker.to_string()).unwrap();
            true
        });
        assert!(strip.refresh_label(&app).is_none());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "BTC");
        strip.config.price = "AAPL".into();
        strip.picker.message = "Saved".into();
        let result = &strip.picker.pending.as_ref().unwrap().1;
        assert!(*result.wait());
        strip.finish_price();
        assert_eq!(strip.picker.message, "Saved");
        assert_eq!(strip.refresh_label(&app), Some("Refresh via Yahoo Finance"));
    }

    #[test]
    fn a_space_toggles_once_and_an_invalid_draft_has_no_actions() {
        let mut app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        let ctx = egui::Context::default();
        let key = |key, modifiers| egui::Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let mut draw = |strip: &mut Strip, events| {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(750., 460.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| strip.customize(ui, &mut app));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        draw(&mut strip, vec![]);
        draw(
            &mut strip,
            vec![
                key(Key::Space, Modifiers::NONE),
                egui::Event::Text(" ".into()),
            ],
        );
        assert_eq!(strip.config.slots[0], ("schedule", false));
        assert!(strip.ticker.is_empty());
        let before = strip.config.clone();
        draw(&mut strip, vec![egui::Event::Text("bad/symbol".into())]);
        draw(&mut strip, vec![key(Key::K, Modifiers::COMMAND)]);
        assert!(!strip.picker.menu);
        draw(&mut strip, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(strip.ticker, "bad/symbol");
        assert_eq!(strip.config, before);
        assert!(strip.back());
        draw(&mut strip, vec![egui::Event::Paste(" ".into())]);
        assert_eq!(strip.config, before);
    }

    #[test]
    fn follow_labels_use_local_provider_and_coin_metadata() {
        assert_eq!(price_description("BTC"), "Bitcoin · Crypto · USD");
        assert_eq!(price_description("BCH"), "Bitcoin Cash · Crypto · USD");
        assert_eq!(price_description("BRK-B"), "Market quote · Yahoo Finance");
    }

    #[test]
    fn keyboard_customization_is_local_in_demo() {
        let mut app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        let ctx = egui::Context::default();
        for (k, mods) in [
            (Key::ArrowDown, Modifiers::NONE),
            (Key::Enter, Modifiers::NONE),
            (Key::ArrowUp, Modifiers::ALT),
            (Key::K, Modifiers::COMMAND),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::Enter, Modifiers::NONE),
        ] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(750., 460.))),
                modifiers: mods,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key: k,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: mods,
                    })
                    .to_vec(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| strip.customize(ui, &mut app));
            });
        }
        assert_eq!(strip.config.slots[1], ("weather", true));
        assert_eq!(strip.picker.focus, 1);
        assert!(!strip.picker.menu);
        assert_eq!(strip.picker.message, "Preview only");
    }
}
