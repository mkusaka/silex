//! Offline sample based on Switchblade v0.1.3 dictionary_demo.blood.
mod navigation;
mod samples;
use super::*;
use egui::{Align2, FontId, Rect, Sense, Stroke, vec2};
pub(super) use navigation::Navigation;
pub(super) use services::dictionary::sample;

pub(super) fn demo_entry(raw: &str) -> Option<Entry> {
    samples::canonical(services::dictionary_query(raw).1).map(samples::entry)
}

impl ServicesPanel {
    pub(super) fn dictionary_demo(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let rect = ui.max_rect().expand(8.);
        let scale = (rect.width() / 750.)
            .min(rect.height() / 460.)
            .clamp(0.5, 1.7);
        let point =
            |x: f32, y: f32| rect.min + vec2(rect.width() * x / 750., rect.height() * y / 460.);
        let has_history = self.previous_word().is_some();
        let query_right = if has_history { 660. } else { 722. };
        if !self.dictionary_actions_open() {
            crate::desktop::demo_edit::field(
                ui,
                Rect::from_min_max(point(51., 16.), point(query_right, 46.)),
                "dictionary-search",
                &mut self.query,
                &mut self.editing,
                19. * scale,
                false,
            );
        }
        let painter = ui.painter();
        let fg = Color32::from_rgb(223, 226, 231);
        let dim = Color32::from_rgb(136, 144, 153);
        let accent = Color32::from_rgb(185, 211, 247);
        let line = Stroke::new(1.2_f32, Color32::from_gray(39));
        let label = |x, y, size: f32, text: &str, color| {
            painter.text(
                point(x, y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(size * scale),
                color,
            );
        };
        let styled = |x, y, parts: &[(&str, f32, Color32, bool)]| {
            let mut job = egui::text::LayoutJob::default();
            for &(text, size, color, italics) in parts {
                job.append(
                    text,
                    0.,
                    egui::TextFormat {
                        font_id: FontId::proportional(size * scale),
                        italics,
                        color,
                        ..Default::default()
                    },
                );
            }
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            painter.galley(point(x, y) - vec2(0., galley.size().y * 0.5), galley, fg);
        };
        let hit = |x, y, width: f32, key: &str| {
            ui.interact(
                Rect::from_center_size(point(x, y), vec2(width, 32.) * scale),
                ui.id().with(key),
                Sense::click(),
            )
            .clicked()
        };
        for y in [24., 32.] {
            painter.line_segment([point(30., y), point(26., 28.)], Stroke::new(1.4_f32, fg));
        }
        if hit(28., 28., 36., "back") && !self.dictionary_back() {
            let _ = app.set_mode("root");
            return;
        }
        if has_history {
            let pill = Rect::from_min_max(point(676., 14.), point(736., 42.));
            let back = ui.interact(
                pill.expand(3. * scale),
                ui.id().with("dictionary-history"),
                Sense::click(),
            );
            painter.rect_filled(
                pill,
                14. * scale,
                Color32::from_gray(if back.hovered() { 56 } else { 37 }),
            );
            label(683., 28., 13., "←", dim);
            label(700., 28., 13., "Back", fg);
            if back.clicked() && self.navigation.menu.is_none() {
                self.dictionary_back();
                return;
            }
        }
        if self.navigation.menu.is_some() {
            label(51., 28., 19., &self.query, fg);
        } else if !self.editing {
            let selection =
                painter.layout_no_wrap(self.query.clone(), FontId::proportional(19. * scale), fg);
            let right = (53. + selection.size().x / scale).min(query_right);
            painter.rect_filled(
                Rect::from_min_max(point(49., 15.), point(right, 41.)),
                5,
                Color32::from_rgb(18, 40, 99),
            );
            label(51., 28., 19., &self.query, fg);
        }
        let (tab, term) = services::dictionary_query(&self.query);
        let canonical = samples::canonical(term);
        if self.dictionary.as_ref().map(|entry| entry.word.as_str()) != canonical {
            self.dictionary = canonical.map(samples::entry);
            self.navigation.index = 0;
            if term != self.query.trim() {
                self.tab = tab;
            }
        }
        let Some(entry) = &self.dictionary else {
            label(19., 169., 19., "No definition found", fg);
            label(
                19.,
                201.,
                14.,
                "Check the spelling or try a suggestion below.",
                dim,
            );
            let bounds = Rect::from_min_max(point(19., 230.), point(731., 410.));
            for (index, (word, pill)) in samples::suggestions(painter, bounds, scale)
                .into_iter()
                .enumerate()
            {
                let hit = ui.interact(
                    pill,
                    ui.id().with(("dictionary-suggestion", word)),
                    Sense::click(),
                );
                let active = self.navigation.index == index || hit.hovered();
                painter.rect_filled(
                    pill,
                    13. * scale,
                    Color32::from_gray(if active { 61 } else { 40 }),
                );
                painter.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    word,
                    FontId::proportional(14. * scale),
                    if active { fg } else { accent },
                );
                if hit.clicked() && self.navigation.menu.is_none() {
                    self.follow_word(app, word.into());
                    return;
                }
            }
            let mut footer = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(point(376., 423.), point(734., 453.)))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            use crate::desktop::results::shortcut;
            let cmd = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            if shortcut(&mut footer, "Actions", &[cmd, "K"]).clicked() {
                self.navigation.open();
            }
            if shortcut(&mut footer, "Look Up", &["Enter"]).clicked()
                && let Some(word) = samples::SUGGESTIONS.get(self.navigation.index)
            {
                self.follow_word(app, (*word).into());
            }
            return;
        };
        let kind = match entry.word.as_str() {
            "ephemeral" => "adjective · noun",
            "perspicacious" => "adjective",
            _ => "noun",
        };
        let width = |t: &str, size: f32| {
            painter
                .layout_no_wrap(t.into(), FontId::proportional(size * scale), fg)
                .size()
                .x
                / scale
        };
        let heading = crate::desktop::fonts::dictionary_font(ui.ctx(), true, 24. * scale)
            .unwrap_or_else(|| FontId::proportional(27. * scale));
        let example_font = crate::desktop::fonts::dictionary_font(ui.ctx(), false, 13. * scale);
        let word = painter.text(
            point(19., 78.),
            Align2::LEFT_CENTER,
            &entry.word,
            heading,
            Color32::from_gray(246),
        );
        let syllable_x = (word.width() / scale + 31.).max(162.);
        label(syllable_x, 81., 13.5, &entry.syllables, dim);
        label(
            (syllable_x + width(&entry.syllables, 13.5) + 10.).max(249.),
            81.,
            13.5,
            &format!("/{}/", entry.pronunciation),
            accent,
        );
        styled(640., 81., &[(kind, 13., Color32::from_gray(181), true)]);
        let thesaurus = if entry.synonyms.is_empty() {
            "Thesaurus".into()
        } else {
            format!("Thesaurus  {}", entry.synonyms.len())
        };
        painter.line_segment([point(19., 125.), point(731., 125.)], line);
        for (i, (x, w, title)) in [
            (19., 66., "Definitions"),
            (107., 86., thesaurus.as_str()),
            (214., 84., "Etymology"),
        ]
        .into_iter()
        .enumerate()
        {
            if hit(x + w * 0.5, 110., w, title) {
                self.tab = i;
            }
            label(x, 110., 14., title, if self.tab == i { fg } else { dim });
            if self.tab == i {
                painter.line_segment([point(x, 125.), point(x + w, 125.)], Stroke::new(2_f32, fg));
            }
        }
        if let Some(previous) = self.previous_word() {
            painter.text(
                point(731., 110.),
                Align2::RIGHT_CENTER,
                format!("{previous}  ›  {}", entry.word),
                FontId::proportional(13. * scale),
                dim,
            );
        }
        match self.tab {
            1 if entry.synonyms.is_empty() && entry.antonyms.is_empty() => {
                label(19., 154., 14., "No thesaurus entry for this word", dim);
            }
            1 => {
                label(19., 154., 14., "Synonyms", accent);
                label(19., 315., 14., "Antonyms", accent);
                let mut follow = None;
                for (i, term) in entry.synonyms.iter().chain(&entry.antonyms).enumerate() {
                    let (x, y) = if i < entry.synonyms.len() {
                        (25. + (i % 3) as f32 * 220., 183. + (i / 3) as f32 * 28.)
                    } else {
                        (25. + (i - entry.synonyms.len()) as f32 * 164., 342.)
                    };
                    let pill = Rect::from_min_size(point(x - 6., y - 12.), vec2(145., 24.) * scale);
                    let response = ui.interact(pill, ui.id().with(("term", i)), Sense::click());
                    if self.navigation.index == i || response.hovered() {
                        painter.rect_filled(pill, 6., Color32::from_gray(46));
                    }
                    if response.clicked() {
                        self.navigation.index = i;
                        follow = Some(term.clone());
                    }
                    label(x, y, 15., term, fg);
                }
                if let Some(word) = follow {
                    self.follow_word(app, word);
                    return;
                }
            }
            2 => {
                for (i, text) in entry.etymology.iter().enumerate() {
                    label(19., 157. + i as f32 * 31., 15., text, fg);
                }
            }
            _ => {
                styled(
                    19.,
                    150.,
                    &[(kind.split(" · ").next().unwrap_or(kind), 14., accent, true)],
                );
                if entry.word == "ephemeral" {
                    styled(19., 284., &[("noun", 14., accent, true)]);
                    painter.line_segment([point(19., 262.), point(731., 262.)], line);
                }
                for (i, definition) in entry.definitions.iter().enumerate() {
                    let y = [174., 224., 308.][i];
                    let x = if i == 1 { 57. } else { 43. };
                    label(
                        if i == 1 { 45. } else { 25. },
                        y,
                        14.,
                        if i == 1 { "·" } else { "1" },
                        dim,
                    );
                    let (meaning, example) =
                        definition.split_once(" — ").unwrap_or((definition, ""));
                    if let Some(rest) = meaning.strip_prefix("(botany)") {
                        styled(
                            x,
                            y,
                            &[("(botany)", 14.5, dim, true), (rest, 14.5, fg, false)],
                        );
                    } else {
                        label(x, y, 14.5, meaning, fg);
                    }
                    if !example.is_empty() {
                        let quoted = format!("“{example}”");
                        if let Some(font) = &example_font {
                            painter.text(
                                point(x, y + 21.),
                                Align2::LEFT_CENTER,
                                quoted,
                                font.clone(),
                                dim,
                            );
                        } else {
                            styled(x, y + 21., &[(&quoted, 13.8, dim, true)]);
                        }
                    }
                }
                if !entry.derivatives.is_empty() {
                    label(19., 365., 12., "DERIVATIVES", dim);
                }
                let mut parts = Vec::new();
                for derivative in &entry.derivatives {
                    if !parts.is_empty() {
                        parts.push(("   ·   ", 13., dim, false));
                    }
                    let (word, part) = derivative.split_once("  ").unwrap_or((derivative, ""));
                    parts.extend([
                        (word, 14., fg, false),
                        ("  ", 12., dim, false),
                        (part, 13., dim, true),
                    ]);
                }
                styled(19., 389., &parts);
            }
        }
        let spine = Stroke::new(1.2_f32, dim);
        painter.rect_stroke(
            Rect::from_min_max(point(22., 433.), point(30., 443.)),
            1.,
            spine,
            egui::StrokeKind::Inside,
        );
        painter.line_segment([point(24., 434.), point(24., 442.)], spine);
        painter.line_segment([point(25., 436.), point(29., 436.)], spine);
        label(39., 438., 13., &entry.source, dim);
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(point(376., 423.), point(734., 453.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        footer.spacing_mut().item_spacing.x = 8.;
        footer.visuals_mut().override_text_color = Some(Color32::from_gray(166));
        let ctrl = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        use crate::desktop::results::shortcut;
        if shortcut(&mut footer, "Actions", &[ctrl, "K"]).clicked() {
            self.navigation.open();
        }
        let tab = shortcut(&mut footer, "Tab", &[" "]);
        // The bundled monospace face supplies the Tab glyph on every platform.
        footer.painter().text(
            tab.rect.right_center() - vec2(12.5, 0.),
            Align2::CENTER_CENTER,
            "⇥",
            FontId::monospace(12.),
            fg,
        );
        if tab.clicked() {
            self.tab = (self.tab + 1) % 3;
        }
        footer.visuals_mut().override_text_color = Some(fg);
        let copy = match self.tab {
            1 if self.related().is_some() => "Copy",
            2 if !entry.etymology.is_empty() => "Copy Origin",
            0 if !entry.definitions.is_empty() => "Copy Def",
            _ => return,
        };
        shortcut(&mut footer, copy, &[ctrl, "C"])
            .on_hover_text("Offline demo · Clipboard unchanged");
        if self.tab == 1
            && shortcut(&mut footer, "Look Up", &["Enter"]).clicked()
            && let Some(term) = self.related().map(str::to_owned)
        {
            self.follow_word(app, term);
        }
    }
}

#[test]
fn offline_search_replaces_selected_word_without_a_provider() {
    let mut app = Launcher::new(Default::default(), true);
    let mut panel = ServicesPanel {
        query: "ephemeral".into(),
        dictionary: Some(sample()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for events in [vec![], vec![egui::Event::Text("brief".into())]] {
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.dictionary_demo(ui, &mut app));
            },
        );
    }
    assert_eq!(panel.query, "brief");
    assert!(panel.editing);
}

