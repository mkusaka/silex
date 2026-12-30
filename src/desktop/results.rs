mod highlight;
mod status;
mod tiles;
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
        key_symbol(p, chip, k, ink);
        x -= w + 3.;
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    r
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
pub(super) struct RowView {
    pub response: egui::Response,
    pub painted: egui::Rect,
    pub painter: egui::Painter,
}

fn display_title(row: &Row) -> String {
    row.title
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(180)
        .collect::<String>()
}

#[derive(Clone, Copy, Default)]
pub(super) struct Labels<'a> {
    pub highlight: u64,
    pub types: bool,
    pub chord: Option<&'a str>,
    pub slot: Option<usize>,
    pub alias: Option<&'a str>,
    pub pinned: bool,
}

// v0.1.3 view_emit_alias_title reserves the complete badge, protects
// at least 80 points of the title and leaves 8 points before accessories.
fn alias_space(width: f32, measured: f32) -> (f32, Option<f32>) {
    let room = (width - 8.).max(0.);
    let badge = measured + 14.;
    if measured > 0. && room >= badge + 8. + 80. {
        ((room - badge - 8.).min(340.), Some(badge))
    } else {
        (room.min(340.), None)
    }
}

#[test]
fn badge_is_all_or_nothing_and_keeps_accessory_clearance() {
    assert_eq!(alias_space(149., 40.), (141., None));
    assert_eq!(alias_space(150., 40.), (80., Some(54.)));
    assert_eq!(alias_space(700., 40.), (340., Some(54.)));
    assert_eq!(alias_space(100., 0.), (92., None));
    assert_eq!(alias_space(4., 40.), (0., None));
}

fn subtitle<'a>(kind: &str, title: &str, detail: &'a str, types: bool) -> Option<&'a str> {
    if !matches!(kind, "file" | "quicklink" | "snippet" | "app") || (kind == "app" && !types) {
        return None;
    }
    detail
        .lines()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != title)
}

fn subtitle_bounds(title_right: f32, metadata_left: f32) -> Option<(f32, f32)> {
    let start = title_right + 6.;
    let end = metadata_left - 8.;
    (end - start > 40.).then_some((start, end))
}

