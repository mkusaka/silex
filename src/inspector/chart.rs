//! The storage map shares a single sector boundary between its radial mesh
//! and pointer handling. A gap never resolves to the containing directory.
use super::{Color32, Value, egui, palette, storage_size};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub row: usize,
    pub child: Option<usize>,
}

impl Target {
    pub fn top(row: usize) -> Self {
        Self { row, child: None }
    }
    pub fn item(self, rows: &[Value]) -> Option<&Value> {
        let parent = rows.get(self.row)?;
        match self.child {
            Some(index) if parent["folder"] == true => parent["children"].get(index),
            Some(_) => None,
            None => Some(parent),
        }
    }
}

#[derive(Clone, Copy)]
struct Sector {
    target: Target,
    start: f32,
    end: f32,
}

impl Sector {
    fn radii(&self) -> (f32, f32) {
        if self.target.child.is_some() {
            (112., 149.)
        } else {
            (65., 110.)
        }
    }

    // StorageArc.contains in v0.1.3, solved for the angular inset at r.
    fn inset(&self, r: f32) -> f32 {
        let (inner, outer) = self.radii();
        let span = self.end - self.start;
        if span >= 0.999999 {
            return 0.;
        }
        let gap = ((1. - span) * inner * TAU * 0.5).clamp(0., 1.);
        let corner = (3.25 * gap)
            .min(inner * span * TAU * 0.5 - gap)
            .max(0.01)
            .min((outer - inner) * 0.5);
        let y = (corner - (r - inner).min(outer - r)).max(0.);
        (gap + corner - (corner * corner - y * y).max(0.).sqrt()) / (TAU * r)
    }

    fn contains(&self, offset: egui::Vec2) -> bool {
        let (inner, outer) = self.radii();
        let r = offset.length();
        if !(inner..=outer).contains(&r) {
            return false;
        }
        let t = (offset.x.atan2(-offset.y) / TAU).rem_euclid(1.);
        let inset = self.inset(r);
        t >= self.start + inset && t < self.end - inset
    }

    fn paint(&self, mesh: &mut egui::Mesh, center: egui::Pos2, scale: f32, color: Color32) {
        let (inner, outer) = self.radii();
        let steps = (((self.end - self.start) * TAU * outer / 5.).ceil() as u32).max(2);
        for (layer, r) in [
            inner,
            inner + 0.3,
            inner + 1.,
            inner + 2.,
            inner + 3.25,
            outer - 3.25,
            outer - 2.,
            outer - 1.,
            outer - 0.3,
            outer,
        ]
        .into_iter()
        .enumerate()
        {
            let inset = self.inset(r).min((self.end - self.start) * 0.5);
            for i in 0..=steps {
                let t = self.start
                    + inset
                    + (self.end - self.start - inset * 2.) * i as f32 / steps as f32;
                let n = mesh.vertices.len() as u32;
                mesh.colored_vertex(
                    center + egui::Vec2::angled(t * TAU - FRAC_PI_2) * (r * scale),
                    color,
                );
                if layer > 0 && i > 0 {
                    mesh.add_triangle(n - steps - 2, n - 1, n);
                    mesh.add_triangle(n - steps - 2, n, n - steps - 1);
                }
            }
        }
    }
}

fn sectors(rows: &[Value], total: u64, progress: f32) -> Vec<Sector> {
    let mut out = Vec::new();
    if total == 0 {
        return out;
    }
    let mut start = 0.;
    let span = |v: &Value| (v["bytes"].as_u64().unwrap_or(0) as f64 / total as f64) as f32;
    for (index, row) in rows.iter().take(48).enumerate() {
        let share = span(row);
        if share < 0.012 && row["sector"].is_null() {
            break;
        }
        let width = row["sector"]
            .as_f64()
            .map_or(share * progress, |n| n as f32);
        let end = (start + width).min(1.);
        if end <= start {
            continue;
        }
        let target = Target::top(index);
        out.push(Sector { target, start, end });
        let mut at = start;
        if let Some(children) = row["children"].as_array().filter(|_| row["folder"] == true) {
            for (n, child) in children.iter().enumerate() {
                let child_share = span(child);
                let next = (at + child_share * progress).min(end);
                if child_share < 0.007 || next - at < 0.007 * progress - 1e-6 {
                    break;
                }
                out.push(Sector {
                    target: Target {
                        child: Some(n),
                        ..target
                    },
                    start: at,
                    end: next,
                });
                at = next;
            }
        }
        start = end;
        if start >= 1. {
            break;
        }
    }
    out
}

