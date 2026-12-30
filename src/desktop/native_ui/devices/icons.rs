//! Geometry for endpoint cues on hosts without a system symbol font.
use super::{Device, Kind, bluetooth, egui, glyph};
use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};

fn cue(d: &Device) -> &'static str {
    let name = d.label.to_lowercase();
    match d.kind {
        Kind::Input => "mic",
        Kind::Bluetooth => bluetooth::keywords(&name)
            .split_whitespace()
            .next()
            .unwrap_or("bluetooth"),
        Kind::Output if name.contains("airpods") => "earbuds",
        Kind::Output if name.contains("headphone") || d.transport_keyword() == "bluetooth" => {
            "headphones"
        }
        Kind::Output if name.contains("display") => "display",
        Kind::Output => match d.transport_keyword() {
            "virtual" => "waveform",
            "usb" => "connector",
            "airplay" => "airplay",
            _ => "speaker",
        },
    }
}

pub(super) fn paint(p: &Painter, c: Pos2, d: &Device, color: Color32) {
    let at = |x, y| c + vec2(x, y);
    let stroke = Stroke::new(1.4_f32, color);
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    let outline = |y, w, h, r| {
        p.rect_stroke(
            Rect::from_center_size(at(0., y), vec2(w, h)),
            r,
            stroke,
            StrokeKind::Middle,
        );
    };
    match cue(d) {
        "display" => {
            outline(-1., 12., 8., 1.);
            line(at(0., 3.), at(0., 5.));
            line(at(-3., 5.), at(3., 5.));
        }
        "earbuds" => {
            for s in [-1., 1.] {
                p.circle_filled(at(s * 4., -3.), 2.5, color);
                line(at(s * 2.6, -3.), at(s * 2.6, 5.));
            }
        }
        "headphones" => {
            let arc = (0..=16)
                .map(|i| c + egui::Vec2::angled(-std::f32::consts::PI * i as f32 / 16.) * 6.)
                .collect();
            p.add(egui::Shape::line(arc, stroke));
            for x in [-5., 5.] {
                p.rect_filled(Rect::from_center_size(at(x, 2.), vec2(3., 6.)), 1., color);
            }
        }
        "keyboard" => {
            outline(0., 14., 9., 1.);
            for x in [-4., -1.3, 1.3, 4.] {
                p.circle_filled(at(x, -1.6), 0.8, color);
            }
            line(at(-3., 1.5), at(3., 1.5));
        }
        "mouse" => {
            outline(0., 8., 12., 4.);
            line(at(0., -4.), at(0., -1.));
        }
        "trackpad" => {
            outline(0., 12., 11., 2.);
            line(at(-5., 2.), at(5., 2.));
        }
        "controller" => {
            outline(0., 14., 9., 4.);
            line(at(-5., 0.), at(-1., 0.));
            line(at(-3., -2.), at(-3., 2.));
            for x in [2., 4.] {
                p.circle_filled(at(x, 3. - x), 1., color);
            }
        }
        "waveform" => {
            for (x, h) in [(-6., 1.), (-3., 4.), (0., 6.), (3., 3.), (6., 1.)] {
                line(at(x, -h), at(x, h));
            }
        }
        "airplay" => {
            outline(-1., 13., 9., 2.);
            p.add(egui::Shape::convex_polygon(
                vec![at(-5., 6.), at(0., 0.), at(5., 6.)],
                color,
                Stroke::NONE,
            ));
        }
        "connector" => {
            outline(0., 7., 6., 2.);
            for x in [-2., 2.] {
                line(at(x, -3.), at(x, -6.));
            }
            line(at(0., 3.), at(0., 6.));
        }
        "speaker" => glyph(p, c, Kind::Output, false, color),
        _ => glyph(p, c, d.kind, false, color),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_direction_overrides_label() {
        let rows = super::super::Snapshot::demo("audio");
        assert_eq!(
            rows.devices.iter().map(cue).collect::<Vec<_>>(),
            [
                "display", "display", "speaker", "earbuds", "mic", "mic", "mic"
            ]
        );
        let rows = super::super::Snapshot::demo("bluetooth");
        assert_eq!(
            rows.devices.iter().map(cue).collect::<Vec<_>>(),
            [
                "earbuds",
                "keyboard",
                "mouse",
                "headphones",
                "keyboard",
                "controller"
            ]
        );
    }
}