pub(super) fn row(
    ui: &mut egui::Ui,
    row: &Row,
    selected: bool,
    labels: Labels<'_>,
    demo: bool,
    query: &str,
    motion: Option<(&mut super::motion::State, bool)>,
) -> RowView {
    let equation = row.kind == "calculator" && !query.is_empty() && ui.available_width() > 480.;
    let answer = matches!(row.kind, "calculator" | "convert" | "datetime" | "color");
    let size = vec2(
        ui.available_width(),
        if equation {
            108.
        } else if answer {
            100.
        } else {
            40.
        },
    );
    let (rect, response) = crate::preferences::contrast::item(
        ui,
        size,
        (&row.key, &row.title, query),
        if matches!(motion, Some((_, true))) {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        },
    );
    let (rect, moving, lift) = if let Some((motion, _)) = motion {
        motion.place(ui.ctx(), &row.key, &response)
    } else {
        (rect, false, 0.)
    };
    let raised = lift > 0. || (selected && moving);
    let selected = selected || lift > 0.;
    let hovered = response.hovered();
    let view = RowView {
        response,
        painted: rect,
        painter: if raised {
            // Keep the lifted row above all list content but below the action menu.
            ui.ctx()
                .layer_painter(egui::LayerId::new(
                    egui::Order::Middle,
                    ui.id().with("pin-glide"),
                ))
                .with_clip_rect(ui.clip_rect())
        } else {
            ui.painter().clone()
        },
    };
    if !ui.is_rect_visible(rect) {
        return view;
    }
    let p = &view.painter;
    let light = !ui.visuals().dark_mode;
    let center = rect.center();
    if lift > 0. {
        for depth in 1..=4 {
            let d = depth as f32 * lift;
            p.rect_filled(
                rect.expand(d).translate(vec2(0., d)),
                9.,
                Color32::from_black_alpha((14. * lift) as u8),
            );
        }
    }
    if selected || hovered {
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
    if lift > 0. {
        p.rect_stroke(
            rect,
            8.,
            Stroke::new(1.0_f32, MINT.gamma_multiply(0.6 * lift)),
            egui::StrokeKind::Inside,
        );
    }
    let contrast = crate::preferences::contrast::ink(ui.ctx());
    if selected && let Some(color) = contrast {
        crate::preferences::contrast::outline(p, rect, 8., color);
    }
    let detail_ink = contrast.unwrap_or(SUB);
    let accent_ink = contrast.unwrap_or(MINT);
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
    let types = labels.types && labels.slot.is_none();
    let mut right = rect.right() - 14.;
    if let Some(n) = labels.slot {
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        right = binding(ui, &view, &format!("{modifier}+{n}"), right) - 6.;
    } else {
        if types || answer {
            right -= p
                .layout_no_wrap(label.into(), FontId::proportional(13.), detail_ink)
                .size()
                .x
                + 4.;
        }
        if labels.pinned && !answer {
            let c = egui::pos2(right - 6., rect.center().y);
            let edge = Stroke::new(1.3_f32, detail_ink);
            for (a, b) in [
                ((-2., -4.), (4., 2.)),
                ((-4., -1.), (1., 4.)),
                ((-1., -3.), (-3., 0.)),
                ((3., 1.), (0., 3.)),
                ((-1., 1.), (-5., 5.)),
            ] {
                p.line_segment([c + vec2(a.0, a.1), c + vec2(b.0, b.1)], edge);
            }
            right -= 15.;
        }
        if labels.pinned || types || answer {
            right -= 6.;
        }
    }
    clip.max.x = if let Some(chord) = labels.chord {
        binding(ui, &view, chord, right)
    } else if labels.pinned || types || answer || labels.slot.is_some() {
        right.min(rect.right() - 118.)
    } else {
        right
    };
    let left = rect.left_center();
    let title = display_title(row);
    view.response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &title)
    });
    if equation {
        let ink = contrast.unwrap_or(if light { Color32::from_gray(36) } else { TEXT });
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
            detail_ink,
        );
        return view;
    }
    if answer {
        p.with_clip_rect(clip).text(
            left + vec2(18., -12.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(30.),
            accent_ink,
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
            detail_ink,
        );
    } else {
        if demo && row.kind == "app" {
            tiles::demo_badge(p, left + vec2(20., 0.), &row.detail);
        } else {
            badge(p, left + vec2(20., 0.), row);
        }
        let origin = left + vec2(42., 0.);
        let painter = p.with_clip_rect(clip);
        let alias = labels
            .alias
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control));
        let tag =
            alias.map(|a| painter.layout_no_wrap(a.into(), FontId::proportional(11.5), detail_ink));
        let (limit, badge) = alias_space(
            clip.right() - origin.x,
            tag.as_ref().map_or(0., |g| g.size().x),
        );
        let mut job = if labels.highlight == 0 {
            egui::text::LayoutJob::simple_singleline(
                title.clone(),
                FontId::proportional(14.),
                contrast.unwrap_or(if light { Color32::from_gray(31) } else { TEXT }),
            )
        } else {
            highlight::title(&title, labels.highlight, limit, light, selected, contrast)
        };
        job.wrap.max_width = limit;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        let size = galley.size();
        let mut area = clip;
        area.max.x = origin.x + limit;
        painter.with_clip_rect(area.intersect(clip)).galley(
            origin - vec2(0., size.y / 2.),
            galley,
            TEXT,
        );
        let title_right = origin.x + size.x.min(limit);
        let end = if let (Some(width), Some(galley)) = (badge, tag) {
            let pill = egui::Rect::from_min_size(
                egui::pos2(title_right + 8., center.y - 9.),
                vec2(width, 18.),
            );
            painter.rect_filled(pill, 9., detail_ink.gamma_multiply(0.16));
            painter.galley(pill.center() - galley.size() / 2., galley, detail_ink);
            pill.right() + 2.
        } else {
            title_right + 4.
        };
        if let Some(text) = subtitle(row.kind, &title, &row.detail, labels.types)
            && !(badge.is_some() && alias.is_some_and(|a| a == text.trim().to_lowercase()))
            && let Some((start, end)) = subtitle_bounds(end, clip.right())
        {
            let mut area = clip;
            area.min.x = start;
            area.max.x = end;
            p.with_clip_rect(area).text(
                egui::pos2(start, center.y),
                Align2::LEFT_CENTER,
                text.chars().take(180).collect::<String>(),
                FontId::proportional(13.),
                detail_ink,
            );
        }
    }
    if labels.slot.is_some() || (!types && !answer) {
        return view;
    }
    p.text(
        egui::pos2(rect.right() - 14., center.y),
        Align2::RIGHT_CENTER,
        label,
        FontId::proportional(13.),
        if selected { accent_ink } else { detail_ink },
    );
    view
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

