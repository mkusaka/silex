//! Resolution-independent forecast symbols and temperature ranges.
use super::{Color32, Value, egui};
use egui::{Painter, Pos2, Stroke, vec2};

pub(super) fn icon(p: &Painter, center: Pos2, code: &Value, night: bool, scale: f32, ink: Color32) {
    let Some(n) = code.as_u64() else { return };
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = Stroke::new(1.55 * scale, ink);
    if n < 2 {
        if night {
            let points = [
                (3., -5.),
                (-1., -5.5),
                (-4., -3.5),
                (-5., 0.),
                (-4., 3.),
                (-1., 5.),
                (2., 5.),
                (5., 2.),
                (2., 2.),
                (-0.5, 0.),
                (-0.5, -3.),
                (3., -5.),
            ];
            p.add(egui::Shape::line(
                points.map(|(x, y)| at(x, y)).into(),
                stroke,
            ));
        } else {
            p.circle_filled(center, 3.25 * scale, ink);
            for i in 0..8 {
                let v = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * scale;
                p.line_segment([center + v * 4.7, center + v * 7.5], stroke);
            }
        }
        return;
    }
    let wet = n >= 45;
    let y = if wet { -1.75 } else { 1. };
    let points = [
        (-3., 3.5),
        (-4.5, 3.),
        (-5.5, 1.5),
        (-5.25, -0.25),
        (-4., -1.25),
        (-2.8, -1.4),
        (-2., -3.),
        (-0.5, -4.),
        (1., -4.),
        (2.5, -3.),
        (3., -1.25),
        (4.5, -0.5),
        (5.5, 1.),
        (5., 2.5),
        (3.5, 3.5),
    ];
    p.add(egui::Shape::closed_line(
        points.map(|(x, dy)| at(x, y + dy)).into(),
        stroke,
    ));
    match n {
        2 if !night => {
            for i in 0..5 {
                let v = egui::Vec2::angled((i as f32 - 3.) * std::f32::consts::FRAC_PI_4) * scale;
                let sun = at(3., -3.);
                p.line_segment([sun + v * 2.9, sun + v * 4.4], stroke);
            }
            p.line_segment([at(2., -4.), at(4., -3.)], stroke);
        }
        45 | 48 => {
            for y in [4., 6.] {
                p.line_segment([at(-4., y), at(4., y)], stroke);
            }
        }
        71 | 73 | 75 | 77 | 85 | 86 => {
            for x in [-3., 0., 3.] {
                p.circle_filled(at(x, 4.75), scale, ink);
            }
        }
        95 | 96 | 99 => {
            p.add(egui::Shape::line(
                vec![at(1., 2.), at(-1.5, 5.), at(1., 5.), at(-1., 8.)],
                stroke,
            ));
        }
        _ if wet => {
            for x in [-2.5, 0., 2.5] {
                p.line_segment([at(x, 3.5), at(x - 1., 6.5)], stroke);
            }
        }
        _ => {}
    }
}

fn temperature_ink(value: f64, imperial: bool) -> Color32 {
    let fahrenheit = if imperial { value } else { value * 1.8 + 32. };
    match (fahrenheit * 10.).round() as i64 {
        ..520 => Color32::from_rgb(165, 180, 202),
        520..620 => Color32::from_rgb(135, 162, 205),
        620..780 => Color32::from_rgb(222, 175, 94),
        _ => Color32::from_rgb(210, 110, 110),
    }
}

pub(super) fn range(
    p: &Painter,
    left: Pos2,
    right: Pos2,
    day: &Value,
    low: f64,
    high: f64,
    imperial: bool,
) -> impl Fn(f64) -> Pos2 + use<> {
    let at = move |value: f64| {
        left.lerp(
            right,
            ((value - low) / (high - low).max(1.)).clamp(0., 1.) as f32,
        )
    };
    p.rect_filled(
        egui::Rect::from_min_max(left - vec2(0., 2.), right + vec2(0., 2.)),
        2.,
        Color32::from_gray(46),
    );
    if let (Some(lo), Some(hi)) = (day["min"].as_f64(), day["max"].as_f64()) {
        let start = at(lo).x.min(right.x - 4.);
        let end = at(hi).x.max(start + 4.);
        let cold = temperature_ink(lo, imperial);
        let warm = temperature_ink(hi, imperial);
        let a = egui::pos2(start + 2., left.y);
        let b = egui::pos2(end - 2., left.y);
        p.circle_filled(a, 2., cold);
        p.circle_filled(b, 2., warm);
        let mut mesh = egui::Mesh::default();
        for (point, color) in [(a, cold), (b, warm)] {
            for dy in [-2., 2.] {
                mesh.colored_vertex(point + vec2(0., dy), color);
            }
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(mesh);
    }
    at
}

#[test]
fn color_bands_follow_physical_temperature_across_units() {
    for fahrenheit in [52., 62., 78.] {
        let color = temperature_ink(fahrenheit, true);
        assert_ne!(color, temperature_ink(fahrenheit - 0.1, true));
        assert_eq!(color, temperature_ink((fahrenheit - 32.) / 1.8, false));
    }
}
