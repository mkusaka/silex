//! Presentation preferences and a local dashboard. No system polling on startup.
mod combos;
mod flood;
mod glass_keys;
mod strip;
use super::{Color32, Panel, egui};
use silex::{Launcher, settings::glass::Fill};
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Studio {
    emoji: combos::Grid,
    strip: strip::Strip,
    alpha: u8,
    tint: [u8; 3],
    under_light: Option<[u8; 3]>,
    contrast_fill: Option<Color32>,
    cards: [bool; 4],
    slot: u8,
    preset: u8,
    applied: [String; 3],
    burst: Option<(f64, u64, bool)>,
    message: String,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            emoji: Default::default(),
            strip: Default::default(),
            alpha: 255,
            tint: [15, 15, 16],
            under_light: None,
            contrast_fill: None,
            cards: [true; 4],
            slot: 1,
            preset: 1,
            applied: Default::default(),
            burst: None,
            message: String::new(),
        }
    }
}
impl Studio {
    pub(super) fn widget_back(&mut self) -> bool {
        self.strip.back()
    }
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
        settings.load_preset(app);
        settings.applied = Self::presentation(app).map(str::to_owned);
        settings
    }
    fn save(&mut self, app: &mut Launcher) {
        use silex::settings::{glass, registry};
        if app.demo {
            self.message = "Preview only".into();
            return;
        }
        let name = glass::preset(&self.preset.to_string());
        let result = if let Some(name) = name {
            registry::save_glass_preset(&app.home, name)
        } else {
            registry::save_studio_fill(
                &app.home,
                Fill {
                    alpha: self.alpha,
                    tint: self.under_light.unwrap_or(self.tint),
                },
                self.cards,
            )
        };
        if let Err(error) = result {
            self.message = error;
            return;
        }
        if let Some(name) = name {
            app.options.insert("glass.preset".into(), name.into());
        } else {
            app.options.remove("glass.preset");
        }
        self.applied = Self::presentation(app).map(str::to_owned);
        self.message = "Saved".into();
    }
    pub(super) fn color(&self) -> Color32 {
        let [r, g, b] = self.tint;
        self.contrast_fill
            .unwrap_or_else(|| Color32::from_rgba_unmultiplied(r, g, b, self.alpha))
    }
    pub(super) fn celebrate(&mut self, ctx: &egui::Context, demo: bool) {
        self.burst = Some((
            ctx.input(|i| i.time),
            if demo {
                DEMO_SEED
            } else {
                getrandom::u64().unwrap_or(DEMO_SEED)
            },
            demo,
        ));
        ctx.request_repaint();
    }
    pub(super) fn present(
        &mut self,
        ctx: &egui::Context,
        state: &eframe::egui_wgpu::RenderState,
        reduced: bool,
    ) {
        if self.burst.is_none() {
            return;
        }
        self.paint(ctx, state.target_format, reduced);
        if self.burst.is_none() {
            flood::release(&mut state.renderer.write().callback_resources);
        }
    }
    pub(super) fn paint(
        &mut self,
        ctx: &egui::Context,
        format: wgpu::TextureFormat,
        reduced: bool,
    ) {
        let Some((start, seed, demo)) = self.burst else {
            return;
        };
        let t = (ctx.input(|i| i.time) - start) as f32;
        let remaining = flood::lifetime(reduced) - t;
        if remaining <= 0. {
            self.burst = None;
            return;
        }
        if !demo && flood::overlay::paint(ctx, start, seed, reduced, format) {
            return;
        }
        flood::paint(ctx, t, seed, reduced, format, false);
        ctx.request_repaint_after(if reduced && t >= 0.2 && remaining > 0.4 {
            Duration::from_secs_f32(remaining - 0.4)
        } else {
            Duration::from_millis(16)
        });
    }
}
const DEMO_SEED: u64 = 0x5357_424c_434e_4654;
pub(super) fn paint_at(
    ctx: &egui::Context,
    t: f32,
    seed: Option<u64>,
    reduced: bool,
    format: wgpu::TextureFormat,
) {
    flood::paint(ctx, t, seed.unwrap_or(DEMO_SEED), reduced, format, true);
}
impl Panel {
    pub(super) fn clipboard_draft(&mut self, ctx: &egui::Context) {
        use crate::deck::Draft;
        let Some(draft) = self.deck.draft.take() else {
            return;
        };
        match draft {
            Draft::Snippet(text) => {
                self.editor.stage_clipboard_text(&self.app, text);
                ctx.request_repaint();
                return;
            }
            Draft::Question(text) => {
                let _ = self.app.set_mode("ai");
                self.services.review_clip(&self.app, ctx, text);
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
                if ui.color_edit_button_srgb(&mut style.tint).changed() {
                    style.under_light = None;
                    style.preset = 0;
                }
                ui.label("Tint");
            });
            if ui
                .add(egui::Slider::new(&mut style.alpha, 128..=255).text("Opacity"))
                .changed()
            {
                style.preset = 0;
            }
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
                            style.under_light = None;
                            style.preset = style.slot + 3;
                            style.tint = fill.tint;
                            style.alpha = fill.alpha.max(128);
                            style.message = "Previewing slot".into();
                        } else {
                            style.message = "No readable slot".into();
                        }
                    }
                    if ui.button("Save to slot").clicked() {
                        style.message = Fill {
                            tint: style.under_light.unwrap_or(style.tint),
                            alpha: style.alpha,
                        }
                        .save(&self.app.home, style.slot)
                        .map_or_else(
                            |e| e,
                            |()| {
                                style.preset = style.slot + 3;
                                "Saved slot".into()
                            },
                        );
                    }
                });
            });
            if ui.button("Restore background").clicked() {
                style.under_light = None;
                style.preset = 1;
                style.tint = Studio::default().tint;
                style.alpha = 255;
            }
        } else {
            style.strip.customize(ui, &mut self.app);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save").clicked() {
                style.save(&mut self.app);
            }
            ui.weak(&style.message);
        });
    }
}
#[test]
fn demo_never_loads_studio_preferences() {
    let mut a = Launcher::new(Default::default(), true);
    let mut view = Studio::load(&a);
    view.save(&mut a);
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
                view.celebrate(c, true);
            }
            view.paint(c, wgpu::TextureFormat::Rgba8Unorm, false);
        })
        .shapes
        .len()
    };
    let idle = render(1., false);
    assert!(render(2., true) > idle);
    assert!(render(2.6, false) > idle);
    assert!(render(5., false) > idle);
    assert_eq!(render(7.3, false), idle);
    assert!(render(8., true) > idle);
}