pub(super) fn storage_chart(
    ui: &mut egui::Ui,
    rows: &[Value],
    total: u64,
    title: &str,
    highlight: Option<usize>,
    progress: f32,
) -> Option<Target> {
    let side = ui.available_width().min(ui.available_height()).max(1.);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    if side < 64. || total == 0 {
        return None;
    }
    let painter = ui.painter_at(rect);
    let radius = side * 0.435;
    let scale = radius / 149.;
    let center = rect.center() - egui::vec2(0., side * 0.057);
    let arcs = sectors(rows, total, progress);
    let hover = response
        .hover_pos()
        .and_then(|p| arcs.iter().find(|arc| arc.contains((p - center) / scale)))
        .map(|arc| arc.target);
    let mut mesh = egui::Mesh::default();
    for arc in &arcs {
        let mut color = palette(arc.target.row);
        if let Some(n) = arc.target.child {
            color = color.lerp_to_gamma(Color32::BLACK, 0.10 + (n % 2) as f32 * 0.11);
        }
        arc.paint(&mut mesh, center, scale, color);
        if arc.target.child.is_none() && hover.map(|h| h.row).or(highlight) == Some(arc.target.row)
        {
            let steps = ((arc.end - arc.start) * TAU * radius / 4.).ceil().max(1.) as usize;
            let points = (0..=steps)
                .map(|j| {
                    let angle = arc.start * TAU - FRAC_PI_2
                        + 0.03
                        + ((arc.end - arc.start) * TAU - 0.06).max(0.) * j as f32 / steps as f32;
                    center + egui::Vec2::angled(angle) * (65. - 4.) * scale
                })
                .collect();
            painter.line(points, egui::Stroke::new(2.5_f32, color));
        }
    }
    if !mesh.vertices.is_empty() {
        painter.add(mesh);
    }
    let item = hover.and_then(|target| target.item(rows));
    let name = item.and_then(|v| v["name"].as_str()).unwrap_or(title);
    let size = storage_size(item.and_then(|v| v["bytes"].as_u64()).unwrap_or(total));
    if item.is_some() {
        response.clone().on_hover_text(format!("{name}   {size}"));
    }
    painter.text(
        center - egui::vec2(0., 7.),
        egui::Align2::CENTER_CENTER,
        size,
        egui::FontId::proportional((radius * 0.136).min(20.)),
        Color32::WHITE,
    );
    painter.text(
        center + egui::vec2(0., 17.),
        egui::Align2::CENTER_CENTER,
        name.chars().take(14).collect::<String>(),
        egui::FontId::proportional((radius * 0.087).min(13.)),
        Color32::LIGHT_GRAY,
    );
    hover.filter(|_| response.clicked_by(egui::PointerButton::Primary))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distinct_targets_respect_empty_rings_hub_and_unreported_space() {
        let rows = [
            json!({"bytes":50,"name":"A","folder":true,"children":[{"name":"C","bytes":30,"folder":false}]}),
            json!({"bytes":50,"name":"B","folder":false}),
        ];
        let arcs = sectors(&rows, 100, 1.);
        let hit = |x, y| {
            arcs.iter()
                .find(|arc| arc.contains(egui::vec2(x, y)))
                .map(|arc| arc.target)
        };
        assert_eq!(hit(85., 0.), Some(Target::top(0)));
        assert_eq!(
            hit(120., 0.),
            Some(Target {
                row: 0,
                child: Some(0)
            })
        );
        assert_eq!(hit(-85., 0.), Some(Target::top(1)));
        for (x, y) in [
            (-126., 0.),
            (0., 0.),
            (0., -82.),
            (0., -212.),
            (111., 0.),
            (12., 129.),
        ] {
            assert_eq!(hit(x, y), None);
        }
        let mut mesh = egui::Mesh::default();
        for arc in arcs {
            arc.paint(&mut mesh, egui::Pos2::ZERO, 1., Color32::WHITE);
        }
        assert!(mesh.is_valid() && !mesh.indices.is_empty());
    }

    #[test]
    fn narrow_tails_and_rounded_tips_are_not_pointer_targets() {
        let rows = [
            json!({"bytes":500,"folder":true,"children":[{"bytes":6}]}),
            json!({"bytes":494}),
            json!({"bytes":6}),
        ];
        let arcs = sectors(&rows, 1000, 1.);
        assert_eq!(arcs.len(), 2);
        let hit = |x, y| arcs.iter().any(|a| a.contains(egui::vec2(x, y)));
        assert!(!hit(1.2, -65.));
        assert!(hit(1.2, -90.));
        assert!(!hit(-2., -90.));
    }

    #[test]
    fn nested_paths_must_resolve_both_components_from_the_same_report() {
        let target = Target {
            row: 0,
            child: Some(0),
        };
        let rows = |dir: &str, file: &str| {
            [json!({"name":dir,"folder":true,"children":[{"name":file,"folder":false}]})]
        };
        let valid = rows("Parent", "Document");
        let path = target.path("Fixture", &valid).unwrap();
        assert_eq!(
            std::path::Path::new(&path),
            std::path::Path::new("Fixture")
                .join("Parent")
                .join("Document")
        );
        for bad in [
            rows("..", "file"),
            rows("dir", ".."),
            rows("dir", "sub/file"),
            rows("dir", "\n"),
        ] {
            assert!(target.path("Fixture", &bad).is_none());
        }
        assert!(target.path("Fixture", &[]).is_none());
    }
}
