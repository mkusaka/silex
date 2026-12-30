//! The reference detail renderer recognizes three heading prefixes. Everything
//! else, including HTML and image syntax, is inert selectable text.
use super::{Value, field};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, vec2,
};

fn heading(s: &str) -> Option<&str> {
    ["# ", "## ", "### "]
        .into_iter()
        .find_map(|prefix| s.strip_prefix(prefix))
}

fn layout(style: &egui::Style, text: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for line in text.split_inclusive('\n').take(4096) {
        let ink = if let Some(title) = heading(line) {
            egui::RichText::new(title).strong()
        } else {
            egui::RichText::new(line)
        };
        ink.size(13.)
            .append_to(&mut job, style, egui::FontSelection::Default, Align::Center);
        if let Some(section) = job.sections.last_mut() {
            section.format.line_height = Some(18.);
        }
    }
    job
}

pub(super) fn markdown(ui: &mut Ui, text: &str) {
    if !text.is_empty() {
        ui.add(
            egui::Label::new(layout(ui.style(), text))
                .wrap()
                .selectable(true),
        );
    }
}

fn attributes(ui: &mut Ui, meta: &Value) {
    for pair in meta["attributes"].as_array().into_iter().flatten() {
        ui.weak(egui::RichText::new(field(pair, "label")).size(11.));
        ui.add(
            egui::Label::new(field(pair, "value"))
                .wrap()
                .selectable(true),
        );
        ui.add_space(3.);
    }
}

pub(super) fn document(ui: &mut Ui, meta: &Value, delta: f32) {
    let title = field(meta, "title");
    if !title.is_empty() {
        ui.heading(title);
    }
    let error = field(meta, "error");
    if !error.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, error);
        return;
    }
    let text = field(meta, "detail");
    if meta["loading"] == true && text.is_empty() {
        ui.spinner();
        return;
    }
    let alongside =
        meta["attributes"].as_array().is_some_and(|a| !a.is_empty()) && ui.available_width() > 480.;
    let body = |ui: &mut Ui| {
        egui::ScrollArea::vertical()
            .id_salt(("plugin-document", title))
            .animated(false)
            .max_height(344.)
            .auto_shrink([false, true])
            .stick_to_bottom(meta["pin_bottom"] == true)
            .show(ui, |ui| {
                if delta != 0.0 {
                    ui.scroll_with_delta(vec2(0., delta));
                }
                markdown(ui, text);
            });
    };
    if alongside {
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 236.).max(160.);
            ui.allocate_ui_with_layout(
                vec2(width, 344.),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    body(ui);
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(210.));
                attributes(ui, meta);
            });
        });
    } else {
        body(ui);
        attributes(ui, meta);
    }
}

pub(super) fn split(ui: &mut Ui, row: &Value) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.heading(field(row, "title"));
        if !field(row, "subtitle").is_empty() {
            ui.weak(field(row, "subtitle"));
        }
        ui.add_space(8.);
        egui::ScrollArea::vertical()
            .id_salt(("plugin-split", field(row, "id")))
            .max_height(280.)
            .show(ui, |ui| {
                markdown(ui, field(row, "detail"));
            });
    });
}

fn tint(name: &str, accent: Color32) -> Color32 {
    match name {
        "green" => Color32::from_rgb(54, 183, 110),
        "amber" => Color32::from_rgb(214, 149, 52),
        "red" => Color32::from_rgb(222, 93, 78),
        "blue" => Color32::from_rgb(72, 151, 239),
        "purple" => Color32::from_rgb(162, 108, 233),
        "teal" => Color32::from_rgb(46, 171, 174),
        "gray" => Color32::from_gray(148),
        _ => accent,
    }
}

// No asset loader is involved. Unrecognized symbols get a geometric extension tile.
pub(super) fn tile(p: &egui::Painter, slot: Rect, row: &Value, accent: Color32) {
    symbol(
        p,
        slot,
        field(row, "icon"),
        tint(field(row, "tint"), accent),
    );
}

