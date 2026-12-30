//! Deterministic panel motion. The audit runs the same input and paint path as the window.
mod glide;
mod sections;
use super::{Launcher, Panel, egui};
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct State {
    rows: HashMap<String, Position>,
    headings: [sections::Section; 2],
    heading_top: f32,
    list_top: f32,
    alpha: Option<(f64, f32)>,
    pub(super) headless: bool,
}
struct Position {
    glide: glide::Glide,
    painted: egui::Rect,
    relative_y: f32,
    lift: sections::Lift,
}
impl State {
    pub(super) fn reset_list(&mut self) {
        self.rows.clear();
        self.headings = Default::default();
    }

    pub(super) fn list_start(&mut self, ui: &egui::Ui) {
        self.list_top = ui.cursor().top();
    }

    pub(super) fn header(&mut self, ui: &mut egui::Ui, rows: &[super::Row], pins: usize) {
        self.rows
            .retain(|key, _| rows.iter().any(|row| &row.key == key));
        let slot = header_slot(ui);
        self.heading_top = slot.top();
        self.heading(ui, 0, (pins > 0).then_some(0.), 0.);
        if pins == 0 || pins == rows.len() {
            self.heading(ui, 1, (pins == 0).then_some(0.), 0.);
        }
    }

    pub(super) fn suggestions(&mut self, ui: &mut egui::Ui) {
        let slot = header_slot(ui);
        // Scroll movement is immediate. Only the layout change creates a spring.
        let scroll = (ui.clip_rect().top() - self.list_top).max(0.);
        self.heading(ui, 1, Some(slot.top() + scroll - self.heading_top), scroll);
    }

    fn heading(&mut self, ui: &egui::Ui, index: usize, target: Option<f32>, scroll: f32) {
        let now = ui.input(|i| i.time);
        let Some((y, alpha, moving)) =
            self.headings[index].sample(target, now, ui.style().animation_time <= 0.)
        else {
            return;
        };
        if moving {
            ui.ctx().request_repaint();
        }
        let mut clip = ui.clip_rect();
        if moving && scroll.abs() < 1. {
            clip.min.y = self.heading_top;
        }
        let text = if index == 0 {
            "  Pinned"
        } else {
            "  Suggestions"
        };
        let ink = egui::Color32::from_rgb(154, 166, 188).gamma_multiply(alpha);
        ui.ctx()
            .layer_painter(ui.layer_id())
            .with_clip_rect(clip)
            .text(
                egui::pos2(ui.min_rect().left(), self.heading_top + y - scroll),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional(13.),
                ink,
            );
    }
    pub(super) fn opacity(&mut self, ctx: &egui::Context, open: bool) -> f32 {
        let now = ctx.input(|i| i.time);
        let goal = if open { 1. } else { 0. };
        // Headless captures still animate pin placement, but the actions
        // popover must already be legible on its first frame.
        if self.headless || ctx.style().animation_time <= 0. {
            self.alpha = Some((now, goal));
            return goal;
        }
        let (last, value) = self.alpha.get_or_insert((now, goal));
        let delta = ((now - *last) * 15.).clamp(0., 0.25) as f32;
        *last = now;
        *value += (goal - *value).clamp(-delta, delta);
        if (*value - goal).abs() < 0.0001 {
            *value = goal
        } else {
            ctx.request_repaint();
        }
        *value
    }
    pub(super) fn place(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        r: &egui::Response,
    ) -> (egui::Rect, bool, f32) {
        let now = ctx.input(|i| i.time);
        let reduced = ctx.style().animation_time <= 0.;
        let y = r.rect.top() - self.list_top;
        let p = self.rows.entry(key.to_owned()).or_insert_with(|| Position {
            glide: glide::Glide::at(y),
            painted: r.rect,
            relative_y: y,
            lift: Default::default(),
        });
        let drag = r
            .dragged()
            .then(|| r.total_drag_delta().unwrap_or_default().y);
        let (offset, moving) = p.glide.place(now, p.relative_y, y, drag, reduced);
        p.painted = r.rect.translate(egui::vec2(0., offset));
        p.relative_y = y + offset;
        let lift = p.lift.sample(r.dragged(), now, reduced);
        if moving || (lift > 0. && !r.dragged()) {
            ctx.request_repaint();
        }
        (p.painted, moving, lift)
    }
}

#[test]
fn popover_snaps_on_capture_and_reduced_motion_without_resuming_a_fade() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    assert_eq!(state.opacity(&ctx, false), 0.);
    assert_eq!(state.opacity(&ctx, true), 0.);
    state.headless = true;
    assert_eq!(state.opacity(&ctx, true), 1.);
    state.headless = false;
    assert_eq!(state.opacity(&ctx, true), 1.);
    ctx.style_mut(|style| style.animation_time = 0.);
    assert_eq!(state.opacity(&ctx, false), 0.);
    assert_eq!(state.opacity(&ctx, true), 1.);
}

fn header_slot(ui: &mut egui::Ui) -> egui::Rect {
    ui.add_visible(
        false,
        egui::Label::new(egui::RichText::new("  Suggestions").size(13.)),
    )
    .rect
}

