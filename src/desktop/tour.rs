//! Interactive onboarding. Only explicit preference clicks can change the profile.
use super::{Color32, Panel, egui};
use egui::{Align2, FontId, Key, Rect, Sense, Stroke, vec2};

const SAMPLES: [&str; 4] = [
    "today - nov 2024",
    "15% of 240",
    "awkward silence",
    "255 in hex",
];
const STEPS: usize = if cfg!(target_os = "macos") { 4 } else { 3 };

fn answer(q: &str) -> (String, String, String) {
    if let Some((kind, title, detail, _)) = silex::answers::row(q) {
        let label = match kind {
            "datetime" => "Date",
            "calculator" => "Calculator",
            "color" => "Color",
            _ => "Conversion",
        };
        let short = detail
            .split("  ·  ")
            .take(2)
            .collect::<Vec<_>>()
            .join("  ·  ");
        return (label.into(), title, short);
    }
    if !q.trim().is_empty() {
        if let Some(row) = silex::devtools::row(q.trim()) {
            return ("Developer".into(), row.title, row.detail);
        }
        let rows = silex::emoji::search(q, 6);
        if let Some((name, _)) = rows.first() {
            return (
                "Emoji".into(),
                rows.iter()
                    .map(|(_, e)| e.as_str())
                    .collect::<Vec<_>>()
                    .join("  "),
                name.clone(),
            );
        }
        return (
            "Search".into(),
            "No instant answer".into(),
            "Try math, a date, a unit, or a feeling".into(),
        );
    }
    (String::new(), String::new(), String::new())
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
    fn tour_page(&mut self, index: usize) {
        self.notice.clear();
        self.lesson = index;
        if self.lesson >= STEPS {
            self.finish_tour();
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
        let outer = ui.max_rect().expand(8.);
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
        ui.input(|i| {
            let cmd = i.modifiers.command;
            if i.key_pressed(Key::Tab) && i.modifiers.shift
                || cmd && i.key_pressed(Key::OpenBracket)
                || !typing && i.key_pressed(Key::ArrowLeft)
            {
                next = Some(current.saturating_sub(1));
            } else if i.key_pressed(Key::Enter)
                || i.key_pressed(Key::Tab)
                || cmd && i.key_pressed(Key::CloseBracket)
                || !typing && i.key_pressed(Key::ArrowRight)
            {
                next = Some(current + 1);
            }
        });
        // A faceted flint mark, drawn without depending on an icon font.
        let tip = point(223., 188.);
        let end = point(159., 256.);
        let mid = point(177., 201.);
        let low = point(203., 230.);
        let edge = point(167., 229.);
        let shape = |v| p.add(egui::Shape::convex_polygon(v, dim, Stroke::NONE));
        shape(vec![tip, mid, point(194., 219.)]);
        shape(vec![tip, point(197., 222.), low]);
        shape(vec![edge, point(175., 205.), point(191., 221.), end]);
        shape(vec![end, point(194., 224.), low]);
        let base = 375. - (STEPS - 1) as f32 * 8.;
        for i in 0..STEPS {
            let x = base + 16. * i as f32;
            let hit = ui.interact(
                rect(x - 8., 12., 16., 32.),
                ui.id().with(("tour-step", i)),
                Sense::click(),
            );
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
        label(396., 148., sub, 13.5, dim);
        if current == 0 {
            if cfg!(target_os = "linux") {
                label(396., 192., "Summon", 11.5, dim);
                label(396., 217., "Bind this command to a shortcut", 14., ink);
                label(396., 236., "in your compositor settings:", 14., ink);
                p.rect_filled(rect(396., 256., 132., 30.), 7, fill);
                p.text(
                    point(408., 271.),
                    Align2::LEFT_CENTER,
                    "silex --show",
                    FontId::monospace(13. * scale),
                    ink,
                );
            } else {
                label(396., 192., "Summon with", 12., dim);
                let first = if cfg!(target_os = "macos") {
                    "Cmd+Space"
                } else {
                    "Ctrl+Space"
                };
                for (i, spec) in [first, "Alt+Space"].into_iter().enumerate() {
                    if ui
                        .put(
                            rect(396., 205. + 46. * i as f32, 315., 40.),
                            egui::Button::new(spec),
                        )
                        .clicked()
                    {
                        self.notice = change(&mut self.app, "summon_hotkey", spec).map_or_else(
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
            let mut query = ui
                .data_mut(|d| d.get_temp::<String>(id))
                .unwrap_or_else(|| SAMPLES[0].into());
            if SAMPLES.contains(&query.as_str())
                && ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_)))
                })
            {
                query.clear();
            }
            let input_rect = rect(396., 172., 335., 40.);
            p.rect_filled(input_rect, 8, fill);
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
                rect(431., 177., 294., 30.),
                egui::TextEdit::singleline(&mut query)
                    .id(id)
                    .frame(false)
                    .hint_text("Type anything…")
                    .char_limit(64)
                    .font(FontId::proportional(16. * scale)),
            );
            response.request_focus();
            for (i, sample) in SAMPLES.into_iter().enumerate() {
                let x = if i % 2 == 0 { 396. } else { 522. };
                let y = 222. + 32. * (i / 2) as f32;
                let r = rect(x, y, if i % 2 == 0 { 120. } else { 87. }, 26.);
                let chip = ui.interact(r, id.with(i), Sense::click());
                if chip.clicked() {
                    query = sample.into();
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                        let end = egui::text::CCursor::new(query.chars().count());
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(end)));
                        egui::TextEdit::store_state(ui.ctx(), id, state);
                    }
                    ui.ctx().request_repaint();
                }
                p.rect_filled(
                    r,
                    13,
                    if query == sample || chip.hovered() {
                        active
                    } else {
                        fill
                    },
                );
                center(
                    x + r.width() / outer.width() * 375.,
                    y + 13.,
                    sample,
                    12.,
                    ink,
                );
            }
            let start = std::time::Instant::now();
            let (category, result, detail) = answer(&query);
            let elapsed = start.elapsed().as_millis();
            ui.data_mut(|d| d.insert_temp(id, query));
            p.line_segment(
                [point(396., 294.), point(731., 294.)],
                Stroke::new(1. * scale, fill),
            );
            if !category.is_empty() {
                label(396., 315., &category, 11., dim);
                let latency = if elapsed == 0 {
                    "< 1 ms".into()
                } else {
                    format!("{elapsed} ms")
                };
                p.circle_filled(
                    point(687., 315.),
                    3. * scale,
                    Color32::from_rgb(79, 209, 89),
                );
                p.text(
                    point(731., 315.),
                    Align2::RIGHT_CENTER,
                    latency,
                    FontId::proportional(11. * scale),
                    dim,
                );
                let area = p.with_clip_rect(rect(396., 324., 335., 61.));
                area.text(
                    point(396., 342.),
                    Align2::LEFT_CENTER,
                    result,
                    FontId::proportional(22. * scale),
                    ink,
                );
                area.text(
                    point(396., 370.),
                    Align2::LEFT_CENTER,
                    detail,
                    FontId::proportional(12. * scale),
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
                    if on || hit.hovered() {
                        p.rect_filled(r, 5, active);
                    }
                    center(x + w / 2., y, text, 12., if on { ink } else { dim });
                    if hit.clicked() {
                        opt = Some((key, slug));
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
            center(x, 438., if typing { "Ctrl  [" } else { "←" }, 12., dim);
            if ui
                .interact(
                    rect(x - 51., 422., 80., 33.),
                    ui.id().with("tour-back"),
                    Sense::click(),
                )
                .clicked()
            {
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
        if ui
            .interact(
                rect(630., 422., 106., 32.),
                ui.id().with("tour-continue"),
                Sense::click(),
            )
            .clicked()
        {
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
}