/// Keep the shortcut display in the same order as the registered chord.
fn binding(ui: &egui::Ui, view: &RowView, chord: &str, right: f32) -> f32 {
    let rect = view.painted;
    if !ui.is_rect_visible(rect) || rect.width() < 320. {
        return right;
    }
    let painter = view.painter.with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut x = right;
    let ink = ui.visuals().strong_text_color();
    for part in chord.rsplit('+') {
        let label = match part {
            "Super" if cfg!(target_os = "macos") => "Cmd",
            "Super" if cfg!(windows) => "Win",
            "Alt" if cfg!(target_os = "macos") => "Opt",
            part => part,
        };
        let text = painter.layout_no_wrap(label.into(), FontId::proportional(12.), ink);
        let width = (text.size().x + 10.).max(18.);
        if x - width < rect.left() + 145. {
            break;
        }
        let chip = egui::Rect::from_center_size(
            egui::pos2(x - width / 2., rect.center().y),
            vec2(width, 18.),
        );
        painter.rect_filled(chip, 4., ink.gamma_multiply(0.12));
        painter.rect_stroke(
            chip,
            4.,
            Stroke::new(0.7_f32, ink.gamma_multiply(0.19)),
            egui::StrokeKind::Inside,
        );
        painter.galley(chip.center() - text.size() / 2., text, ink);
        x -= width + 4.;
    }
    x
}

pub(super) fn key_symbol(p: &egui::Painter, chip: egui::Rect, key: &str, ink: Color32) {
    let c = chip.center();
    let stroke = Stroke::new(1.2_f32, ink);
    match key {
        "Enter" => {
            p.line_segment([c + vec2(5., -4.), c + vec2(5., 1.)], stroke);
            p.line_segment([c + vec2(5., 1.), c + vec2(-5., 1.)], stroke);
            for y in [-2., 4.] {
                p.line_segment([c + vec2(-2., y), c + vec2(-5., 1.)], stroke);
            }
        }
        "⌫" => {
            p.add(egui::Shape::closed_line(
                vec![
                    c + vec2(-6., 0.),
                    c + vec2(-2., -4.),
                    c + vec2(6., -4.),
                    c + vec2(6., 4.),
                    c + vec2(-2., 4.),
                ],
                stroke,
            ));
            for y in [-2., 2.] {
                p.line_segment([c + vec2(0., y), c + vec2(4., -y)], stroke);
            }
        }
        _ => {
            p.text(
                c,
                Align2::CENTER_CENTER,
                key,
                FontId::proportional(11.),
                ink,
            );
        }
    }
}
pub(super) fn launcher_mark(ui: &mut egui::Ui) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(30., 32.), egui::Sense::drag());
    let p = ui.painter();
    let c = r.center();
    let ink = ui.visuals().text_color();
    let tip = c + vec2(6., -7.);
    p.add(egui::Shape::convex_polygon(
        vec![tip, c + vec2(3., 2.), c + vec2(-3., 1.), c + vec2(-3., -3.)],
        ink,
        Stroke::NONE,
    ));
    p.line_segment(
        [c + vec2(-6., 6.), c + vec2(-2., 1.)],
        Stroke::new(3.0_f32, ink),
    );
    p.line_segment(
        [c + vec2(-6., -1.), c + vec2(1., 6.)],
        Stroke::new(1.5_f32, ink),
    );
    p.circle_filled(c + vec2(2., -3.), 1.2, ui.visuals().panel_fill);
    response
}
pub(super) fn fade_list(ui: &egui::Ui, rect: egui::Rect, fill: Color32) {
    let bottom = rect.bottom();
    let mut mesh = egui::Mesh::default();
    for (y, color) in [(bottom - 14., Color32::TRANSPARENT), (bottom, fill)] {
        for x in [rect.left(), rect.right()] {
            mesh.colored_vertex(egui::pos2(x, y), color);
        }
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    ui.painter().add(mesh);
}

#[test]
fn accesskit_exposes_displayed_result_titles_and_selection_only() {
    use egui::accesskit::{Role, Toggled};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let result = Row {
        key: "app:internal-key".into(),
        title: "Orbit\nprivate metadata".into(),
        detail: "hidden details".into(),
        kind: "app",
        action: silex::Action::Open("private-target".into()),
    };
    for selected in [false, true] {
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                row(
                    ui,
                    &result,
                    selected,
                    Labels {
                        types: true,
                        ..Default::default()
                    },
                    true,
                    "",
                    None,
                );
            });
        });
        let tree = output.platform_output.accesskit_update.unwrap();
        let node = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Orbit"))
            .expect("visible result");
        assert_eq!(node.1.role(), Role::Button);
        assert_eq!(node.1.toggled(), Some(Toggled::from(selected)));
        assert!(node.1.value().is_none());
    }
}

