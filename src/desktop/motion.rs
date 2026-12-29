//! Deterministic panel motion. The audit runs the same input and paint path as the window.
use super::{Launcher, Panel, egui};
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct State {
    rows: HashMap<String, Position>,
    alpha: Option<(f64, f32)>,
}
struct Position {
    start: f64,
    from: f32,
    target: f32,
    painted: egui::Rect,
}
impl State {
    pub(super) fn retain_pins(&mut self, pins: &[String]) {
        self.rows.retain(|k, _| pins.contains(k));
    }
    pub(super) fn opacity(&mut self, ctx: &egui::Context, open: bool) -> f32 {
        let now = ctx.input(|i| i.time);
        let goal = if open { 1. } else { 0. };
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
    ) -> egui::Rect {
        let now = ctx.input(|i| i.time);
        let y = r.rect.top();
        let p = self.rows.entry(key.to_owned()).or_insert(Position {
            start: now,
            from: y,
            target: y,
            painted: r.rect,
        });
        if r.dragged() {
            p.painted = r
                .rect
                .translate(egui::vec2(0., r.total_drag_delta().unwrap_or_default().y));
            p.target = p.painted.top();
        } else {
            if p.target != y {
                p.from = p.painted.top();
                p.start = now;
                p.target = y;
            }
            let t = ((now - p.start) / 0.30).clamp(0., 1.) as f32;
            let offset = (p.from - y) * (1. - t) * (1. - t) * (1. + 2. * t);
            p.painted = r.rect.translate(egui::vec2(0., offset));
            if t < 1. && p.from != y {
                ctx.request_repaint();
            }
        }
        p.painted
    }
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
    let mut p = Panel::new(Launcher::new(Default::default(), true));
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
        } else if name == "storage_scan" && n == 5 {
            p.inspector.start_scan_animation(5. / 120.);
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
