use super::Row;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Stroke, vec2};
const TEXT: Color32 = Color32::from_rgb(235, 238, 244);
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
fn badge(p: &egui::Painter, c: Pos2, row: &Row) {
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
        FontId::proportional(16.),
        tone,
    );
}
pub(super) fn row(ui: &mut egui::Ui, row: &Row, selected: bool) -> egui::Response {
    let answer = matches!(row.kind, "calculator" | "convert" | "datetime" | "color");
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if answer { 100. } else { 42. }),
        egui::Sense::click(),
    );
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    let center = rect.center();
    if selected || response.hovered() {
        p.rect_filled(
            rect,
            8.,
            if selected {
                Color32::from_rgb(43, 54, 64)
            } else {
                Color32::from_rgb(34, 39, 48)
            },
        );
    }
    if selected {
        p.rect_filled(
            egui::Rect::from_center_size(rect.left_center() + vec2(1.5, 0.), vec2(3., 22.)),
            2.,
            MINT,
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
        badge(p, left + vec2(26., 0.), row);
        p.with_clip_rect(clip).text(
            left + vec2(51., 0.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(16.),
            TEXT,
        );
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
