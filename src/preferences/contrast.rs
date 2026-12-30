//! Render-only accessibility overrides. The selected tint and slot stay intact.
use super::egui::{self, Color32, Context, Id};

fn active(demo: bool, read: impl FnOnce() -> (bool, bool)) -> bool {
    if demo {
        return false;
    }
    let (increase, reduce) = read();
    increase || reduce
}

#[cfg(all(target_os = "macos", not(test)))]
fn display_preferences() -> (bool, bool) {
    let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
    (
        workspace.accessibilityDisplayShouldIncreaseContrast(),
        workspace.accessibilityDisplayShouldReduceTransparency(),
    )
}

#[cfg(any(not(target_os = "macos"), test))]
fn display_preferences() -> (bool, bool) {
    (false, false)
}

fn id() -> Id {
    Id::new("silex-display-contrast")
}

fn apply(ctx: &Context, enabled: bool) -> Option<Color32> {
    if enabled {
        // The egui backdrop is one fill. Two native layers with minimum
        // frost and tint are represented by a single opaque background.
        let dark = ctx.style().visuals.dark_mode;
        let ink = if dark { Color32::WHITE } else { Color32::BLACK };
        ctx.data_mut(|data| data.insert_temp(id(), ink));
        Some(if dark { Color32::BLACK } else { Color32::WHITE })
    } else {
        if ink(ctx).is_some() {
            ctx.data_mut(|data| data.remove::<Color32>(id()));
        }
        None
    }
}

pub(crate) fn sync(ctx: &Context, demo: bool) -> Option<Color32> {
    apply(ctx, active(demo, display_preferences))
}

pub(crate) fn ink(ctx: &Context) -> Option<Color32> {
    ctx.data(|data| data.get_temp(id()))
}

fn focused_row_id() -> Id {
    Id::new("silex-assistive-row")
}

/// Egui grants a screen reader's Focus action during widget registration.
/// Track it separately from a click: focusing an item never opens it.
pub(crate) fn requested_focus(response: &egui::Response) -> bool {
    if !response.has_focus()
        || !response.ctx.input(|input| {
            input.has_accesskit_action_request(response.id, egui::accesskit::Action::Focus)
        })
    {
        return false;
    }
    response
        .ctx
        .data_mut(|data| data.insert_temp(focused_row_id(), response.id));
    response.scroll_to_me(None);
    response.ctx.request_repaint();
    true
}

/// Leave a requested row focused across redraws, but transfer focus back
/// before the text edit runs so that the first typed character isn't lost.
pub(crate) fn keep_row_focus(ctx: &Context, search: Id, navigated: bool) -> bool {
    let Some(row) = ctx.data(|data| data.get_temp::<Id>(focused_row_id())) else {
        return false;
    };
    if !ctx.memory(|memory| memory.has_focus(row)) {
        ctx.data_mut(|data| data.remove::<Id>(focused_row_id()));
        return false;
    }
    let resume = navigated
        || ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Paste(_)
                        | egui::Event::PointerButton { pressed: true, .. }
                )
            })
        });
    if resume {
        ctx.data_mut(|data| data.remove::<Id>(focused_row_id()));
        ctx.memory_mut(|memory| memory.request_focus(search));
    }
    !resume
}

/// Preserve the layout of allocate_exact_size and bind assistive clicks to
/// both slot and item. A stale click must never activate a replacement row.
pub(crate) fn item(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    identity: impl std::hash::Hash,
    sense: egui::Sense,
) -> (egui::Rect, egui::Response) {
    let (slot, bounds) = ui.allocate_space(size);
    let mut response = ui.interact(bounds, slot.with(identity), sense);
    response.intrinsic_size = Some(size);
    (ui.layout().align_size_within_rect(size, bounds), response)
}

pub(crate) fn outline(p: &egui::Painter, rect: egui::Rect, radius: f32, color: Color32) {
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(2_f32, color),
        egui::StrokeKind::Inside,
    );
}

#[test]
fn both_macos_options_request_contrast_without_reading_during_demo() {
    assert!(!active(true, || panic!(
        "read display settings during capture"
    )));
    for (increase, reduce) in [(true, true), (true, false), (false, true), (false, false)] {
        assert_eq!(active(false, || (increase, reduce)), increase || reduce);
    }
}

#[test]
fn display_changes_are_reversible_and_follow_the_current_theme() {
    let ctx = Context::default();
    for (visuals, bg, fg) in [
        (egui::Visuals::dark(), Color32::BLACK, Color32::WHITE),
        (egui::Visuals::light(), Color32::WHITE, Color32::BLACK),
    ] {
        ctx.set_visuals(visuals);
        assert_eq!(apply(&ctx, true), Some(bg));
        assert_eq!(ink(&ctx), Some(fg));
        assert_eq!(apply(&ctx, false), None);
        assert_eq!(ink(&ctx), None);
    }
}