pub(super) fn symbol(p: &egui::Painter, slot: Rect, icon: &str, ink: Color32) {
    let c = slot.center();
    let stroke = Stroke::new(1.5_f32, ink);
    p.rect_filled(slot, 7., ink.gamma_multiply(0.18));
    let line = |a, b| {
        p.line_segment([c + a, c + b], stroke);
    };
    match icon {
        "arrow.right" => {
            line(vec2(-7., 0.), vec2(7., 0.));
            line(vec2(2., -5.), vec2(7., 0.));
            line(vec2(2., 5.), vec2(7., 0.));
        }
        "arrow.clockwise" => {
            p.circle_stroke(c, 6., stroke);
            line(vec2(3., -7.), vec2(6., -3.));
            line(vec2(1., -3.), vec2(6., -3.));
        }
        "trash" | "trash.fill" => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0., 2.), vec2(10., 10.)),
                1.,
                stroke,
                StrokeKind::Inside,
            );
            line(vec2(-6., -5.), vec2(6., -5.));
            line(vec2(-2., -7.), vec2(2., -7.));
        }
        "arrow.triangle.branch" => {
            line(vec2(-4., -4.), vec2(-4., 5.));
            line(vec2(-4., 2.), vec2(4., -1.));
            line(vec2(4., -1.), vec2(4., -5.));
            for delta in [vec2(-4., -6.), vec2(4., -6.), vec2(-4., 6.)] {
                p.circle_filled(c + delta, 2., ink);
            }
        }
        "number" | "number.square" => {
            for n in [-3., 3.] {
                line(vec2(-7., n), vec2(7., n));
                line(vec2(n + 1., -7.), vec2(n - 1., 7.));
            }
        }
        "newspaper" | "doc.text" | "book" | "list.bullet" => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(15., 13.)),
                2.,
                stroke,
                StrokeKind::Inside,
            );
            for y in [-3., 0., 3.] {
                line(vec2(-4., y), vec2(4., y));
            }
        }
        "globe" | "network" | "safari" => {
            p.circle_stroke(c, 7., stroke);
            line(vec2(-7., 0.), vec2(7., 0.));
            line(vec2(0., -7.), vec2(0., 7.));
        }
        "magnifyingglass" => {
            p.circle_stroke(c - vec2(2., 2.), 5., stroke);
            line(vec2(2., 2.), vec2(7., 7.));
        }
        "checkmark" | "checkmark.circle" | "checkmark.circle.fill" => {
            line(vec2(-6., 0.), vec2(-2., 5.));
            line(vec2(-2., 5.), vec2(7., -5.));
        }
        _ => {
            p.rect_filled(Rect::from_center_size(c, vec2(12., 12.)), 2., ink);
            p.circle_filled(c - vec2(0., 6.), 2.7, ink);
            p.circle_filled(c + vec2(6., 0.), 2.7, ink);
        }
    }
}

