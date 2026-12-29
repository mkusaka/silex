//! Presentation preferences and a local dashboard. No system polling on startup.
mod combos;
mod strip;
use super::{Color32, Panel, egui};
use serde_json::json;
use silex::{Launcher, settings::glass::Fill};
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Studio {
    emoji: combos::Grid,
    strip: strip::Strip,
    alpha: u8,
    tint: [u8; 3],
    cards: [bool; 4],
    slot: u8,
    burst: Option<f64>,
    message: String,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            emoji: Default::default(),
            strip: Default::default(),
            alpha: 255,
            tint: [15, 15, 16],
            cards: [true; 4],
            slot: 1,
            burst: None,
            message: String::new(),
        }
    }
}
impl Studio {
    pub(super) fn load(app: &Launcher) -> Self {
        let mut settings = Self {
            strip: strip::Strip::load(app),
            ..Self::default()
        };
        if !app.demo
            && let Ok(raw) = std::fs::read_to_string(app.home.join("config/studio.json"))
            && let Ok((opacity, color, widgets)) =
                serde_json::from_str::<(u8, [u8; 3], [bool; 4])>(&raw)
        {
            settings.alpha = opacity.max(128);
            settings.tint = color;
            settings.cards = widgets;
        }
        if let Some(preset) = app.options.get("glass.preset").and_then(|v| v.as_str()) {
            (settings.tint, settings.alpha) = match preset {
                "mist" => ([44, 52, 64], 195),
                "obsidian" => ([8, 8, 9], 235),
                "carbon" => ([30, 31, 32], 248),
                "solid" => ([0, 0, 0], 255),
                custom if custom.starts_with("custom") && !app.demo => {
                    settings.slot = custom[6..].parse().unwrap_or(1);
                    Fill::load(&app.home, settings.slot)
                        .map_or(([15, 15, 16], 255), |fill| (fill.tint, fill.alpha.max(128)))
                }
                _ => ([15, 15, 16], 255),
            };
        }
        if app.options.get("appearance").is_some_and(|v| v == "light") {
            settings.tint = [247, 247, 249];
        }
        settings
    }
    fn save(&mut self, app: &Launcher) {
        if app.demo {
            self.message = "Preview only".into();
            return;
        }
        let config = app.home.join("config");
        let body = json!([self.alpha, self.tint, self.cards]).to_string();
        self.message = if silex::private_dir(&config)
            .and_then(|_| silex::save(&config.join("studio.json"), &body))
            .is_ok()
        {
            "Saved"
        } else {
            "Could not save preferences"
        }
        .into();
    }
    pub(super) fn color(&self) -> Color32 {
        let [r, g, b] = self.tint;
        Color32::from_rgba_unmultiplied(r, g, b, self.alpha)
    }
    pub(super) fn celebrate(&mut self, ctx: &egui::Context) {
        self.burst = Some(ctx.input(|i| i.time));
        ctx.request_repaint();
    }
    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        let Some(start) = self.burst else { return };
        let t = (ctx.input(|i| i.time) - start) as f32;
        if t > 2.6 {
            self.burst = None;
            return;
        }
        paint_at(ctx, t, 0, false);
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}
pub(super) fn paint_at(ctx: &egui::Context, t: f32, seed: u32, reduced: bool) {
    let t = if reduced { 0.62 } else { t };
    if t > 2.6 {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("confetti"),
    ));
    let area = ctx.content_rect();
    let colors = [
        [121, 229, 206],
        [255, 187, 113],
        [156, 175, 255],
        [241, 129, 180],
    ];
    for index in 0..144 {
        let i = index + (seed as usize % 2048);
        let dt = t - (i % 11) as f32 * 0.026;
        if dt < 0. {
            continue;
        }
        let sign = if i.is_multiple_of(2) { 1. } else { -1. };
        let origin = if sign > 0. {
            area.left_bottom()
        } else {
            area.right_bottom()
        };
        let vx = sign * (110. + ((i * 421) % 490) as f32);
        let vy = -(470. + ((i * 157) % 510) as f32);
        let pos = origin + egui::vec2(vx * dt, vy * dt + 460. * dt * dt);
        let direction = egui::Vec2::angled((i as f32 + 5.) * dt) * 4.;
        let [r, g, b] = colors[i % 4];
        painter.line_segment(
            [pos - direction, pos + direction],
            egui::Stroke::new(3.0_f32, Color32::from_rgb(r, g, b)),
        );
    }
}
impl Panel {
    pub(super) fn clipboard_draft(&mut self, ctx: &egui::Context) {
        use crate::deck::Draft;
        let Some(draft) = self.deck.draft.take() else {
            return;
        };
        match draft {
            Draft::Snippet(text) => {
                let _ = self.app.set_mode("snippets");
                self.editor.stage_clipboard_text(&self.app, text);
            }
            Draft::Question(text) => {
                let _ = self.app.set_mode("ai");
                self.services.prefill_prompt(&self.app, ctx, &text);
            }
        }
        self.query.clear();
        self.refresh();
    }

