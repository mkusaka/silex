//! Presentation preferences and a local dashboard. No system polling on startup.
use super::{Color32, Panel, egui};
use serde_json::json;
use silex::Launcher;
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Studio {
    alpha: u8,
    tint: [u8; 3],
    cards: [bool; 4],
    burst: Option<f64>,
    message: String,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            alpha: 255,
            tint: [15, 15, 16],
            cards: [true; 4],
            burst: None,
            message: String::new(),
        }
    }
}
impl Studio {
    pub(super) fn load(app: &Launcher) -> Self {
        let mut settings = Self::default();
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
    pub(super) fn studio_ui(&mut self, ui: &mut egui::Ui) {
        let style = &mut self.studio;
        let mut chosen = None;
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
            if ui.button("Restore background").clicked() {
                style.tint = Studio::default().tint;
                style.alpha = 255;
            }
        } else {
            ui.heading("Widgets");
            let clock = if self.app.demo {
                "09:41".into()
            } else {
                chrono::Local::now().format("%H:%M").to_string()
            };
            let sections = [
                ("Clock", clock, "timers"),
                ("Applications", "Browse".into(), "app"),
                ("Schedule", "Upcoming".into(), "schedule"),
                ("System", "Monitor".into(), "monitor"),
            ];
            ui.horizontal_wrapped(|ui| {
                for (i, (name, _, _)) in sections.iter().enumerate() {
                    ui.checkbox(&mut style.cards[i], *name);
                }
            });
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                for (i, (title, subtitle, target)) in sections.iter().enumerate() {
                    if style.cards[i]
                        && ui
                            .add_sized(
                                [155., 98.],
                                egui::Button::new(
                                    egui::RichText::new(format!("{title}\n{subtitle}")).size(17.),
                                ),
                            )
                            .clicked()
                    {
                        chosen = Some(*target);
                    }
                }
            });
            ui.ctx().request_repaint_after(Duration::from_secs(15));
        }
        ui.add_space(12.);
        if ui.button("Save").clicked() {
            style.save(&self.app);
        }
        ui.weak(&style.message);
        if let Some(target) = chosen {
            let _ = self.app.set_mode(target);
            self.refresh();
        }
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
