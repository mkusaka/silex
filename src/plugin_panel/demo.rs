//! Built-in host list fixture. No extension, grant or system service is needed.
use eframe::egui::{self, Align2, Color32 as C, FontId, Key, Rect, Sense, Stroke, Ui, vec2};

struct Story {
    title: &'static str,
    subtitle: &'static str,
    keywords: [&'static str; 2],
    comments: &'static str,
    detail: &'static str,
    actions: &'static [&'static str],
    tint: C,
    ink: C,
}

static STORIES: [Story; 2] = [
    Story {
        title: "Pure-Blood WebAssembly Sandbox",
        subtitle: "example.org · 142 points",
        keywords: ["wasm", "sandbox"],
        comments: "38",
        detail: "Fuel-metered, zero-FFI WebAssembly plugins running natively inside Switchblade.\n\nEach command declares its exact capabilities in switchblade.toml.",
        actions: &["Open Story", "Copy Link"],
        tint: C::from_rgb(107, 76, 29),
        ink: C::from_rgb(255, 202, 112),
    },
    Story {
        title: "Deterministic UI Snapshots",
        subtitle: "example.org · 89 points",
        keywords: ["ui", "testing"],
        comments: "19",
        detail: "Every plugin view renders through native Switchblade chrome with zero custom webviews.",
        actions: &["Open Story"],
        tint: C::from_rgb(40, 76, 148),
        ink: C::from_rgb(161, 203, 255),
    },
];

const MUTED: C = C::from_rgb(150, 156, 164);
const SECONDARY: C = C::from_rgb(182, 189, 197);
const BODY: C = C::from_rgb(222, 226, 229);
const ACTIVE: C = C::from_rgb(37, 37, 38);
const CARD: C = C::from_rgb(33, 34, 34);

