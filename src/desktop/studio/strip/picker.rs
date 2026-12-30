//! Layout and controls for the seven configurable Root slots.
use super::*;
use egui::{Modifiers, Pos2, RichText};

#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Toggle,
    Up,
    Down,
    Price,
    Follow,
}
#[derive(Default, Clone)]
pub(super) struct Picker {
    focus: usize,
    menu: bool,
    message: String,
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
            p.circle_stroke(pt(3., -3.), 3. * s, stroke);
            for (x, y, r) in [(-4., 2., 2.8), (-1., 1., 4.), (3., 2., 2.8)] {
                p.circle_filled(pt(x, y), r * s, ink);
            }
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
fn desc(kind: &str) -> &'static str {
    match kind {
        "schedule" => "Your next meeting in the next 30 minutes, with Join",
        "weather" => "Save a city in Weather · Optional 15-minute refresh",
        "clipboard" => "Open the clipboard history",
        "opencode" => "Start a chat or resume it privately for five minutes",
        "timer" => "Active countdown with one-click Pause",
        "now_playing" => "Current track with Play / Pause",
        _ => "Type a stock or crypto symbol above to change it",
    }
}
impl Strip {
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
    fn edit(&mut self, app: &Launcher, edit: Edit) {
        self.picker.menu = false;
        let i = self.picker.focus;
        let mut next = self.clone();
        match edit {
            Edit::Toggle => {
                next.config.slots[i].1 = !next.config.slots[i].1;
            }
            Edit::Price => {
                self.ticker.clone_from(&self.config.price);
                return;
            }
            Edit::Follow => {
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
                Color32::from_gray(227),
                Color32::from_rgb(147, 153, 165),
                Color32::from_gray(37),
                Color32::from_gray(56),
                Color32::from_gray(82),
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
        }
        if !self.picker.menu {
            if key(Modifiers::NONE, Key::Enter) {
                action = Some(if self.ticker.is_empty() {
                    Edit::Toggle
                } else {
                    Edit::Follow
                });
            }
            if self.ticker.is_empty() {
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
                if key(Modifiers::NONE, Key::Home) {
                    self.picker.focus = 0;
                }
                if key(Modifiers::NONE, Key::End) {
                    self.picker.focus = last;
                }
            }
        }
        let input = ui.put(
            rect(48., 11., 530., 34.),
            egui::TextEdit::singleline(&mut self.ticker)
                .char_limit(13)
                .font(FontId::proportional(19. * scale))
                .frame(false)
                .hint_text(
                    RichText::new("Follow a stock or crypto symbol, like AAPL or BTC").color(dim),
                ),
        );
        if !self.picker.menu {
            input.request_focus();
        }
        if input.changed() {
            self.picker.message.clear();
        }
        text(731., 28., Align2::RIGHT_CENTER, 12., "Up to 3 on Root", dim);
        text(19., 64., Align2::LEFT_CENTER, 11., "Preview", dim);
        self.sync(app, ui.ctx(), None);
        if self.current.is_empty() {
            text(
                375.,
                94.,
                Align2::CENTER_CENTER,
                13.,
                "No widgets on Root",
                dim,
            );
        } else if app.demo && !self.enabled {
            glyph(&p, "schedule", pos(30., 94.), scale, dim);
            text(51., 94., Align2::LEFT_CENTER, 13., "In 15m", dim);
            text(
                100.,
                94.,
                Align2::LEFT_CENTER,
                13.,
                "Switchblade Ranking & Motion Review",
                ink,
            );
            p.rect_filled(rect(628., 82., 103., 24.), 5., tile);
            text(679., 94., Align2::CENTER_CENTER, 12., "Join Meet", ink);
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
                    "Market quote · USD",
                )
            } else {
                let title = if kind == "price" {
                    format!("Price · {}", self.config.price)
                } else {
                    name(kind).into()
                };
                (kind, on, title, desc(kind))
            };
            let cy = 141. + 42. * i as f32;
            let r = rect(12., cy - 21., 726., 42.);
            let response = ui.interact(r, ui.id().with(("widget-config", i)), Sense::click());
            if draft || i == self.picker.focus || response.hovered() {
                p.rect_filled(r, 9., selected);
            }
            if response.clicked() {
                if !draft {
                    self.picker.focus = i;
                }
                action = Some(if draft { Edit::Follow } else { Edit::Toggle });
            }
            let face = if on {
                Color32::from_rgb(40, 68, 139)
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
                scale,
                if on { Color32::WHITE } else { ink },
            );
            text(51., cy - 9., Align2::LEFT_CENTER, 14., &title, ink);
            text(51., cy + 9., Align2::LEFT_CENTER, 12., detail, dim);
            if !draft {
                p.rect_filled(
                    rect(695., cy - 11., 36., 22.),
                    11.,
                    if on {
                        Color32::from_rgb(42, 93, 235)
                    } else {
                        disabled
                    },
                );
                let progress = ui
                    .ctx()
                    .animate_bool(ui.id().with(("widget-switch", kind)), on);
                p.circle_filled(
                    pos(706. + 14. * progress, cy),
                    9. * scale,
                    if on {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(164)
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
                let width = key.chars().count() as f32 * 6.2 + 11.;
                right -= width;
                p.rect_filled(rect(right, 428., width, 20.), 4., selected);
                text(
                    right + width / 2.,
                    438.,
                    Align2::CENTER_CENTER,
                    11.,
                    key,
                    ink,
                );
                right -= 4.;
            }
            right -=
                text(right - 2., 438., Align2::RIGHT_CENTER, 12., label, dim).width() / scale + 2.;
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
                self.picker.menu = !self.picker.menu;
            }
            if !draft && footer("Reorder", &["Alt", "↑", "↓"]) {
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
                        ui.set_width(190.);
                        if draft {
                            if ui.button("Follow price").clicked() {
                                action = Some(Edit::Follow);
                            }
                        } else {
                            for (label, edit) in [
                                ("Toggle widget", Edit::Toggle),
                                ("Move up", Edit::Up),
                                ("Move down", Edit::Down),
                                ("Change price symbol", Edit::Price),
                            ] {
                                if ui.button(label).clicked() {
                                    action = Some(edit);
                                }
                            }
                        }
                    });
                })
                .response;
            if response.clicked_elsewhere() {
                self.picker.menu = false;
            }
        }
        if let Some(edit) = action {
            self.edit(app, edit);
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
    fn keyboard_customization_is_local_in_demo() {
        let mut app = Launcher::new(Default::default(), true);
        let mut strip = Strip::load(&app);
        let ctx = egui::Context::default();
        for (k, mods) in [
            (Key::ArrowDown, Modifiers::NONE),
            (Key::Enter, Modifiers::NONE),
            (Key::ArrowUp, Modifiers::ALT),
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
        assert_eq!(strip.config.slots[0], ("weather", true));
        assert_eq!(strip.picker.focus, 0);
        assert_eq!(strip.picker.message, "Preview only");
    }
}
