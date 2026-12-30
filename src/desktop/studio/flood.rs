//! Seeded, frame-independent liquid particles. The GPU field is private to the renderer.
mod generate;
mod gpu;
pub(super) mod overlay;
pub(super) fn release(resources: &mut eframe::egui_wgpu::CallbackResources) {
    resources.remove::<gpu::Resources>();
}
use eframe::{egui, egui_wgpu::Callback};
use wgpu::TextureFormat;

#[derive(Clone, Copy, Debug, Default)]
struct Particle {
    x0: f32,
    y0: f32,
    vx: f32,
    vy: f32,
    radius_pt: f32,
    span_s: f32,
    shape: f32,
    amp: f32,
    film: f32,
    delay_s: f32,
    life_s: f32,
    kind_seed: u32,
}

const DRAG: f32 = 1.8;
fn gravity(height: f32) -> f32 {
    2200. * height / 920.
}
fn flight(x: f32, y: f32, vx: f32, vy: f32, t: f32, height: f32) -> (f32, f32, f32, f32) {
    let d = (-DRAG * t).exp();
    let e = (1. - d) / DRAG;
    let g = gravity(height);
    (
        x + vx * e,
        y + vy * e + g / DRAG * (t - e),
        vx * d,
        vy * d + g * e,
    )
}

#[derive(Clone, Copy, PartialEq)]
struct Stage {
    seed: u64,
    size: [f32; 2],
    reduced: bool,
    format: TextureFormat,
}
struct Frame {
    stage: Stage,
    seconds: f32,
    proof: bool,
    dark: bool,
}
pub(super) fn lifetime(reduced: bool) -> f32 {
    if reduced { 1.4 } else { 5.2 }
}
pub(super) fn paint(
    ctx: &egui::Context,
    seconds: f32,
    seed: u64,
    reduced: bool,
    format: TextureFormat,
    proof: bool,
) {
    let area = ctx.content_rect();
    if !area.is_positive() || (!proof && !(0.0..lifetime(reduced)).contains(&seconds)) {
        return;
    }
    let stage = Stage {
        seed,
        size: if proof {
            [1500., 920.]
        } else {
            area.size().into()
        },
        reduced,
        format,
    };
    let frame = Frame {
        stage,
        seconds,
        proof,
        dark: ctx.style().visuals.dark_mode,
    };
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("confetti"),
    ))
    .add(Callback::new_paint_callback(area, frame));
}

#[test]
fn free_flight_is_independent_of_frame_partition() {
    let (x, y, vx, vy) = flight(42., 0., -115., -450., 0.12, 920.);
    let split = flight(x, y, vx, vy, 0.35, 920.);
    let full = flight(42., 0., -115., -450., 0.47, 920.);
    for (a, b) in [
        (split.0, full.0),
        (split.1, full.1),
        (split.2, full.2),
        (split.3, full.3),
    ] {
        assert!((a - b).abs() < 0.001);
    }
}