pub(super) fn item(ui: &mut Ui, row: &Value, selected: bool, grid: bool) -> egui::Response {
    let subtitle = field(row, "subtitle");
    let title = field(row, "title");
    let height = if grid {
        80.
    } else if subtitle.is_empty() {
        38.
    } else {
        48.
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter_at(rect);
    let visuals = ui.visuals();
    let ink = visuals.text_color();
    let accent = visuals.hyperlink_color;
    if selected || response.hovered() || grid {
        let fill = if selected {
            visuals.selection.bg_fill.gamma_multiply(0.55)
        } else if response.hovered() {
            visuals.widgets.hovered.bg_fill
        } else {
            visuals.faint_bg_color
        };
        p.rect_filled(rect, 7., fill);
    }
    let c = if grid {
        rect.center_top() + vec2(0., 24.)
    } else {
        rect.left_center() + vec2(21., 0.)
    };
    tile(&p, Rect::from_center_size(c, vec2(28., 28.)), row, accent);
    let accessory = field(row, "accessory");
    let mut clip = rect.shrink(4.);
    if !grid && !accessory.is_empty() {
        let mut right = clip;
        right.min.x = right.right() - (right.width() * 0.3).min(120.);
        let r = p.with_clip_rect(right).text(
            right.right_center(),
            Align2::RIGHT_CENTER,
            accessory,
            FontId::proportional(12.),
            visuals.weak_text_color(),
        );
        clip.max.x = r.left().max(right.left()) - 6.;
    }
    let origin = if grid {
        c + vec2(0., 27.)
    } else {
        c + vec2(21., if subtitle.is_empty() { 0. } else { -8. })
    };
    let align = if grid {
        Align2::CENTER_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    let text = p.with_clip_rect(clip);
    text.text(origin, align, title, FontId::proportional(14.), ink);
    if !subtitle.is_empty() {
        text.text(
            origin + vec2(0., 16.),
            align,
            subtitle,
            FontId::proportional(12.),
            visuals.weak_text_color(),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_reference_heading_prefixes_change_the_text() {
        let text = "# Title\n## 項目\n### Three\n\n#### Four\n#No space\n  # Indented\n![x](file:blocked)\n<iframe>\n[docs](https://example.test)";
        let style = egui::Style::default();
        let job = layout(&style, text);
        assert_eq!(
            job.text,
            "Title\n項目\nThree\n\n#### Four\n#No space\n  # Indented\n![x](file:blocked)\n<iframe>\n[docs](https://example.test)"
        );
        assert_eq!(
            job.sections[0].format.color,
            style.visuals.strong_text_color()
        );
        assert!(
            job.sections
                .iter()
                .all(|part| part.format.line_height == Some(18.))
        );
        assert_eq!(
            layout(&style, &"x\n".repeat(4097)).text.lines().count(),
            4096
        );
    }

    #[test]
    fn rendering_untrusted_text_and_named_icons_produces_no_platform_commands() {
        let ctx = egui::Context::default();
        let meta = json!({"title":"Test","detail":"# Notes\n![x](https://example.test/image.png)\n<script>","attributes":[{"label":"Data","value":"file:blocked"}],"pin_bottom":true});
        for width in [400., 750.] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), vec2(width, 900.))),
                ..Default::default()
            };
            let output=ctx.run(input,|ctx|{
                egui::CentralPanel::default().show(ctx,|ui|{
                    document(ui,&meta,0.0);
                    for (n,icon) in ["number","newspaper","arrow.triangle.branch","file:blocked"].into_iter().enumerate(){
                        let row=json!({"icon":icon,"title":"Record","subtitle":"Example","accessory":"Preview","tint":"amber"});
                        let response=item(ui,&row,n==0,n%2==1);
                        assert!(!response.clicked());
                    }
                    split(ui,&meta);
                });
            });
            assert!(output.platform_output.commands.is_empty());
            assert!(!output.shapes.is_empty());
        }
    }

    #[test]
    fn keyboard_scrolling_moves_the_document_not_the_surrounding_panel() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let meta = serde_json::json!({"title":"Article","detail":"Line\n".repeat(100)});
        for (key, mods, expected) in [
            (Key::PageDown, Modifiers::NONE, 144.0),
            (Key::ArrowDown, Modifiers::NONE, 162.0),
            (Key::ArrowUp, Modifiers::SHIFT, 18.0),
            (Key::ArrowUp, Modifiers::NONE, 0.0),
        ] {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), vec2(420., 750.))),
                ..Default::default()
            };
            for pressed in [true, false] {
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    modifiers: mods,
                    pressed,
                    repeat: false,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let delta =
                        super::super::navigation::detail_delta(ui, ui.make_persistent_id("query"));
                    let outer = egui::ScrollArea::vertical()
                        .max_height(500.)
                        .show(ui, |ui| {
                            let id = ui
                                .make_persistent_id(egui::Id::new(("plugin-document", "Article")));
                            document(ui, &meta, delta);
                            ui.add_space(700.);
                            egui::scroll_area::State::load(ctx, id).unwrap().offset.y
                        });
                    assert_eq!(outer.inner, expected);
                    assert_eq!(outer.state.offset.y, 0.0);
                });
            });
        }
    }
}