#[test]
fn duplicate_titles_have_distinct_targets_and_replacement_rejects_old_clicks() {
    use egui::accesskit::{Action, ActionRequest, Toggled};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let item = |key: &str| Row {
        key: key.into(),
        title: "Orbit".into(),
        kind: "app",
        detail: String::new(),
        action: silex::Action::Open(key.into()),
    };
    let a = item("app:a");
    let b = item("app:b");
    let paint = |items: [&Row; 2], events| {
        let mut clicked = None;
        let out = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (i, item) in items.iter().enumerate() {
                        if row(
                            ui,
                            item,
                            i == 0,
                            Labels {
                                types: true,
                                ..Default::default()
                            },
                            true,
                            "",
                            None,
                        )
                        .response
                        .clicked()
                        {
                            clicked = Some(i);
                        }
                    }
                });
            },
        );
        let tree = out.platform_output.accesskit_update.unwrap();
        let targets: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some("Orbit"))
            .map(|(id, n)| (*id, n.toggled()))
            .collect();
        assert_eq!(targets.len(), 2);
        assert_ne!(targets[0].0, targets[1].0);
        let selected = targets
            .iter()
            .find(|(_, state)| *state == Some(Toggled::True))
            .unwrap()
            .0;
        (selected, clicked)
    };
    let click = |target| {
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target,
            action: Action::Click,
            data: None,
        })]
    };
    let (first, _) = paint([&a, &b], vec![]);
    assert_eq!(paint([&a, &b], click(first)).1, Some(0));
    let (changed, clicked) = paint([&b, &a], click(first));
    assert_ne!(changed, first);
    assert_eq!(clicked, None);
    assert_eq!(paint([&b, &a], click(changed)).1, Some(0));
}

#[test]
fn dragged_row_and_binding_share_a_clipped_layer_above_results() {
    let ctx = egui::Context::default();
    let row = Row {
        key: "app:fixture".into(),
        title: "Fixture".into(),
        kind: "app",
        detail: String::new(),
        action: silex::Action::Open(String::new()),
    };
    let mut state = super::motion::State::default();
    let mut paint = |time: f64, events| {
        let mut sample = None;
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                state.list_start(ui);
                let view = self::row(
                    ui,
                    &row,
                    true,
                    Labels {
                        chord: Some("Alt+T"),
                        ..Default::default()
                    },
                    true,
                    "",
                    Some((&mut state, true)),
                );
                assert_eq!(view.painter.clip_rect(), ui.clip_rect());
                sample = Some((
                    view.response.rect,
                    view.painted,
                    view.painter.layer_id().order,
                ));
            });
        });
        sample.unwrap()
    };
    let (original, _, base) = paint(0., vec![]);
    let down = original.center();
    let moved = down + vec2(0., 24.);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    paint(
        0.01,
        vec![egui::Event::PointerMoved(down), button(down, true)],
    );
    let (hit, shown, layer) = paint(0.02, vec![egui::Event::PointerMoved(moved)]);
    assert_eq!(hit, original);
    assert_eq!(shown, original.translate(vec2(0., 24.)));
    assert_eq!(layer, egui::Order::Middle);
    assert_eq!(paint(0.03, vec![button(moved, false)]).2, layer);
    assert_eq!(paint(0.5, vec![]), (original, original, base));
}

#[test]
fn subtitles_follow_row_visibility_and_leave_space_for_shortcuts() {
    assert_eq!(subtitle("app", "Editor", "Applications", false), None);
    assert_eq!(
        subtitle("app", "Editor", "Applications", true),
        Some("Applications")
    );
    assert_eq!(subtitle("file", "Sample", "Docs", false), Some("Docs"));
    assert_eq!(
        subtitle("snippet", "Example", "kw\nother", false),
        Some("kw")
    );
    assert_eq!(subtitle("quicklink", "Find", "Find", true), None);
    assert_eq!(subtitle("command", "Search", "internal", true), None);
    assert_eq!(subtitle_bounds(30., 84.), None);
    assert_eq!(subtitle_bounds(30., 85.), Some((36., 77.)));
}
