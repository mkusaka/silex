//! Interactive onboarding. Only explicit preference clicks can change the profile.
use super::{Color32, Panel, egui};
use egui::{Align2, FontId, Key, Rect, Sense, Stroke, vec2};

const SAMPLES: [&str; 4] = [
    "today - nov 2024",
    "15% of 240",
    "awkward silence",
    "255 in hex",
];
const QUERY_BYTES: usize = 64;
const STEPS: usize = if cfg!(target_os = "macos") { 4 } else { 3 };

#[derive(Default)]
pub(super) struct Walk {
    mounted: bool,
    editing: bool,
    field: Option<egui::Id>,
    sample: bool,
    query: String,
    evaluated: Option<String>,
    cached: (String, String, String),
    elapsed: u128,
}

impl Walk {
    fn chip(&mut self, index: usize) {
        self.sample = true;
        self.query = SAMPLES[index].into();
    }

    fn evaluate(&mut self) {
        if self.evaluated.as_deref() == Some(&self.query) {
            return;
        }
        let start = std::time::Instant::now();
        self.cached = answer(&self.query);
        self.elapsed = start.elapsed().as_millis();
        self.evaluated = Some(self.query.clone());
    }

    fn prepare(&mut self, ui: &egui::Ui, id: egui::Id) {
        if !self.editing && self.query.is_empty() {
            self.chip(0);
        }
        self.editing = true;
        self.field = Some(id);
        ui.memory_mut(|m| m.request_focus(id));
        let mut end = false;
        ui.input_mut(|i| {
            // Both arrows release the example without leaving Try It. The
            // next character extends the text even after repeated arrows.
            i.events.retain(|event| {
                if matches!(event, egui::Event::Key {
                    key: Key::ArrowLeft | Key::ArrowRight, pressed: true, ..
                }) {
                    self.sample = false;
                    end = true;
                    false
                } else {
                    true
                }
            });
            let clear = i.consume_key(egui::Modifiers::COMMAND, Key::Backspace)
                || self.sample
                    && (i.consume_key(egui::Modifiers::NONE, Key::Backspace)
                        || i.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Text(text)
                                    | egui::Event::Paste(text)
                                    | egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty()
                            )
                        }));
            if clear {
                self.sample = false;
                self.query.clear();
                end = true;
            }
        });
        if end {
            self.caret(ui, id);
        }
    }

    fn chip_active(&self, index: usize) -> bool {
        self.query == SAMPLES[index]
    }

    fn caret(&self, ui: &egui::Ui, id: egui::Id) {
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let end = egui::text::CCursor::new(self.query.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        egui::TextEdit::store_state(ui.ctx(), id, state);
    }
}

// Fit whole facts in display order. The first is always present, even
// when it needs clipping. Measure the actual UI font including separators.
fn fit_segments(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    let mut line = String::new();
    for part in text
        .split('·')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        if line.is_empty() {
            line.push_str(part);
        } else {
            let end = line.len();
            line.push_str("  ·  ");
            line.push_str(part);
            if measure(&line) > width {
                line.truncate(end);
                break;
            }
        }
    }
    line
}

