//! Measure the actual accessories from the trailing edge before placing the
//! device name. The connection dot belongs to the title, not the battery.
use super::{Device, egui};
use egui::{Color32, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

const INSET: f32 = 12.;
const DOT: f32 = 6.;
const GAP: f32 = 7.;
const GAUGE: f32 = 20.;
const GAUGE_GAP: f32 = 5.;

#[derive(Clone, Copy)]
struct Part {
    caption_right: f32,
    gauge_right: Option<f32>,
}

struct Layout {
    title_width: f32,
    dot_center: Option<f32>,
    parts: Vec<Part>,
}

fn layout(width: f32, name: f32, connected: bool, captions: &[(f32, bool)]) -> Layout {
    let mut right = width - INSET;
    let reserve = if connected { GAP + DOT } else { 0. };
    let full = captions
        .iter()
        .map(|(w, gauge)| w + 2. + INSET + if *gauge { GAUGE + GAUGE_GAP } else { 0. })
        .sum::<f32>();
    // On compact panels keep the actual percentages instead of hiding a bud
    // or the case to fit decorative gauges.
    let gauges = right - full >= reserve + 44.;
    let mut parts = Vec::with_capacity(captions.len());
    for &(w, battery) in captions.iter().rev() {
        let gauge_right = (gauges && battery).then_some(right);
        if gauge_right.is_some() {
            right -= GAUGE + GAUGE_GAP;
        }
        parts.push(Part {
            caption_right: right,
            gauge_right,
        });
        right -= w + 2. + INSET;
    }
    parts.reverse();
    let available = (right - reserve).max(0.);
    let title_width = if connected {
        available.min(name + 2.)
    } else {
        available
    };
    Layout {
        title_width,
        dot_center: (connected && right >= reserve).then_some(title_width + GAP + DOT * 0.5),
        parts,
    }
}

fn fill(pct: u8) -> f32 {
    ((GAUGE - 6.5) * f32::from(pct.min(100)) / 100.).max(1.)
}

fn tone(pct: Option<u8>, normal: Color32) -> Color32 {
    match pct {
        Some(0..=15) => Color32::LIGHT_RED,
        Some(16..=30) => Color32::GOLD,
        _ => normal,
    }
}

fn gauge(p: &egui::Painter, at: Pos2, level: u8, color: Color32) {
    let body = Rect::from_min_size(at - vec2(GAUGE, 5.), vec2(GAUGE - 2.5, 10.));
    p.rect_stroke(body, 2.5, Stroke::new(1_f32, color), StrokeKind::Inside);
    p.rect_filled(
        Rect::from_min_size(at - vec2(1.5, 2.), vec2(1.5, 4.)),
        1.,
        color,
    );
    p.rect_filled(
        Rect::from_min_size(body.min + vec2(2., 2.), vec2(fill(level), 6.)),
        1.,
        color,
    );
}

pub(super) fn paint(
    ui: &egui::Ui,
    response: &egui::Response,
    device: &Device,
    ordinal: Option<usize>,
    selected: bool,
    switching: bool,
) {
    let ink = ui.visuals().text_color();
    let quiet = if selected {
        ink
    } else {
        ui.visuals().weak_text_color()
    };
    let rect = response.rect;
    let origin = rect.left_center() + vec2(39., 0.);
    let p = ui
        .painter()
        .with_clip_rect(Rect::from_min_max(pos2(origin.x, rect.top()), rect.max));
    let mut name = device.label.clone();
    if let Some(i) = ordinal {
        name.push_str(&format!(" {i}"));
    }
    let state = match (device.active, switching) {
        (true, true) => "Disconnecting…",
        (false, true) => "Connecting…",
        (true, false) => "Connected",
        (false, false) => "Not Connected",
    };
    let parts = if switching {
        vec![(state.to_owned(), None)]
    } else {
        device
            .battery_parts()
            .into_iter()
            .map(|(s, level)| (s, Some(level)))
            .collect()
    };
    response.widget_info(|| {
        let mut description = format!("{name}, {state}");
        if !switching {
            for (caption, _) in &parts {
                description.push_str(", ");
                description.push_str(caption);
            }
        }
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            response.enabled(),
            selected,
            description,
        )
    });
    let labels = parts
        .iter()
        .map(|(caption, level)| {
            let galley = p.layout_no_wrap(
                caption.clone(),
                FontId::proportional(13.),
                tone(*level, quiet),
            );
            (galley.size().x, level.is_some())
        })
        .collect::<Vec<_>>();
    let font = FontId::proportional(14.);
    let measured = p.layout_no_wrap(name.clone(), font.clone(), ink).size().x;
    let plan = layout(rect.right() - origin.x, measured, device.active, &labels);
    for ((caption, level), slot) in parts.into_iter().zip(plan.parts) {
        let color = tone(level, quiet);
        if let (Some(x), Some(pct)) = (slot.gauge_right, level) {
            gauge(&p, origin + vec2(x, 0.), pct, color);
        }
        p.text(
            origin + vec2(slot.caption_right, 0.),
            egui::Align2::RIGHT_CENTER,
            caption,
            FontId::proportional(13.),
            color,
        );
    }
    if let Some(x) = plan.dot_center {
        p.circle_filled(
            origin + vec2(x, 0.),
            DOT * 0.5,
            Color32::from_rgb(150, 225, 178),
        );
    }
    if plan.title_width > 0. {
        let mut job = egui::text::LayoutJob::simple_singleline(name, font, ink);
        job.wrap.max_width = plan.title_width;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = p.layout_job(job);
        let clip = Rect::from_min_max(
            pos2(origin.x, rect.top()),
            pos2(origin.x + plan.title_width, rect.bottom()),
        );
        p.with_clip_rect(clip)
            .galley(origin - vec2(0., galley.size().y * 0.5), galley, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_long_name_leaves_room_for_all_three_aligned_gauges() {
        let widths = [(46., true), (39., true), (65., true)];
        let plan = layout(700., 1200., true, &widths);
        let dot = plan.dot_center.unwrap();
        assert_eq!(plan.title_width + GAP, dot - DOT / 2.);
        assert!(dot + DOT / 2. + INSET <= plan.parts[0].caption_right - widths[0].0);
        for (i, pair) in plan.parts.windows(2).enumerate() {
            assert!(
                pair[0].gauge_right.unwrap() + INSET <= pair[1].caption_right - widths[i + 1].0
            );
        }
        let single = layout(700., 80., false, &[(28., true)]);
        assert_eq!(plan.parts[2].caption_right, single.parts[0].caption_right);
        assert_eq!(plan.parts[2].gauge_right, Some(700. - INSET));
        assert_eq!(
            plan.parts[2].caption_right + GAUGE_GAP + GAUGE,
            700. - INSET
        );
    }

    #[test]
    fn empty_rows_progress_and_narrow_panels_reserve_only_drawn_parts() {
        let empty = layout(690., 90., false, &[]);
        assert_eq!(empty.title_width, 690. - INSET);
        assert!(empty.parts.is_empty() && empty.dot_center.is_none());
        let pending = layout(690., 90., true, &[(100., false)]);
        assert_eq!(pending.parts[0].caption_right, 690. - INSET);
        assert!(pending.parts[0].gauge_right.is_none());
        assert_eq!(pending.dot_center, Some(92. + GAP + DOT / 2.));
        let narrow = layout(260., 900., true, &[(40., true), (45., true), (63., true)]);
        assert_eq!(narrow.parts.len(), 3);
        assert!(narrow.parts.iter().all(|p| p.gauge_right.is_none()));
        assert!(narrow.title_width > 0.);
    }

    #[test]
    fn gauge_levels_include_reference_thresholds_and_a_visible_minimum() {
        assert_eq!(fill(0), 1.);
        assert!(fill(90) > fill(10) * 5.);
        assert_eq!(fill(100), 13.5);
        assert_eq!(tone(Some(15), Color32::WHITE), Color32::LIGHT_RED);
        assert_eq!(tone(Some(30), Color32::WHITE), Color32::GOLD);
        assert_eq!(tone(Some(31), Color32::WHITE), Color32::WHITE);
    }
}