impl Panel {
    pub(super) fn reorder(&mut self, from: usize, to: usize) -> Result<(), String> {
        let a = &self.rows.get(from).ok_or("Missing source")?.key;
        let b = &self.rows.get(to).ok_or("Missing target")?.key;
        self.app.move_pin(a, b)?;
        self.refresh();
        self.selected = to;
        Ok(())
    }
}
const NAMES: [&str; 7] = [
    "popover_open",
    "popover_close",
    "mode_switch",
    "scroll_down",
    "pin_reorder",
    "pin_drag",
    "storage_scan",
];
fn frame(
    panel: &mut Panel,
    ctx: &egui::Context,
    tick: u32,
    events: Vec<egui::Event>,
) -> Result<(), String> {
    let input = egui::RawInput {
        time: Some(f64::from(tick) / 120.),
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(750., 460.),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| panel.draw(ctx));
    let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
    if meshes.is_empty()||meshes.iter().any(|m|!m.clip_rect.is_finite()||matches!(&m.primitive,egui::epaint::Primitive::Mesh(mesh) if mesh.vertices.iter().any(|v| !v.pos.is_finite()))){
        return Err("missing or invalid draw geometry".into());
    }
    Ok(())
}
fn audit(name: &str, verbose: bool) -> Result<(), String> {
    let ctx = egui::Context::default();
    super::fonts::configure(&ctx);
    let mut p = Panel::new(Launcher::demo_catalog(Default::default(), true));
    let pins = name.starts_with("pin_");
    let mut key = String::new();
    if pins {
        for r in p.rows.iter().take(3).rev() {
            p.app.pin(&r.key, true)?;
        }
        p.refresh();
        key = p.rows[0].key.clone();
    }
    p.actions = name == "popover_close";
    if name == "scroll_down" {
        p.selected = 4;
    }
    if name == "storage_scan" {
        p.app.set_mode("storage")?;
        p.inspector.start_scan_animation(5. / 120.);
    }
    frame(&mut p, &ctx, 0, vec![])?;
    let origin = if pins {
        p.motion
            .rows
            .get(&key)
            .ok_or("pin not visible")?
            .painted
            .center()
    } else {
        egui::Pos2::ZERO
    };
    let frames = match name {
        "popover_open" => {
            p.actions = true;
            9
        }
        "popover_close" => {
            p.actions = false;
            8
        }
        "mode_switch" => {
            p.app.set_mode("clipboard")?;
            p.refresh();
            1
        }
        "scroll_down" => 1,
        "pin_reorder" => {
            p.reorder(0, 2)?;
            38
        }
        "pin_drag" => 70,
        "storage_scan" => 213,
        _ => return Err(format!("unknown scenario {name}")),
    };
    let mut last = match name {
        "popover_close" => 1.,
        _ => 0.,
    };
    let mut peak = 0f32;
    let mut reversals = 0;
    let mut settled = 0;
    for n in 1..=frames {
        let mut events = vec![];
        if name == "pin_drag" {
            let pos = origin + egui::vec2(0., (n as f32 - 2.).clamp(0., 20.) * 4.);
            events.push(egui::Event::PointerMoved(pos));
            if n == 2 || n == 23 {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: n == 2,
                    modifiers: Default::default(),
                });
            }
        } else if name == "scroll_down" {
            p.search_view.restore(&silex::dev_session::Snapshot {
                scroll: 3600,
                selected: 4,
                ..Default::default()
            });
        }
        frame(&mut p, &ctx, n, events)?;
        let now = match name {
            "popover_open" | "popover_close" => p.motion.alpha.ok_or("no action strip")?.1,
            "storage_scan" if n < 5 => 0.,
            "storage_scan" => p.inspector.scan_progress(f64::from(n) / 120.),
            "pin_drag" | "pin_reorder" => p.motion.rows[&key].painted.center().y - origin.y,
            _ => 0.,
        };
        let diff = now - last;
        if (if name == "popover_close" { -diff } else { diff }) < -0.01 {
            reversals += 1;
        }
        if diff.abs() > 0.0001 {
            settled = n;
        }
        peak = peak.max(diff.abs());
        if verbose {
            println!("  {n:>3}  value={now:.4}  delta={diff:.4}");
        }
        last = now;
    }
    let ok = match name {
        "popover_close" => last <= 0.08 && peak > 0.,
        "popover_open" | "storage_scan" => last >= 0.999 && peak > 0.,
        "scroll_down" => {
            let mut snap = silex::dev_session::Snapshot::default();
            p.search_view.capture(&mut snap, "", p.selected);
            snap.selected == 4 && snap.scroll == 3600
        }
        "mode_switch" => p.app.mode == "clipboard",
        _ => p.rows[2].key == key && (last - 80.).abs() < 0.1 && peak > 0.5 && peak < 10.,
    } && reversals == 0;
    println!(
        "{name:>16}  {frames:>6}  {:>9.1}  {peak:>8.3}  {reversals:>3}  {}",
        f64::from(settled.max(1)) * 1000. / 120.,
        if ok { "PASS" } else { "FAIL" }
    );
    if ok {
        Ok(())
    } else {
        Err(format!("{name} did not settle as expected (final {last})"))
    }
}
pub fn run(target: &str) -> Result<(), String> {
    println!(
        "Silex 120 Hz motion audit (egui mesh)\n        scenario  frames  settle_ms  max_step  rev  status"
    );
    if target == "all" || target.is_empty() {
        for name in NAMES {
            audit(name, false)?;
        }
        Ok(())
    } else {
        audit(target, true)
    }
}
#[test]
fn all_panel_transitions() {
    run("all").unwrap();
    assert!(run("unknown").is_err());
}
