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
pub(super) fn show(
    ui: &mut egui::Ui,
    clip: &Clip,
    height: f32,
    links: &mut Cards,
    app: &Launcher,
    texture: Option<&egui::TextureHandle>,
) {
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
    egui::Frame::new()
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
                        ui.weak(if card.subtitle.is_empty() {
                            &card.site
                        } else {
                            &card.subtitle
                        });
                        let meta = [
                            &card.author,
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
                        let mut job = egui::text::LayoutJob::default();
                        for word in snippet
                            .split_inclusive(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        {
                            let key = word
                                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                            let ink = match key {
                                "fn" | "if" | "else" | "let" | "struct" | "SELECT" | "FROM"
                                | "WHERE" | "LIMIT" => Color32::from_rgb(238, 141, 115),
                                "u64" | "i32" | "usize" | "true" | "false" => {
                                    Color32::from_rgb(139, 191, 228)
                                }
                                _ => Color32::from_gray(221),
                            };
                            job.append(
                                word,
                                0.,
                                egui::TextFormat::simple(egui::FontId::monospace(12.), ink),
                            );
                        }
                        ui.add(egui::Label::new(job).wrap());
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
    ui.add_space(12.);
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
    let age = chrono::Utc::now().timestamp().saturating_sub(clip.at);
    let time = if age < 60 {
        "just now".into()
    } else if age < 3600 {
        format!("{}m ago", age / 60)
    } else if age < 86400 {
        format!("{}h ago", age / 3600)
    } else {
        format!("{}d ago", age / 86400)
    };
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
