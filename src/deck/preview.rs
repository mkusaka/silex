use super::{Cards, Clip, Color32, Kind, Launcher, egui, online_enabled};
pub(super) fn swatch(clip: &Clip) -> Option<(Color32, String, String)> {
    if clip.kind != Kind::Color {
        return None;
    }
    let ("color", hex, details, _) = silex::answers::row(&clip.text)? else {
        return None;
    };
    let ink = Color32::from_hex(&hex).ok()?;
    Some((ink, hex, details))
}
/// The row is a bounded summary only. The underlying clip remains exact.
pub(super) fn row_text(text: &str) -> String {
    const MAX: usize = 96;
    let mut out = String::with_capacity(MAX + 4);
    let mut space = false;
    for ch in text.chars() {
        if ch.is_ascii_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(ch);
        if out.len() > MAX {
            out.truncate(out.floor_char_boundary(MAX - '…'.len_utf8()));
            out.truncate(out.trim_end().len());
            out.push('…');
            break;
        }
    }
    out
}

pub(crate) fn relative_time(now: i64, copied: i64) -> String {
    let age = now.saturating_sub(copied);
    match age {
        ..5 => "just now".into(),
        5..60 => format!("{age}s ago"),
        60..3600 => format!("{}m ago", age / 60),
        3600..86400 => format!("{}h ago", age / 3600),
        _ => format!("{}d ago", age / 86400),
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    clip: &Clip,
    height: f32,
    links: &mut Cards,
    app: &Launcher,
    texture: Option<&egui::TextureHandle>,
) -> bool {
    let image = clip.kind == Kind::Image;
    let rich = !clip.html.is_empty() || !clip.rtf.is_empty();
    let kind = match clip.kind {
        Kind::Code if rich => "Code · Rich Text",
        Kind::Text if rich => "Rich Text",
        Kind::Text => "Text",
        Kind::Code => "Code",
        Kind::Link => "Link",
        Kind::Image => "Image",
        Kind::Color => "Color",
    };
    let body = if image {
        clip.ocr.as_deref().unwrap_or(if texture.is_some() {
            ""
        } else {
            "Image preview unavailable"
        })
    } else {
        clip.text.as_str()
    };
    let h = (height - 116.).max(50.);
    let width = ui.available_width();
    let card = egui::Frame::new()
        .fill(Color32::from_gray(35))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2((width - 24.).max(60.), h - 24.));
            egui::ScrollArea::vertical()
                .id_salt(("clip-preview", clip.at))
                .max_height(h - 24.)
                .show(ui, |ui| {
                    if let Some(texture) = texture {
                        let size = texture.size_vec2();
                        let scale = (ui.available_width() / size.x)
                            .min((h - 28.) / size.y)
                            .min(1.);
                        ui.vertical_centered(|ui| {
                            ui.image((texture.id(), size * scale));
                        });
                    }
                    if let Some((ink, hex, details)) = swatch(clip) {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 60.),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(rect, 5., ink);
                        ui.monospace(hex);
                        for value in details.split("  ·  ") {
                            ui.weak(value);
                        }
                        return;
                    }
                    if let Some(card) = links.lookup(clip) {
                        ui.strong(&card.title);
                        if card.verified && !card.author.is_empty() {
                            ui.weak("Verified author");
                        }
                        ui.weak(if card.subtitle.is_empty() {
                            &card.site
                        } else {
                            &card.subtitle
                        });
                        let meta = [
                            &card.author,
                            &card.reference,
                            &card.badge,
                            &card.stats[0],
                            &card.stats[1],
                            &card.stats[2],
                            &card.date,
                        ]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("   ·   ");
                        if !meta.is_empty() {
                            ui.weak(meta);
                        }
                        if !card.body.is_empty() && card.body != card.title {
                            ui.add(egui::Label::new(&card.body).wrap());
                        }
                        ui.add_space(8.);
                    }
                    let snippet = body.chars().take(8192).collect::<String>();
                    if clip.kind == Kind::Code {
                        let mut job = crate::highlight::clipboard(&snippet);
                        let mono = egui::FontId::monospace(11.5);
                        let limit = ui.fonts_mut(|fonts| fonts.glyph_width(&mono, '0')) * 48.;
                        job.wrap.max_width = ui.available_width().min(limit);
                        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                        ui.add_space(3.5);
                        ui.add(egui::Label::new(galley).selectable(true));
                    } else {
                        ui.add(egui::Label::new(&snippet).wrap());
                    }
                    if clip.kind == Kind::Link && !app.demo {
                        ui.add_space(6.);
                        links.controls(ui, clip, online_enabled(app));
                    }
                    if snippet.len() != body.len() {
                        ui.weak("Preview truncated");
                    }
                });
        });
    let inspect = image && {
        let button = ui.interact(
            card.response.rect,
            egui::Id::new("clipboard-image-card"),
            egui::Sense::click(),
        );
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Preview image")
        });
        button
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Preview image and recognized text")
            .clicked()
    };
    ui.add_space(10.);
    let details = if image {
        format!("{} × {} px", clip.width, clip.height)
    } else if body.lines().count() <= 1 {
        format!("{} chars", body.chars().count())
    } else {
        format!(
            "{} lines · {} chars",
            body.lines().count(),
            body.chars().count()
        )
    };
    let time = relative_time(chrono::Utc::now().timestamp(), clip.at);
    let mut rows = Vec::new();
    if !app.demo && !clip.app.is_empty() {
        rows.push(("From", clip.app.as_str()));
    }
    let link = links.lookup(clip);
    if let Some(card) = &link {
        rows.push(("Host", card.site.as_str()));
    } else {
        if !image {
            rows.push(("Type", kind));
        }
        rows.push(("Size", details.as_str()));
    }
    rows.push(("Copied", time.as_str()));
    if clip.pinned {
        rows.push(("Pinned", "Yes"));
    }
    for (field, text) in rows {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(field)
                    .size(12.)
                    .color(Color32::from_gray(143)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .size(12.)
                            .color(Color32::from_gray(193)),
                    )
                    .truncate(),
                );
            });
        });
    }
    inspect
}

#[test]
fn color_preview_supports_alpha_and_functional_notation() {
    for raw in ["#abc", "#FF000080", "rgb(46 52 64)", "hsl(220, 16%, 22%)"] {
        let clip = Clip::text(raw.into(), 0);
        let (_, hex, detail) = swatch(&clip).unwrap();
        assert!(hex.starts_with('#'));
        assert!(detail.contains("hsl") && detail.contains("oklch"));
    }
}

#[test]
fn row_summaries_collapse_whitespace_and_truncate_on_a_utf8_boundary() {
    assert_eq!(
        row_text(
            "   fn	 test()
  { 1 }
"
        ),
        "fn test() { 1 }"
    );
    assert_eq!(row_text("日 本　語"), "日 本　語");
    let full = "語".repeat(32);
    assert_eq!(row_text(&full), full);
    assert_eq!(row_text(&(full + "!")), format!("{}…", "語".repeat(31)));
    let summary = row_text(&format!("{} 🙂🙂", "a".repeat(92)));
    assert_eq!(summary, format!("{}…", "a".repeat(92)));
}

#[test]
fn relative_age_handles_future_timestamps_and_unit_boundaries() {
    for (elapsed, expected) in [
        (-3, "just now"),
        (4, "just now"),
        (5, "5s ago"),
        (59, "59s ago"),
        (60, "1m ago"),
        (3600, "1h ago"),
        (86400, "1d ago"),
    ] {
        assert_eq!(relative_time(elapsed, 0), expected);
    }
}
