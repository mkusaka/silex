//! A short-lived, non-activating viewport for native celebrations. No changes
//! to the launcher's visibility, focus, input handling or window level.
use eframe::egui::{self, ViewportBuilder, ViewportCommand, ViewportId};
use std::time::Duration;
use wgpu::TextureFormat;

// egui reports monitor size but no global monitor origin. A detached
// overlay at (0, 0) is only appropriate if that area contains the launcher.
fn monitor(info: &egui::ViewportInfo) -> Option<egui::Vec2> {
    let size = info.monitor_size?;
    let rect = info.outer_rect.or(info.inner_rect)?;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    (info.minimized != Some(true)
        && screen.is_positive()
        && screen.is_finite()
        && rect.is_positive()
        && screen.contains_rect(rect))
    .then_some(size)
}

fn window(size: egui::Vec2) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Silex Confetti")
        .with_position(egui::Pos2::ZERO)
        .with_inner_size(size)
        .with_decorations(false)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_drag_and_drop(false)
        .with_transparent(true)
        .with_mouse_passthrough(true)
        .with_active(false)
        .with_always_on_top()
}

fn next_frame(t: f32, reduced: bool) -> Option<Duration> {
    let left = super::lifetime(reduced) - t;
    if !t.is_finite() || t < 0.0 || left <= 0.0 {
        return None;
    }
    let delay = if reduced && t >= 0.2 && left > 0.4 {
        left - 0.4
    } else {
        left.min(0.016)
    };
    Some(Duration::from_secs_f32(delay))
}

pub(in super::super) fn paint(
    ctx: &egui::Context,
    start: f64,
    seed: u64,
    reduced: bool,
    format: TextureFormat,
) -> bool {
    // winit cannot guarantee a non-activating window on X11 or Wayland.
    if !cfg!(any(windows, target_os = "macos")) {
        return false;
    }
    present(ctx, start, seed, reduced, format)
}

fn present(
    ctx: &egui::Context,
    start: f64,
    seed: u64,
    reduced: bool,
    format: TextureFormat,
) -> bool {
    if ctx.embed_viewports() || ctx.viewport_id() != ViewportId::ROOT {
        return false;
    }
    let (size, now) = ctx.input(|i| (monitor(i.viewport()), i.time));
    let Some(size) = size else {
        return false;
    };
    let age = (now - start) as f32;
    if next_frame(age, reduced).is_none() {
        return false;
    }
    let id = ViewportId::from_hash_of(("silex.confetti", seed, start.to_bits()));
    let stopped = egui::Id::new("silex.confetti.dismissed");
    // The owner drops the viewport and GPU resources at the deadline even
    // if the OS stops delivering frames to the child.
    ctx.request_repaint_after(Duration::from_secs_f32(super::lifetime(reduced) - age));
    if ctx.data(|d| d.get_temp::<ViewportId>(stopped)) == Some(id) {
        return true;
    }
    ctx.show_viewport_deferred(id, window(size), move |child, class| {
        if class != egui::ViewportClass::Deferred || child.viewport_id() != id {
            return;
        }
        let (elapsed, cancel) = child.input(|i| {
            let info = i.viewport();
            (
                (i.time - start) as f32,
                info.close_requested()
                    || info.focused == Some(true)
                    || info.minimized == Some(true)
                    || info.monitor_size.is_some_and(|s| s != size)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::PointerButton { .. })),
            )
        });
        // A compositor that ignored pass-through or activation hints should
        // lose the overlay immediately. Never reactivate or hide the root.
        if !cancel && let Some(delay) = next_frame(elapsed, reduced) {
            super::paint(child, elapsed, seed, reduced, format, false);
            child.request_repaint_after(delay);
        } else {
            child.data_mut(|d| d.insert_temp(stopped, id));
            child.send_viewport_cmd(ViewportCommand::Visible(false));
            child.send_viewport_cmd(ViewportCommand::Close);
            child.request_repaint_of(ViewportId::ROOT);
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> egui::RawInput {
        let mut input = egui::RawInput {
            time: Some(10.0),
            ..Default::default()
        };
        let root = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        root.monitor_size = Some(egui::vec2(1920., 1080.));
        root.outer_rect = Some(egui::Rect::from_min_size(
            egui::pos2(100., 120.),
            egui::vec2(750., 460.),
        ));
        input
    }

    #[test]
    fn embedded_or_unlocated_overlays_fall_back_inline() {
        let ctx = egui::Context::default();
        let draw = |ctx: &egui::Context| {
            assert!(!present(ctx, 10., 8, false, TextureFormat::Rgba8Unorm));
        };
        ctx.set_embed_viewports(true);
        let _ = ctx.run(fixture(), draw);
        ctx.set_embed_viewports(false);
        let mut missing = fixture();
        missing
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .monitor_size = None;
        let _ = ctx.run(missing, draw);
        let mut other = fixture();
        let info = other.viewports.get_mut(&ViewportId::ROOT).unwrap();
        info.outer_rect = info.outer_rect.map(|r| r.translate(egui::vec2(-1920., 0.)));
        let _ = ctx.run(other, draw);
    }

    #[test]
    fn deferred_window_is_transparent_and_closes_only_itself() {
        for (time, focused) in [(10.5, true), (16.0, false)] {
            let ctx = egui::Context::default();
            ctx.set_embed_viewports(false);
            let output = ctx.run(fixture(), |ctx| {
                assert!(present(ctx, 10., 42, false, TextureFormat::Rgba8Unorm));
            });
            let (&id, overlay) = output
                .viewport_output
                .iter()
                .find(|(id, _)| **id != ViewportId::ROOT)
                .unwrap();
            let opts = &overlay.builder;
            assert_eq!(opts.inner_size, Some(egui::vec2(1920., 1080.)));
            assert_eq!(opts.transparent, Some(true));
            assert_eq!(opts.active, Some(false));
            assert_eq!(opts.mouse_passthrough, Some(true));
            assert_eq!(opts.decorations, Some(false));
            assert_eq!(opts.taskbar, Some(false));
            assert_eq!(opts.window_level, Some(egui::WindowLevel::AlwaysOnTop));
            let mut input = fixture();
            input.viewport_id = id;
            input.time = Some(time);
            let child = input.viewports.entry(id).or_default();
            child.parent = Some(ViewportId::ROOT);
            child.focused = Some(focused);
            let draw = overlay.viewport_ui_cb.as_ref().unwrap();
            let result = ctx.run(input, |ctx| draw(ctx));
            assert!(
                result.viewport_output[&id]
                    .commands
                    .contains(&ViewportCommand::Close)
            );
            assert!(
                result.viewport_output[&ViewportId::ROOT]
                    .commands
                    .is_empty()
            );
        }
    }

    #[test]
    fn reduced_motion_only_animates_the_fades() {
        assert!(next_frame(0., true).unwrap() < Duration::from_millis(20));
        assert!(next_frame(0.3, true).unwrap() > Duration::from_millis(650));
        assert!(next_frame(1.1, true).unwrap() < Duration::from_millis(20));
        assert!(next_frame(1.4, true).is_none());
        assert!(next_frame(5.2, false).is_none());
        assert!(next_frame(f32::NAN, false).is_none());
    }
}
