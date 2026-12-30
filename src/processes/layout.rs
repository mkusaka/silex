//! Reference geometry in logical points, relative to the process row pill.
use eframe::egui::{self, Color32, Rect, Stroke, vec2};

pub(super) struct Columns {
    pub title: Rect,
    pub command: Option<Rect>,
    pub meta: Rect,
}

pub(super) fn columns(row: Rect, scale: f32, title_width: f32) -> Columns {
    let right = row.right() - 7. * scale;
    let left = (row.left() + 39. * scale).min(right);
    let meta_left = (right - 198. * scale).max(left);
    let title_right = (left + (title_width + 6. * scale).min(220. * scale)).min(meta_left);
    let cmd_left = title_right + 8. * scale;
    let cmd_right = meta_left - 11. * scale;
    let slice = |x, end| Rect::from_x_y_ranges(x..=end, row.y_range());
    Columns {
        title: slice(left, title_right),
        command: (cmd_right - cmd_left > 40. * scale).then(|| slice(cmd_left, cmd_right)),
        meta: slice(meta_left, right),
    }
}

pub(crate) fn cpu(p: &egui::Painter, center: egui::Pos2, scale: f32, ink: Color32) {
    let stroke = Stroke::new(scale, ink);
    for size in [9., 4.] {
        p.rect_stroke(
            Rect::from_center_size(center, vec2(size, size) * scale),
            scale,
            stroke,
            egui::StrokeKind::Middle,
        );
    }
    for i in [-2.5, 0., 2.5] {
        for sign in [-1_f32, 1.] {
            let pin = |n: f32| {
                [
                    center + vec2(i, n * sign) * scale,
                    center + vec2(n * sign, i) * scale,
                ]
            };
            let [a, b] = pin(4.5);
            let [c, d] = pin(6.5);
            p.line_segment([a, c], stroke);
            p.line_segment([b, d], stroke);
        }
    }
}

pub(super) fn key(p: &egui::Painter, chip: Rect, scale: f32, key: &str, ink: Color32) {
    p.rect_filled(chip, 4. * scale, ink.gamma_multiply(0.12));
    let center = chip.center();
    let segment = |a: egui::Vec2, b: egui::Vec2| {
        p.line_segment(
            [center + a * scale, center + b * scale],
            Stroke::new(1.2 * scale, ink),
        );
    };
    match key {
        "Tab" => {
            segment(vec2(-5., 0.), vec2(3., 0.));
            segment(vec2(5., -4.), vec2(5., 4.));
            for y in [-3., 3.] {
                segment(vec2(0., y), vec2(3., 0.));
            }
        }
        "Enter" => {
            segment(vec2(5., -4.), vec2(5., 1.));
            segment(vec2(5., 1.), vec2(-5., 1.));
            for y in [-2., 4.] {
                segment(vec2(-2., y), vec2(-5., 1.));
            }
        }
        _ => {
            p.text(
                center,
                egui::Align2::CENTER_CENTER,
                key,
                egui::FontId::proportional(11. * scale),
                ink,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_stays_on_the_spine_with_short_and_long_titles() {
        for scale in [0.5, 1., 1.5] {
            let row = Rect::from_min_size(
                egui::pos2(12. * scale, 56. * scale),
                vec2(726., 36.) * scale,
            );
            for (measured, boxed) in [(80., 86.), (500., 220.)] {
                let cols = columns(row, scale, measured * scale);
                assert_eq!(cols.title.left(), 51. * scale);
                assert_eq!(cols.title.width(), boxed * scale);
                let command = cols.command.unwrap();
                assert_eq!(command.left(), cols.title.right() + 8. * scale);
                assert_eq!(command.right(), 522. * scale);
                assert_eq!(cols.meta.left(), 533. * scale);
                assert_eq!(cols.meta.right(), 731. * scale);
            }
        }
    }

    #[test]
    fn compact_rows_drop_commands_before_clipping_metadata() {
        let row = Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 36.));
        let cols = columns(row, 1., 500.);
        assert!(cols.command.is_none());
        assert_eq!(cols.meta.width(), 198.);
        assert!(cols.title.right() <= cols.meta.left());
        assert!(columns(row, 1., 40.).command.is_some());
    }
}