    pub(super) fn studio_ui(&mut self, ui: &mut egui::Ui) {
        let style = &mut self.studio;
        if self.app.mode == "glass" {
            ui.heading("Glass Settings");
            ui.label("Launcher background");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut style.tint);
                ui.label("Tint");
            });
            ui.add(egui::Slider::new(&mut style.alpha, 128..=255).text("Opacity"));
            egui::Frame::new()
                .fill(style.color())
                .corner_radius(14.)
                .inner_margin(24.)
                .show(ui, |ui| {
                    ui.set_min_width(245.);
                    ui.heading("Silex");
                    ui.label("Search apps and commands");
                });
            ui.weak("Transparency depends on the window compositor.");
            ui.add_enabled_ui(!self.app.demo, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Custom slot");
                    for slot in 1..=6 {
                        ui.selectable_value(&mut style.slot, slot, slot.to_string());
                    }
                    if ui.button("Load slot").clicked() {
                        if let Some(fill) = Fill::load(&self.app.home, style.slot) {
                            style.tint = fill.tint;
                            style.alpha = fill.alpha.max(128);
                            style.message = "Previewing slot".into();
                        } else {
                            style.message = "No readable slot".into();
                        }
                    }
                    if ui.button("Save to slot").clicked() {
                        style.message = Fill {
                            tint: style.tint,
                            alpha: style.alpha,
                        }
                        .save(&self.app.home, style.slot)
                        .map_or_else(|e| e, |()| "Saved slot".into());
                    }
                });
            });
            if ui.button("Restore background").clicked() {
                style.tint = Studio::default().tint;
                style.alpha = 255;
            }
        } else {
            style.strip.customize(ui, &self.app);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save").clicked() {
                if self.app.mode == "widgets" {
                    style.message = match style.strip.save(&self.app) {
                        Ok(()) => if self.app.demo {
                            "Preview only"
                        } else {
                            "Saved"
                        }
                        .into(),
                        Err(e) => e,
                    };
                } else {
                    style.save(&self.app);
                }
            }
            ui.weak(&style.message);
        });
    }
}
#[test]
fn demo_never_loads_studio_preferences() {
    let a = Launcher::new(Default::default(), true);
    let mut view = Studio::load(&a);
    view.save(&a);
    assert_eq!(view.message, "Preview only");
    assert_eq!(view.color(), Color32::from_rgb(15, 15, 16));
}

#[test]
fn confetti_stops_painting_and_can_restart() {
    let ctx = egui::Context::default();
    let mut view = Studio::default();
    let mut render = |time: f64, begin: bool| {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        ctx.run(input, |c| {
            if begin {
                view.celebrate(c);
            }
            view.paint(c);
        })
        .shapes
        .len()
    };
    let idle = render(1., false);
    assert!(render(2., true) > idle);
    assert!(render(2.6, false) > idle);
    assert_eq!(render(5., false), idle);
    assert_eq!(render(6., false), idle);
    assert!(render(7., true) > idle);
}