fn filtered(query: &str) -> Vec<&'static Story> {
    let q = query.trim().to_lowercase();
    STORIES
        .iter()
        .filter(|row| {
            [row.title, row.subtitle, row.keywords[0], row.keywords[1]]
                .iter()
                .any(|s| s.to_lowercase().contains(&q))
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Stories {
    query: String,
    editing: bool,
    selection: usize,
    menu: Option<usize>,
    preview: Option<&'static str>,
}

fn icon(p: &egui::Painter, at: egui::Pos2, ink: C) {
    p.rect_stroke(
        Rect::from_center_size(at, vec2(7.5, 7.5)),
        2,
        Stroke::new(1_f32, ink),
        egui::StrokeKind::Middle,
    );
    p.circle_filled(at, 1., ink);
}

fn detail(p: &egui::Painter, card: Rect, story: &Story) {
    p.rect_filled(card, 10, CARD);
    let p = p.with_clip_rect(card.shrink(10.));
    let start = card.min + vec2(14., 16.);
    for offset in [0., 0.45] {
        p.text(
            start + vec2(offset, 0.),
            Align2::LEFT_TOP,
            story.title,
            FontId::proportional(15.),
            C::from_gray(247),
        );
    }
    p.text(
        start + vec2(0., 23.),
        Align2::LEFT_TOP,
        story.subtitle,
        FontId::proportional(12.),
        SECONDARY,
    );
    let mut job = egui::text::LayoutJob::simple(
        story.detail.into(),
        FontId::proportional(12.5),
        BODY,
        card.width() - 28.,
    );
    job.sections[0].format.line_height = Some(18.);
    p.galley(start + vec2(0., 46.), p.layout_job(job), BODY);
}

impl Stories {
    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        let bounds = ui.max_rect().expand(8.);
        let w = bounds.width();
        let h = bounds.height();
        let at = |x, y| bounds.min + vec2(x, y);
        let rect = |x, y, width, height| Rect::from_min_size(at(x, y), vec2(width, height));
        let p = ui.painter_at(bounds);
        let text = |x, y, s: &str, size, ink| {
            p.text(
                at(x, y),
                Align2::LEFT_CENTER,
                s,
                FontId::proportional(size),
                ink,
            );
        };
        let hit = |ui: &mut Ui, r: Rect, id: &str| {
            ui.interact(r, ui.id().with(("demo-stories", id)), Sense::click())
                .clicked()
        };
        p.add(egui::Shape::line(
            vec![at(30., 24.), at(26., 28.), at(30., 32.)],
            Stroke::new(1.3_f32, BODY),
        ));
        if hit(ui, rect(8., 8., 36., 40.), "back") {
            if self.menu.take().is_none() {
                return true;
            }
            self.preview = None;
        }
        let (toggle, down, up, mut submit) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, Key::K),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
            )
        });
        let before = self.query.clone();
        crate::desktop::demo_edit::field(
            ui,
            rect(50., 16., w - 106., 28.),
            "story-filter",
            &mut self.query,
            &mut self.editing,
            19.,
            false,
        );
        if self.query.is_empty() {
            text(51., 28., "Filter stories…", 19., C::from_rgb(139, 145, 154));
            if !self.editing {
                p.rect_filled(rect(49.5, 16.5, 1.5, 23.), 1, C::from_rgb(86, 148, 245));
            }
        }
        if self.query != before {
            self.selection = 0;
            self.menu = None;
            self.preview = None;
        }
        let rows = filtered(&self.query);
        text(w - 26., 28., &rows.len().to_string(), 11., MUTED);
        let split = w * 0.44;
        p.vline(
            at(split, 0.).x,
            at(0., 64.).y..=at(0., h - 44.).y,
            Stroke::new(1_f32, ACTIVE),
        );
        let footer = h - 22.;
        icon(&p, at(26., footer), MUTED);
        text(
            39.,
            footer,
            self.preview.unwrap_or("Demo Plugin"),
            12.,
            MUTED,
        );
        if rows.is_empty() {
            text(20., 84., "No results", 14., MUTED);
            return false;
        }
        if toggle || hit(ui, rect(w - 130., h - 42., 120., 38.), "actions") {
            self.menu = if self.menu.is_none() { Some(0) } else { None };
            self.preview = None;
        }
        if up || down {
            let current = self.menu.as_mut().unwrap_or(&mut self.selection);
            *current = if up {
                current.saturating_sub(1)
            } else {
                current.saturating_add(1)
            };
            self.preview = None;
        }
        self.selection = self.selection.min(rows.len() - 1);
        for (i, row) in rows.iter().enumerate() {
            let y = 82. + 36. * i as f32;
            let r = rect(12., y - 18., split - 24., 36.);
            let response = ui.interact(r, ui.id().with(row.title), Sense::click());
            if response.clicked() {
                self.selection = i;
                self.menu = None;
                self.preview = None;
                submit |= response.double_clicked();
                ui.ctx().request_repaint();
            }
            let ink = if self.selection == i {
                p.rect_filled(r, 10, ACTIVE);
                SECONDARY
            } else {
                MUTED
            };
            p.circle_filled(at(30., y), 10.5, row.tint);
            p.circle_stroke(
                at(30., y),
                10.,
                Stroke::new(1_f32, row.ink.gamma_multiply(0.5)),
            );
            icon(&p, at(30., y), row.ink);
            let labels = p.with_clip_rect(rect(50., y - 18., split - 90., 36.));
            labels.text(
                at(51., y - 6.),
                Align2::LEFT_CENTER,
                row.title,
                FontId::proportional(13.5),
                BODY,
            );
            labels.text(
                at(51., y + 7.),
                Align2::LEFT_CENTER,
                row.subtitle,
                FontId::proportional(12.),
                ink,
            );
            text(split - 34., y, row.comments, 12., ink);
        }
        let story = rows[self.selection];
        detail(&p, rect(split + 16., 64., w - split - 35., h - 116.), story);
        text(w - 228., footer, story.actions[0], 12., BODY);
        text(w - 120., footer, "Actions", 12., MUTED);
        for (x, width, key) in [
            (w - 148., 20., ""),
            (w - 57., 29., "Ctrl"),
            (w - 29., 20., "K"),
        ] {
            let r = Rect::from_center_size(at(x, footer), vec2(width, 20.));
            p.rect_filled(r, 4, C::from_rgb(40, 41, 41));
            p.rect_stroke(
                r,
                4,
                Stroke::new(1_f32, C::from_gray(57)),
                egui::StrokeKind::Inside,
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                key,
                FontId::proportional(11.5),
                SECONDARY,
            );
        }
        p.add(egui::Shape::line(
            vec![
                at(w - 144., footer - 3.),
                at(w - 144., footer + 1.),
                at(w - 152., footer + 1.),
            ],
            Stroke::new(1_f32, SECONDARY),
        ));
        p.add(egui::Shape::line(
            vec![
                at(w - 150., footer - 1.),
                at(w - 152., footer + 1.),
                at(w - 150., footer + 3.),
            ],
            Stroke::new(1_f32, SECONDARY),
        ));
        if hit(ui, rect(w - 232., h - 42., 98., 38.), "primary") {
            self.menu = None;
            submit = true;
        }
        if let Some(index) = &mut self.menu {
            *index = (*index).min(story.actions.len() - 1);
            let top = h - 56. - 32. * story.actions.len() as f32;
            p.rect_filled(rect(w - 220., top, 200., h - 44. - top), 10, ACTIVE);
            for (i, title) in story.actions.iter().enumerate() {
                let y = top + 6. + 32. * i as f32;
                let item = rect(w - 214., y, 188., 32.);
                if hit(ui, item, title) {
                    *index = i;
                    submit = true;
                }
                if *index == i {
                    p.rect_filled(item, 6, C::from_gray(57));
                }
                text(w - 202., y + 16., title, 13., BODY);
            }
        }
        if submit {
            self.preview = Some(match story.actions[self.menu.take().unwrap_or_default()] {
                "Copy Link" => "Demo · Copy Link preview",
                _ => "Demo · Open Story preview",
            });
            ui.ctx().request_repaint();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_host_filter_includes_keywords_and_subtitles() {
        assert_eq!(filtered(" ExAmPle.org ").len(), 2);
        assert_eq!(filtered("WASM")[0].actions.len(), 2);
        assert_eq!(filtered("testing")[0].actions.len(), 1);
        assert!(filtered("missing").is_empty());
    }

    #[test]
    fn demo_keyboard_selects_a_row_and_previews_without_clipboard_output() {
        let ctx = egui::Context::default();
        let mut stories = Stories::default();
        let mut press = |key: Key| {
            let modifiers = if key == Key::K {
                egui::Modifiers::COMMAND
            } else {
                egui::Modifiers::NONE
            };
            let mut input = egui::RawInput {
                modifiers,
                ..Default::default()
            };
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            });
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| stories.show(ui));
            });
            assert!(output.platform_output.commands.is_empty());
            (stories.selection, stories.menu, stories.preview)
        };
        assert_eq!(press(Key::ArrowDown).0, 1);
        assert_eq!(press(Key::ArrowUp).0, 0);
        assert_eq!(press(Key::K).1, Some(0));
        assert_eq!(press(Key::ArrowDown).1, Some(1));
        assert_eq!(press(Key::Enter).2, Some("Demo · Copy Link preview"));
    }
}