fn answer(q: &str) -> (String, String, String) {
    if let Some((kind, title, detail, _)) = silex::answers::row(q) {
        let label = match kind {
            "datetime" => "Date",
            "calculator" => "Calculator",
            "color" => "Color",
            _ => "Conversion",
        };
        return (
            label.into(),
            title,
            if kind == "calculator" {
                q.trim().into()
            } else {
                detail
            },
        );
    }
    if !q.trim().is_empty() {
        if let Some(row) = silex::devtools::row(q.trim()) {
            return ("Developer".into(), row.title, row.detail);
        }
        let rows = silex::emoji::search(q, 6);
        if !rows.is_empty() {
            return (
                "Emoji".into(),
                rows.iter()
                    .map(|(_, e)| e.as_str())
                    .collect::<Vec<_>>()
                    .join("  "),
                rows.iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
        }
        return (
            String::new(),
            "No instant answer".into(),
            "Try math, a date, a unit, or a feeling".into(),
        );
    }
    (String::new(), String::new(), String::new())
}

// Labels use physical keys, while the typed registry stores portable
// modifier bits. On Windows portable ctrl+space means Win+Space.
fn summon_choices(windows: bool) -> [(&'static str, &'static str); 2] {
    let primary = if windows { "Ctrl+Space" } else { "Cmd+Space" };
    [(primary, "cmd+space"), ("Alt+Space", "opt+space")]
}

fn change(app: &mut silex::Launcher, key: &str, value: &str) -> Result<(), String> {
    let checked = silex::settings::registry::validate(key, value.into())?;
    if !app.demo {
        silex::settings::registry::command(
            &app.home.join("config"),
            false,
            "set",
            &[key.into(), value.into()],
        )?;
    }
    app.options.insert(key.into(), checked);
    Ok(())
}

impl Panel {
    pub(super) fn sync_tour(&mut self, ctx: &egui::Context) {
        let active = self.app.mode == "tour";
        if self.tour_state.mounted == active {
            return;
        }
        if let Some(id) = self.tour_state.field {
            ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id));
        }
        self.tour_state = Walk {
            mounted: active,
            ..Default::default()
        };
        if !self.app.demo {
            let level = if active {
                egui::WindowLevel::Normal
            } else {
                egui::WindowLevel::AlwaysOnTop
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        }
    }

    fn tour_page(&mut self, index: usize) {
        let completed = self.lesson + 1 == STEPS;
        self.notice.clear();
        self.lesson = index;
        if self.lesson >= STEPS {
            self.finish_tour();
            if completed && self.notice.is_empty() {
                self.notice = "All set".into();
            }
        }
    }

    pub(super) fn finish_tour(&mut self) {
        let result = silex::settings::complete_tour(&mut self.app);
        self.lesson = 0;
        self.query.clear();
        let _ = self.app.set_mode("root");
        self.refresh();
        self.notice = if result.is_err() {
            "Could not save the welcome preference.".into()
        } else {
            String::new()
        };
    }

    pub(super) fn tour(&mut self, ui: &mut egui::Ui) {
        self.lesson = self.lesson.min(STEPS - 1);
        let current = self.lesson;
        let final_step = current + 1 == STEPS;
        let typing = current == 1;
        if !typing {
            self.tour_state.editing = false;
        }
        let outer = ui.max_rect().expand(8.);
        // Register the background before buttons so the controls win overlaps.
        if ui
            .interact(ui.max_rect(), ui.id().with("tour-drag"), Sense::drag())
            .drag_started()
            && !self.app.demo
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let scale = (outer.width() / 750.)
            .min(outer.height() / 460.)
            .clamp(0.45, 2.);
        let point =
            |x: f32, y: f32| outer.min + vec2(outer.width() * x / 750., outer.height() * y / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(point(x, y), point(x + w, y + h));
        let p = ui.painter().clone();
        let (ink, dim, fill, active) = if ui.visuals().dark_mode {
            (
                Color32::from_rgb(235, 238, 241),
                Color32::from_rgb(177, 183, 190),
                Color32::from_gray(40),
                Color32::from_gray(76),
            )
        } else {
            (
                Color32::from_gray(23),
                Color32::from_gray(88),
                Color32::from_gray(227),
                Color32::from_gray(190),
            )
        };
        let label = |x, y, s: &str, size: f32, c| {
            p.text(
                point(x, y),
                Align2::LEFT_CENTER,
                s,
                FontId::proportional(size * scale),
                c,
            );
        };
        let center = |x, y, s: &str, size: f32, c| {
            p.text(
                point(x, y),
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size * scale),
                c,
            );
        };
        let mut next = None;
        ui.input_mut(|i| {
            // Consume navigation before egui can also activate a focused control.
            let modifiers = i.modifiers;
            if modifiers.shift && i.consume_key(modifiers, Key::Tab)
                || modifiers.command && i.consume_key(modifiers, Key::OpenBracket)
                || !typing && i.consume_key(modifiers, Key::ArrowLeft)
            {
                next = Some(current.saturating_sub(1));
            } else if i.consume_key(modifiers, Key::Enter)
                || i.consume_key(modifiers, Key::Tab)
                || modifiers.command && i.consume_key(modifiers, Key::CloseBracket)
                || !typing && i.consume_key(modifiers, Key::ArrowRight)
            {
                next = Some(current + 1);
            }
        });
        // A faceted flint mark, drawn without depending on an icon font.
        let stage = rect(12., 52., 360., 364.);
        p.rect_stroke(
            stage,
            18.,
            Stroke::new(0.5_f32, ink.gamma_multiply(0.08)),
            egui::StrokeKind::Inside,
        );
        let tip = point(223., 200.);
        let end = point(159., 268.);
        let mid = point(177., 213.);
        let low = point(203., 242.);
        let edge = point(167., 241.);
        let shape = |v| p.add(egui::Shape::convex_polygon(v, dim, Stroke::NONE));
        shape(vec![tip, mid, point(194., 231.)]);
        shape(vec![tip, point(197., 234.), low]);
        shape(vec![edge, point(175., 217.), point(191., 233.), end]);
        shape(vec![end, point(194., 236.), low]);
        let base = 375. - (STEPS - 1) as f32 * 8.;
        for i in 0..STEPS {
            let x = base + 16. * i as f32;
            let hit = ui.interact(
                rect(x - 8., 12., 16., 32.),
                ui.id().with(("tour-step", i)),
                Sense::click(),
            );
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    true,
                    i == current,
                    format!("Step {} of {STEPS}", i + 1),
                )
            });
            let w = if i == current { 14. } else { 6. };
            p.rect_filled(
                rect(x - w / 2., 25., w, 6.),
                3,
                if i == current || hit.hovered() {
                    ink
                } else {
                    dim.gamma_multiply(0.58)
                },
            );
            if hit.clicked() {
                next = Some(i);
            }
        }
        if !final_step {
            let skip = ui.interact(
                rect(682., 10., 58., 36.),
                ui.id().with("tour-skip"),
                Sense::click(),
            );
            skip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Skip"));
            center(
                710.,
                28.,
                "Skip",
                12.,
                if skip.hovered() { ink } else { dim },
            );
            if skip.clicked() {
                next = Some(STEPS);
            }
        }
        let (title, sub) = match current {
            0 => ("Silex", "A fast, native launcher built in Rust."),
            1 => (
                "Instant answers, zero wait.",
                "Math, dates, units and emoji, as you type.",
            ),
            _ if final_step => ("Set your feel.", "Customize your launcher."),
            _ => (
                "Paste across apps.",
                "Accessibility permits paste into other apps.",
            ),
        };
        label(396., 119., title, if current == 0 { 28. } else { 22. }, ink);
        label(396., 148., sub, 13., dim);
        if current == 0 {
            if cfg!(target_os = "linux") {
                label(396., 192., "Summon", 11.5, dim);
                label(396., 217., "Bind this command to a shortcut", 13., ink);
                label(396., 236., "in your compositor settings:", 13., ink);
                let command =
                    p.layout_no_wrap("silex --show".into(), FontId::monospace(12. * scale), ink);
                let box_rect = Rect::from_min_size(
                    point(396., 256.),
                    vec2((command.size().x + 24. * scale).ceil(), 30. * scale),
                );
                p.rect_filled(box_rect, 10. * scale, fill);
                p.galley(box_rect.center() - command.size() / 2., command, ink);
            } else {
                label(396., 192., "Summon with", 12., dim);
                let current_spec = self
                    .app
                    .options
                    .get("summon_hotkey")
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto")
                    .to_ascii_lowercase();
                for (i, (spec, portable)) in summon_choices(cfg!(windows)).into_iter().enumerate() {
                    let chosen = current_spec == portable || (current_spec == "auto" && i == 1);
                    #[cfg(feature = "hotkeys")]
                    let chosen = if current_spec == "auto" && !self.app.demo {
                        self.shortcut.as_ref().is_some_and(|key| key.matches(spec))
                    } else {
                        chosen
                    };
                    let y = 208. + 56. * i as f32;
                    let row = rect(384., y, 354., 50.);
                    let response = ui.interact(row, ui.id().with(("summon", i)), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            chosen,
                            spec,
                        )
                    });
                    if chosen || response.hovered() {
                        p.rect_filled(
                            row,
                            8.,
                            if chosen {
                                fill
                            } else {
                                fill.gamma_multiply(0.8)
                            },
                        );
                    }
                    label(396., y + 16., spec, 14., ink);
                    label(
                        396.,
                        y + 34.,
                        if i == 0 {
                            "Alternative launcher shortcut"
                        } else {
                            "Alongside other launchers"
                        },
                        12.,
                        dim,
                    );
                    if chosen {
                        center(722., y + 25., "✓", 14., ink);
                    }
                    let key = if i == 0 { Key::ArrowUp } else { Key::ArrowDown };
                    if response.clicked() || ui.input(|i| i.key_pressed(key)) {
                        self.notice = change(&mut self.app, "summon_hotkey", portable).map_or_else(
                            |e| e,
                            |_| {
                                if self.app.demo {
                                    "Preview only".into()
                                } else {
                                    "Saved for next launch".into()
                                }
                            },
                        );
                    }
                }
            }
        } else if typing {
            let id = ui.id().with("tour-input");
            let walk = &mut self.tour_state;
            walk.prepare(ui, id);
            let input_rect = rect(396., 172., 335., 40.);
            p.rect_filled(input_rect, 12. * scale, fill);
            p.circle_stroke(
                point(415., 191.),
                3.5 * scale,
                Stroke::new(1.3 * scale, dim),
            );
            p.line_segment(
                [point(418., 194.), point(421., 197.)],
                Stroke::new(1.3 * scale, dim),
            );
            let response = ui.put(
                rect(432., 177., 285., 30.),
                egui::TextEdit::singleline(&mut walk.query)
                    .id(id)
                    .frame(false)
                    .hint_text("Type anything…")
                    .char_limit(QUERY_BYTES)
                    .font(FontId::proportional(16. * scale)),
            );
            response.request_focus();
            crate::hotkeys::paint_preedit(ui, &response);
            if response.changed() && walk.query.len() > QUERY_BYTES {
                // TextEdit limits scalar count. The tour also limits UTF-8
                // bytes, so trim only complete characters after a paste.
                while walk.query.len() > QUERY_BYTES {
                    walk.query.pop();
                }
                walk.caret(ui, id);
                ui.ctx().request_repaint();
            }
            if response.changed() || response.clicked() {
                walk.sample = false;
            }
            let (mut x, mut y) = (396., 222.);
            for (i, sample) in SAMPLES.into_iter().enumerate() {
                let w = (p
                    .layout_no_wrap(sample.into(), FontId::proportional(12. * scale), ink)
                    .size()
                    .x
                    / scale
                    + 22.)
                    .ceil();
                if x + w > 731. {
                    x = 396.;
                    y += 32.;
                }
                let r = rect(x, y, w, 26.);
                let chip = ui.interact(r, id.with(i), Sense::click());
                if chip.clicked() {
                    walk.chip(i);
                    walk.caret(ui, id);
                    ui.ctx().request_repaint();
                }
                let matches = walk.chip_active(i);
                chip.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        matches,
                        sample,
                    )
                });
                p.rect_filled(
                    r,
                    13. * scale,
                    if matches {
                        active
                    } else if chip.hovered() {
                        fill
                    } else {
                        fill.gamma_multiply(0.82)
                    },
                );
                center(
                    x + w / 2.,
                    y + 13.,
                    sample,
                    12.,
                    if matches || chip.hovered() { ink } else { dim },
                );
                x += w + 6.;
            }
            walk.evaluate();
            let (category, result, detail) = &walk.cached;
            let elapsed = walk.elapsed;
            p.line_segment(
                [point(396., 294.), point(731., 294.)],
                Stroke::new(1. * scale, fill),
            );
            if !category.is_empty() {
                label(396., 315., category, 11., dim);
                let latency = if elapsed == 0 {
                    "< 1 ms".into()
                } else {
                    format!("{elapsed} ms")
                };
                let bounds = p.text(
                    point(731., 315.),
                    Align2::RIGHT_CENTER,
                    latency,
                    FontId::proportional(11. * scale),
                    dim,
                );
                p.circle_filled(
                    bounds.left_center() - vec2(10. * scale, 0.),
                    3. * scale,
                    Color32::from_rgb(79, 209, 89),
                );
            }
            if !result.is_empty() {
                let bounds = rect(396., 324., 335., 61.);
                let area = p.with_clip_rect(bounds.intersect(ui.clip_rect()));
                let emoji = category == "Emoji";
                if emoji {
                    for (i, glyph) in result.split("  ").take(6).enumerate() {
                        area.text(
                            point(411. + i as f32 * 40., 343.),
                            Align2::CENTER_CENTER,
                            glyph,
                            FontId::proportional(27. * scale),
                            ink,
                        );
                    }
                } else {
                    area.text(
                        point(396., 342.),
                        Align2::LEFT_CENTER,
                        result,
                        FontId::proportional(22. * scale),
                        ink,
                    );
                }
                let font = FontId::proportional(12. * scale);
                let line = fit_segments(detail, bounds.width(), |text| {
                    area.layout_no_wrap(text.to_owned(), font.clone(), dim)
                        .size()
                        .x
                });
                area.text(
                    point(396., if emoji { 374. } else { 370. }),
                    Align2::LEFT_CENTER,
                    line,
                    font,
                    dim,
                );
            }
        } else if !final_step {
            label(
                396.,
                202.,
                "Approve Silex in System Settings under",
                14.,
                ink,
            );
            label(
                396.,
                221.,
                "Privacy & Security, then Accessibility.",
                14.,
                ink,
            );
            if ui
                .put(
                    rect(396., 252., 276., 36.),
                    egui::Button::new("Open Accessibility settings"),
                )
                .clicked()
                && !self.app.demo
            {
                std::thread::spawn(|| {
                    let destination = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
                    let _ = std::process::Command::new("/usr/bin/open")
                        .arg(destination)
                        .status();
                });
            }
        } else {
            let mut opt = None;
            label(396., 196., "Accent", 12., dim);
            let selected = self
                .app
                .options
                .get("accent")
                .and_then(|v| v.as_str())
                .unwrap_or("sapphire");
            for (i, (slug, name, c)) in [
                ("sapphire", "Sapphire", Color32::from_rgb(39, 97, 225)),
                ("monochrome", "Monochrome", Color32::from_gray(220)),
                ("copper", "Copper", Color32::from_rgb(175, 81, 29)),
                ("teal", "Teal", Color32::from_rgb(28, 127, 98)),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 484. + 30. * i as f32;
                p.circle_filled(point(x, 196.), 9. * scale, c);
                if slug == selected {
                    p.circle_stroke(point(x, 196.), 11.5 * scale, Stroke::new(1.5 * scale, ink));
                    label(599., 196., name, 12., dim);
                }
                if ui
                    .interact(
                        rect(x - 14., 182., 28., 28.),
                        ui.id().with(slug),
                        Sense::click(),
                    )
                    .on_hover_text(name)
                    .clicked()
                {
                    opt = Some(("accent", slug));
                }
            }
            let sizes = [
                ("small", "Small"),
                ("default", "Default"),
                ("large", "Large"),
                ("xlarge", "XL"),
            ];
            let panels = [("expanded", "Expanded"), ("compact", "Compact")];
            let icons = [("vamp", "Vamp"), ("velvet", "Velvet")];
            for (key, name, options, default, y) in [
                ("ui_scale", "Size", sizes.as_slice(), "default", 242.),
                (
                    "default_panel",
                    "Panel",
                    panels.as_slice(),
                    "expanded",
                    288.,
                ),
                ("app_icon", "App Icon", icons.as_slice(), "vamp", 334.),
            ] {
                if key == "app_icon" && cfg!(target_os = "linux") {
                    continue;
                }
                let current_value = self
                    .app
                    .options
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or(default);
                label(396., y, name, 12., dim);
                p.rect_filled(rect(472., y - 14., 259., 28.), 7, fill);
                let w = 259. / options.len() as f32;
                for (i, &(slug, text)) in options.iter().enumerate() {
                    let x = 472. + w * i as f32;
                    let r = rect(x + 2., y - 12., w - 4., 24.);
                    let hit = ui.interact(r, ui.id().with((key, slug)), Sense::click());
                    let on = current_value == slug;
                    hit.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            on,
                            format!("{name}, {text}"),
                        )
                    });
                    if on || hit.hovered() {
                        p.rect_filled(r, 5, active);
                    }
                    center(x + w / 2., y, text, 12., if on { ink } else { dim });
                    if hit.clicked() {
                        opt = Some((key, slug));
                    }
                }
            }
            if cfg!(target_os = "macos") {
                label(396., 368., "↓  Import from Raycast or Alfred…", 12., dim);
                if ui
                    .interact(
                        rect(393., 356., 217., 24.),
                        ui.id().with("tour-import"),
                        Sense::click(),
                    )
                    .clicked()
                {
                    if self.app.demo {
                        self.notice = "Import disabled in demo".into();
                    } else if self.app.set_mode("import").is_ok() {
                        self.notice.clear();
                        self.lesson = 0;
                        self.query.clear();
                        self.refresh();
                        return;
                    }
                }
            }
            if let Some((key, value)) = opt {
                match change(&mut self.app, key, value) {
                    Ok(()) => {
                        if key == "ui_scale" && !self.app.demo {
                            ui.ctx().set_zoom_factor(match value {
                                "small" => 0.9,
                                "large" => 1.1,
                                "xlarge" => 1.25,
                                _ => 1.,
                            });
                        }
                        self.notice = if self.app.demo {
                            "Preview only".into()
                        } else {
                            "Saved".into()
                        };
                    }
                    Err(error) => self.notice = error,
                }
            }
        }
        if !self.notice.is_empty() {
            label(396., 392., &self.notice, 12., dim);
        }
        p.line_segment(
            [point(20., 441.), point(30., 431.)],
            Stroke::new(2.7 * scale, dim),
        );
        label(
            39.,
            438.,
            &format!("Step {} of {STEPS}", current + 1),
            12.,
            dim,
        );
        if current > 0 {
            let x = if final_step { 567. } else { 596. };
            label(x - 45., 438., "Back", 12., dim);
            center(
                x,
                438.,
                if typing && cfg!(target_os = "macos") {
                    "Cmd  ["
                } else if typing {
                    "Ctrl  ["
                } else {
                    "←"
                },
                12.,
                dim,
            );
            let back = ui.interact(
                rect(x - 51., 422., 80., 33.),
                ui.id().with("tour-back"),
                Sense::click(),
            );
            back.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Back"));
            if back.clicked() {
                next = Some(current - 1);
            }
        }
        let button = if final_step {
            "Open Silex"
        } else if current == 2 {
            "Skip for Now"
        } else {
            "Continue"
        };
        p.text(
            point(705., 438.),
            Align2::RIGHT_CENTER,
            button,
            FontId::proportional(12. * scale),
            ink,
        );
        p.rect_filled(rect(711., 428., 20., 20.), 5, fill);
        for (x, y, a, b) in [
            (725., 435., 725., 439.),
            (725., 439., 717., 439.),
            (717., 439., 720., 436.),
            (717., 439., 720., 442.),
        ] {
            p.line_segment([point(x, y), point(a, b)], Stroke::new(1. * scale, ink));
        }
        let forward = ui.interact(
            rect(630., 422., 106., 32.),
            ui.id().with("tour-continue"),
            Sense::click(),
        );
        forward.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, button));
        if forward.clicked() {
            next = Some(current + 1);
        }
        if let Some(page) = next {
            self.tour_page(page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_labels_store_portable_command_and_option_for_both_platforms() {
        let mut app = silex::Launcher::new(Default::default(), true);
        for (windows, primary) in [(true, "Ctrl+Space"), (false, "Cmd+Space")] {
            let choices = summon_choices(windows);
            assert_eq!(
                choices,
                [(primary, "cmd+space"), ("Alt+Space", "opt+space")]
            );
            for (_, portable) in choices {
                change(&mut app, "summon_hotkey", portable).unwrap();
                assert_eq!(app.options["summon_hotkey"], portable);
            }
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn welcome_arrow_keys_persist_the_displayed_preset_in_demo_memory() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("tour").unwrap();
        let ctx = egui::Context::default();
        for (arrow, expected) in [(Key::ArrowUp, "cmd+space"), (Key::ArrowDown, "opt+space")] {
            frame(&mut panel, &ctx, key(arrow, egui::Modifiers::NONE));
            assert_eq!(panel.app.options["summon_hotkey"], expected);
        }
    }

    #[test]
    fn tour_queries_use_real_answers() {
        assert_eq!(answer(SAMPLES[0]).0, "Date");
        assert_eq!(answer(SAMPLES[1]).1, "36");
        assert_eq!(answer(SAMPLES[2]).0, "Emoji");
        assert_eq!(answer(SAMPLES[3]).1, "0xFF");
        assert_eq!(answer("b64 hello").1, "aGVsbG8=");
        assert!(answer("").1.is_empty());
    }
    #[test]
    fn tour_clamps_and_exits_without_profile_writes() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("tour").unwrap();
        let ctx = egui::Context::default();
        for index in 0..=STEPS {
            panel.lesson = index;
            let frame = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.tour(ui));
            });
            assert!(!frame.shapes.is_empty());
            assert_eq!(panel.lesson, index.min(STEPS - 1));
        }
        change(&mut panel.app, "accent", "teal").unwrap();
        assert_eq!(panel.app.options["accent"], "teal");
        assert!(change(&mut panel.app, "accent", "invalid").is_err());
        panel.tour_page(STEPS);
        assert_eq!(panel.app.mode, "root");
        assert_eq!(panel.lesson, 0);
    }

    fn frame(panel: &mut Panel, ctx: &egui::Context, events: Vec<egui::Event>) {
        let modifiers = events
            .iter()
            .find_map(|event| match event {
                egui::Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), vec2(750., 460.))),
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                panel.sync_tour(ctx);
                if panel.app.mode == "tour" {
                    egui::CentralPanel::default().show(ctx, |ui| panel.tour(ui));
                }
            },
        );
    }

    fn key(key: Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            modifiers,
            pressed: true,
            repeat: false,
        }]
    }

    #[test]
    fn tour_sample_replacement_caret_and_clear() {
        use egui::Modifiers as M;
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("tour").unwrap();
        let ctx = egui::Context::default();
        frame(&mut panel, &ctx, key(Key::ArrowRight, M::NONE));
        frame(&mut panel, &ctx, vec![]);
        assert_eq!(panel.tour_state.query, SAMPLES[0]);
        frame(&mut panel, &ctx, vec![egui::Event::Text("7*6".into())]);
        assert_eq!(panel.tour_state.cached.1, "42");
        panel.tour_state.elapsed = 41;
        frame(&mut panel, &ctx, vec![]);
        assert_eq!(panel.tour_state.elapsed, 41);
        frame(&mut panel, &ctx, key(Key::Backspace, M::NONE));
        assert_eq!(panel.tour_state.query, "7*");
        panel.tour_state.chip(1);
        frame(&mut panel, &ctx, key(Key::ArrowLeft, M::NONE));
        frame(&mut panel, &ctx, vec![egui::Event::Text("!".into())]);
        assert_eq!(panel.lesson, 1);
        assert_eq!(panel.tour_state.query, format!("{}!", SAMPLES[1]));
        frame(&mut panel, &ctx, key(Key::Backspace, M::COMMAND));
        assert!(panel.tour_state.query.is_empty());
        panel.tour_state.chip(2);
        frame(&mut panel, &ctx, key(Key::Backspace, M::NONE));
        assert!(panel.tour_state.query.is_empty());
        panel.tour_state.chip(3);
        frame(&mut panel, &ctx, vec![egui::Event::Paste("2+3".into())]);
        assert_eq!(panel.tour_state.cached.1, "5");
    }

    #[test]
    fn details_fit_whole_facts_using_the_available_width() {
        let measure = |text: &str| text.chars().count() as f32;
        let facts = "766 days · 109 weeks · 2024-11-01 → 2026-12-07";
        assert_eq!(fit_segments(facts, 22., measure), "766 days  ·  109 weeks");
        assert_eq!(
            fit_segments("one · · two · three", 21., measure),
            "one  ·  two  ·  three"
        );
        assert_eq!(fit_segments("first fact · next", 3., measure), "first fact");
    }

    #[test]
    fn current_chip_highlight_is_independent_of_replacement_and_page_changes() {
        use egui::Modifiers as M;
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("tour").unwrap();
        let ctx = egui::Context::default();
        frame(&mut panel, &ctx, key(Key::ArrowRight, M::NONE));
        frame(&mut panel, &ctx, vec![]);
        for _ in 0..2 {
            frame(&mut panel, &ctx, key(Key::ArrowLeft, M::NONE));
            assert!(panel.tour_state.chip_active(0));
            assert!(!panel.tour_state.sample);
        }
        frame(&mut panel, &ctx, vec![egui::Event::Text("!".into())]);
        assert_eq!(panel.tour_state.query, format!("{}!", SAMPLES[0]));
        assert!(!panel.tour_state.chip_active(0));
        frame(&mut panel, &ctx, key(Key::OpenBracket, M::COMMAND));
        assert_eq!(panel.lesson, 0);
        frame(&mut panel, &ctx, key(Key::CloseBracket, M::COMMAND));
        frame(&mut panel, &ctx, vec![]);
        assert_eq!(panel.lesson, 1);
        assert_eq!(panel.tour_state.query, format!("{}!", SAMPLES[0]));
        panel.tour_state.chip(1);
        frame(&mut panel, &ctx, vec![egui::Event::Paste("あ".repeat(30))]);
        assert_eq!(panel.tour_state.query, "あ".repeat(21));
        assert!(panel.tour_state.query.len() <= QUERY_BYTES);
    }

    #[test]
    fn tour_keyboard_navigation_and_reset() {
        use egui::Modifiers as M;
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("tour").unwrap();
        let ctx = egui::Context::default();
        frame(&mut panel, &ctx, key(Key::Tab, M::NONE));
        frame(&mut panel, &ctx, vec![]);
        let field = panel.tour_state.field.unwrap();
        frame(&mut panel, &ctx, key(Key::Tab, M::SHIFT));
        assert_eq!(panel.lesson, 0);
        for _ in 0..STEPS {
            frame(&mut panel, &ctx, key(Key::Enter, M::NONE));
        }
        assert_eq!(panel.app.mode, "root");
        assert_eq!(panel.notice, "All set");
        frame(&mut panel, &ctx, vec![]);
        assert!(panel.tour_state.evaluated.is_none());
        assert!(egui::TextEdit::load_state(&ctx, field).is_none());
    }
}