#[test]
fn miss_pills_consume_pointer_clicks_and_drop_copy_hints() {
    let mut app = Launcher::new(Default::default(), true);
    let mut panel = ServicesPanel {
        query: "zzqxx".into(),
        editing: true,
        demo: true,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let pos = egui::pos2(48., 244.);
    for pressed in [None, Some(true), Some(false)] {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
            ..Default::default()
        };
        if let Some(pressed) = pressed {
            input.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ];
        }
        let result = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.dictionary_demo(ui, &mut app));
        });
        if pressed.is_none() {
            let labels: Vec<_> = result
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert!(!labels.contains(&"Back"));
            assert!(labels.contains(&"Look Up"));
            assert!(labels.contains(&"Actions"));
            assert!(!labels.contains(&"Copy Def"));
        }
        assert!(result.platform_output.commands.is_empty());
    }
    assert_eq!(panel.query, "ephemeral");
    assert!(panel.task.is_none());
}

#[test]
fn trailing_back_replaces_the_breadcrumb_with_the_previous_entry() {
    let mut app = Launcher::new(Default::default(), true);
    let mut panel = ServicesPanel {
        query: "ephemeral".into(),
        dictionary: Some(sample()),
        demo: true,
        ..Default::default()
    };
    panel.follow_word(&app, "serendipity".into());
    let ctx = egui::Context::default();
    let pos = egui::pos2(704., 28.);
    for pressed in [None, Some(true), Some(false)] {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
            ..Default::default()
        };
        if let Some(pressed) = pressed {
            input.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ];
        }
        let result = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.dictionary_demo(ui, &mut app));
        });
        if pressed.is_none() {
            for expected in ["Back", "ephemeral  ›  serendipity"] {
                assert!(result.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == expected)));
            }
        }
    }
    assert_eq!(panel.query, "ephemeral");
    assert!(panel.previous_word().is_none() && panel.task.is_none());
}

#[test]
fn root_preview_opens_the_requested_tab_without_copying_the_answer() {
    let mut app = Launcher::new(Default::default(), true);
    app.mode = "dictionary".into();
    let mut panel = ServicesPanel::default();
    let ctx = egui::Context::default();
    for (query, tab) in [
        ("def pansies", 0),
        ("SYN pansies", 1),
        ("origin pansies", 2),
    ] {
        panel.prefill_dictionary(&app, &ctx, query);
        assert_eq!(panel.tab, tab);
        assert_eq!(panel.query, "pansies");
        assert_eq!(panel.dictionary.as_ref().unwrap().word, "pansy");
        assert!(panel.task.is_none());
    }
}
