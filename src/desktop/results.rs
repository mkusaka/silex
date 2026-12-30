use super::Row;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Stroke, vec2};
const TEXT: Color32 = Color32::from_rgb(216, 219, 224);
const SUB: Color32 = Color32::from_rgb(157, 167, 185);
const MINT: Color32 = Color32::from_rgb(137, 226, 203);

pub(super) fn lens(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30., 32.), egui::Sense::drag());
    let center = rect.center() - vec2(2., 2.);
    let stroke = Stroke::new(1.9_f32, MINT);
    ui.painter().circle_stroke(center, 7., stroke);
    ui.painter()
        .line_segment([center + vec2(5., 5.), center + vec2(11., 11.)], stroke);
    response
}
/// Keyboard hints and their labels behave as one button, including the gaps.
pub(crate) fn shortcut(ui: &mut egui::Ui, title: &str, keys: &[&str]) -> egui::Response {
    let ink = ui.visuals().text_color();
    let legend = ui
        .painter()
        .layout_no_wrap(title.into(), FontId::proportional(13.), ink);
    let width = |s: &str| {
        if s != "Enter" && s.chars().count() > 1 {
            30.
        } else {
            19.
        }
    };
    let w = legend.size().x + keys.iter().map(|s| width(s) + 3.).sum::<f32>() + 11.;
    let (rect, r) = ui.allocate_exact_size(vec2(w, 30.), egui::Sense::click());
    let p = ui.painter();
    if r.hovered() || r.has_focus() {
        p.rect_filled(rect, 5., ui.visuals().widgets.hovered.bg_fill);
    }
    p.galley(
        rect.left_center() + vec2(4., -legend.size().y / 2.),
        legend,
        ink,
    );
    let mut x = rect.right() - 3.;
    for k in keys.iter().rev() {
        let w = width(k);
        let chip =
            egui::Rect::from_center_size(egui::pos2(x - w / 2., rect.center().y), vec2(w, 19.));
        p.rect_filled(chip, 4., ink.gamma_multiply(0.17));
        if *k == "Enter" {
            let c = chip.center();
            let stroke = Stroke::new(1.2_f32, ink);
            p.line_segment([c + vec2(5., -4.), c + vec2(5., 1.)], stroke);
            p.line_segment([c + vec2(5., 1.), c + vec2(-5., 1.)], stroke);
            for y in [-2., 4.] {
                p.line_segment([c + vec2(-2., y), c + vec2(-5., 1.)], stroke);
            }
        } else {
            p.text(
                chip.center(),
                Align2::CENTER_CENTER,
                *k,
                FontId::proportional(11.),
                ink,
            );
        }
        x -= w + 3.;
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    r
}

fn demo_badge(p: &egui::Painter, c: Pos2, name: &str) {
    let base = match name {
        "Terminal" => Color32::from_rgb(32, 36, 48),
        "Notes" | "Calendar" => Color32::from_rgb(236, 154, 31),
        "Activity Monitor" => Color32::from_rgb(213, 87, 35),
        "Calculator" | "Preview" => Color32::from_rgb(216, 52, 111),
        _ => Color32::from_rgb(46, 103, 210),
    };
    let tile = egui::Rect::from_center_size(c, vec2(28., 28.));
    p.rect_filled(tile, 7., base);
    p.rect_stroke(
        tile,
        7.,
        Stroke::new(1_f32, Color32::from_white_alpha(48)),
        egui::StrokeKind::Inside,
    );
    let symbol = if name == "Terminal" {
        '>'
    } else {
        name.chars().next().unwrap_or('?')
    };
    p.text(
        c,
        Align2::CENTER_CENTER,
        symbol,
        FontId::proportional(15.),
        Color32::WHITE,
    );
}

fn badge(p: &egui::Painter, c: Pos2, row: &Row) {
    if row.kind == "app" {
        let tile = egui::Rect::from_center_size(c, vec2(24., 24.));
        let white = Color32::from_gray(235);
        let dark = Color32::from_gray(40);
        match row.title.as_str() {
            "Notes" | "Calendar" => {
                p.rect_filled(tile, 5., white);
                let notes = row.title == "Notes";
                let mut strip = tile;
                strip.max.y -= 18.;
                p.rect_filled(
                    strip,
                    egui::CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    },
                    if notes {
                        Color32::from_rgb(250, 208, 71)
                    } else {
                        Color32::from_rgb(233, 82, 78)
                    },
                );
                for y in [-1., 4., 9.] {
                    p.line_segment(
                        [c + vec2(-10., y), c + vec2(10., y)],
                        Stroke::new(0.8_f32, Color32::from_gray(181)),
                    );
                }
                if !notes {
                    for x in [-6., 0., 6.] {
                        p.line_segment(
                            [c + vec2(x, -5.), c + vec2(x, 9.)],
                            Stroke::new(0.7_f32, Color32::GRAY),
                        );
                    }
                }
                return;
            }
            "Terminal" | "Activity Monitor" => {
                p.rect_filled(tile, 5., dark);
                p.rect_filled(tile.shrink(1.), 4., Color32::from_gray(19));
                if row.title == "Terminal" {
                    p.text(
                        c + vec2(-2., -3.),
                        Align2::CENTER_CENTER,
                        ">_",
                        FontId::monospace(12.),
                        white,
                    );
                } else {
                    p.add(egui::Shape::line(
                        vec![
                            c + vec2(-11., 1.),
                            c + vec2(-5., 1.),
                            c + vec2(-3., -6.),
                            c + vec2(0., 6.),
                            c + vec2(3., -2.),
                            c + vec2(4., 1.),
                            c + vec2(11., 1.),
                        ],
                        Stroke::new(1.0_f32, MINT),
                    ));
                }
                return;
            }
            "Clock" => {
                p.circle_filled(c, 11., white);
                for v in [vec2(0., -8.), vec2(5., 3.)] {
                    p.line_segment([c, c + v], Stroke::new(1.5_f32, dark));
                }
                return;
            }
            "Calculator" => {
                p.rect_filled(tile, 5., white);
                p.rect_filled(tile.shrink2(vec2(4., 2.)), 3., dark);
                for x in [-5., 0., 5.] {
                    for y in [-2., 2., 6.] {
                        p.circle_filled(
                            c + vec2(x, y),
                            1.5,
                            if x > 0. {
                                Color32::from_rgb(238, 160, 53)
                            } else {
                                white
                            },
                        );
                    }
                }
                return;
            }
            _ => {}
        }
    }
    let hash = row
        .title
        .bytes()
        .fold(0usize, |h, n| h.wrapping_mul(31).wrapping_add(n as usize));
    let colors = [
        MINT,
        Color32::from_rgb(149, 184, 255),
        Color32::from_rgb(234, 187, 137),
        Color32::from_rgb(208, 170, 246),
        Color32::from_rgb(250, 156, 179),
    ];
    let tone = colors[hash % colors.len()];
    p.rect_filled(
        egui::Rect::from_center_size(c, vec2(27., 27.)),
        7.,
        tone.gamma_multiply(0.17),
    );
    let label = match row.kind {
        "emoji" => row.detail.clone(),
        "command" => ">".into(),
        "quicklink" => "@".into(),
        "snippet" => "Aa".into(),
        "file" => "/".into(),
        _ => row.title.chars().take(1).collect(),
    };
    p.text(
        c,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.),
        tone,
    );
}
pub(super) fn row(
    ui: &mut egui::Ui,
    row: &Row,
    selected: bool,
    types: bool,
    demo: bool,
    query: &str,
    motion: Option<&mut super::motion::State>,
) -> egui::Response {
    let equation = row.kind == "calculator" && !query.is_empty() && ui.available_width() > 480.;
    let answer = matches!(row.kind, "calculator" | "convert" | "datetime" | "color");
    let (rect, response) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            if equation {
                108.
            } else if answer {
                100.
            } else {
                40.
            },
        ),
        if motion.is_some() {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        },
    );
    let rect = if let Some(motion) = motion {
        motion.place(ui.ctx(), &row.key, &response)
    } else {
        rect
    };
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    let light = !ui.visuals().dark_mode;
    let center = rect.center();
    if selected || response.hovered() {
        p.rect_filled(
            rect,
            8.,
            if light {
                Color32::from_gray(if selected { 215 } else { 230 })
            } else if selected {
                Color32::from_rgb(37, 37, 39)
            } else {
                Color32::from_rgb(28, 28, 30)
            },
        );
    }
    let label = match row.kind {
        "command" => "Command",
        "file" => "File",
        "app" => "Application",
        "quicklink" => "Quicklink",
        "emoji" => "Emoji",
        "snippet" => "Snippet",
        "timer" => "Timer",
        _ => "Copy result",
    };
    let mut clip = rect.shrink(4.);
    clip.max.x -= 105.;
    let left = rect.left_center();
    let title = row
        .title
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(180)
        .collect::<String>();
    if equation {
        let ink = if light { Color32::from_gray(36) } else { TEXT };
        let offset = rect.width() / 4.;
        for (x, s) in [(-offset, query), (offset, title.as_str())] {
            let pos = center + vec2(x, 0.);
            let bounds = egui::Rect::from_center_size(pos, vec2(offset * 1.68, 75.))
                .intersect(ui.clip_rect());
            let size = if s.chars().count() > 16 { 18. } else { 28. };
            p.with_clip_rect(bounds).text(
                pos,
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size),
                ink,
            );
        }
        p.text(
            center,
            Align2::CENTER_CENTER,
            "=",
            FontId::proportional(25.),
            SUB,
        );
        return response;
    }
    if answer {
        p.with_clip_rect(clip).text(
            left + vec2(18., -12.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(30.),
            MINT,
        );
        let detail = if row.detail.is_empty() {
            "Press Enter to copy"
        } else {
            row.detail.as_str()
        };
        p.with_clip_rect(clip).text(
            left + vec2(19., 21.),
            Align2::LEFT_CENTER,
            detail,
            FontId::proportional(14.),
            SUB,
        );
    } else {
        if demo && row.kind == "app" {
            demo_badge(p, left + vec2(20., 0.), &row.title);
        } else {
            badge(p, left + vec2(20., 0.), row);
        }
        p.with_clip_rect(clip).text(
            left + vec2(42., 0.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(14.),
            if light { Color32::from_gray(31) } else { TEXT },
        );
    }
    if !types && !answer {
        return response;
    }
    p.text(
        egui::pos2(rect.right() - 14., center.y),
        Align2::RIGHT_CENTER,
        label,
        FontId::proportional(13.),
        if selected { MINT } else { SUB },
    );
    response
}

/// A suffix is valid only on a byte boundary of the displayed title.
pub(super) fn completion<'a>(query: &str, title: &'a str) -> Option<&'a str> {
    if query.is_empty()
        || title.len() <= query.len()
        || !title.get(..query.len())?.eq_ignore_ascii_case(query)
    {
        return None;
    }
    title.get(query.len()..)
}

#[test]
fn suffix_respects_unicode_boundaries_and_case() {
    assert_eq!(completion("no", "Notes"), Some("tes"));
    assert_eq!(completion("日", "日本"), Some("本"));
    assert_eq!(completion("n", "日本"), None);
    assert_eq!(completion("notes", "Notes"), None);
    assert_eq!(completion("", "Notes"), None);
}
