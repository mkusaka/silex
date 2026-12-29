//! Four-column GIF browser, with local-only previews and explicit file actions.
mod thumbnails;
use super::*;
use egui::{Align2, FontId, Key, Rect, Sense, Ui, vec2};

#[derive(Default)]
pub(super) struct State {
    thumbs: thumbnails::Cache,
    focused: bool,
    actions: bool,
    reveal: bool,
    scenario: String,
    pub(super) copied: Option<(std::path::PathBuf, u64)>,
    paste_deadline: Option<Instant>,
}
impl State {
    pub(super) fn invalidate(&mut self) {
        self.thumbs = Default::default();
    }
}
const COLS: usize = 4;
const MUTED: Color32 = Color32::from_gray(148);
fn navigate(key: Key, current: usize, count: usize, page: usize) -> usize {
    let last = count.saturating_sub(1);
    match key {
        Key::ArrowRight => current.saturating_add(1),
        Key::ArrowLeft => current.saturating_sub(1),
        Key::ArrowDown => current.saturating_add(COLS),
        Key::ArrowUp => current.saturating_sub(COLS),
        Key::Home => 0,
        Key::End => last,
        Key::PageUp => current.saturating_sub(page * COLS),
        Key::PageDown => current.saturating_add(page * COLS),
        _ => current,
    }
    .min(last)
}
fn play(p: &egui::Painter, center: egui::Pos2) {
    p.add(egui::Shape::convex_polygon(
        vec![
            center + vec2(-5., -8.),
            center + vec2(9., 0.),
            center + vec2(-5., 8.),
        ],
        MUTED,
        egui::Stroke::NONE,
    ));
}
fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    format!(
        "{}…",
        text.chars().take(max.saturating_sub(1)).collect::<String>()
    )
}
impl ServicesPanel {
    pub fn gif_back(&mut self) -> bool {
        if self.gallery.paste_deadline.take().is_some() {
            self.notice = "Paste cancelled".into();
        } else if self.gallery.actions {
            self.gallery.actions = false;
        } else if self.task.is_some() {
            self.task = None;
            self.notice = "Cancelled".into();
        } else if self.editing {
            self.editing = false;
        } else if !self.query.is_empty() {
            self.query.clear();
            self.select(None);
        } else {
            return false;
        }
        true
    }
    fn movie_texture(&mut self, ctx: &egui::Context) {
        let Some((frames, start)) = &self.movie else {
            return;
        };
        let count = frames.len() / services::FRAME;
        if count == 0 {
            return;
        }
        let index = (start.elapsed().as_millis() / 125 % count as u128) as usize;
        if self.last_frame != Some(index) {
            let frame = &frames[index * services::FRAME..(index + 1) * services::FRAME];
            let image = egui::ColorImage::from_rgba_unmultiplied(services::SIZE, frame);
            if let Some(tex) = &mut self.texture {
                tex.set(image, Default::default());
            } else {
                self.texture = Some(ctx.load_texture("gif-preview", image, Default::default()));
            }
            self.last_frame = Some(index);
        }
        if count > 1 {
            ctx.request_repaint_after(Duration::from_millis(125));
        }
    }
    pub(super) fn gallery(&mut self, ui: &mut Ui, app: &mut Launcher) {
        if !self.gallery.focused {
            self.gallery.scenario = app
                .options
                .get("_card")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned();
            self.query = app
                .options
                .remove("_gif_query")
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            if self.demo && self.gallery.scenario == "gif-failed" && self.query.is_empty() {
                self.query = "~/Movies/standup.mov".into();
            }
            if self.demo {
                self.notice.clear();
            }
        }
        let mut submit = false;
        let mut reveal = false;
        let mut copy_path = false;
        let mut refresh = false;
        let mut preview = false;
        let mut movement = None;
        ui.input_mut(|input| {
            let mods = input.modifiers;
            for key in [
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::Home,
                Key::End,
                Key::PageDown,
                Key::PageUp,
            ] {
                if input.consume_key(egui::Modifiers::NONE, key) {
                    movement = Some(key);
                }
            }
            if mods.command {
                if input.consume_key(egui::Modifiers::COMMAND, Key::K) {
                    self.gallery.actions = !self.gallery.actions;
                }
                refresh = input.consume_key(egui::Modifiers::COMMAND, Key::R);
                reveal = input.consume_key(egui::Modifiers::COMMAND, Key::Enter);
                copy_path =
                    input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::C);
            }
            submit = input.consume_key(egui::Modifiers::NONE, Key::Enter);
        });
        ui.visuals_mut().weak_text_color = Some(Color32::from_rgb(139, 145, 154));
        ui.visuals_mut().selection.stroke.color = Color32::from_rgb(66, 133, 245);
        let mut back = false;
        let mut hits = Vec::new();
        ui.horizontal(|ui| {
            back = ui
                .add_sized(
                    [33., 40.],
                    egui::Button::new(RichText::new("‹").size(24.)).frame(false),
                )
                .clicked();
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search GIFs or paste a link…")
                    .font(FontId::proportional(19.))
                    .char_limit(2048)
                    .desired_width((ui.available_width() - 53.).max(50.))
                    .frame(false),
            );
            if !self.gallery.focused
                || (!self.gallery.actions
                    && !ui.memory(|m| m.has_focus(field.id))
                    && !ui.ctx().is_using_pointer())
            {
                field.request_focus();
            }
            self.gallery.focused = true;
            if field.changed() {
                crate::clipboard_os::cancel_gif(ui.ctx());
                self.gallery.paste_deadline = None;
                self.select(None);
                self.gallery.reveal = true;
                self.notice.clear();
                self.gallery.scenario.clear();
            }
            hits = services::filter(&self.gifs, &self.query);
            let n = hits.len();
            if n > 0 {
                ui.weak(format!("{n}"));
            }
        });
        if back {
            crate::clipboard_os::cancel_gif(ui.ctx());
            if !self.gif_back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        ui.add_space(5.);
        let width = ((ui.available_width() - 32.) / COLS as f32).max(50.);
        let height = (width * 0.75).round().max(72.);
        let current = self
            .selected
            .and_then(|i| hits.iter().position(|&v| v == i))
            .unwrap_or_default();
        let page = ((ui.available_height() - 40.) / (height + 8.))
            .floor()
            .max(1.) as usize;
        let next = movement.map_or(current, |key| navigate(key, current, hits.len(), page));
        if self.selected != hits.get(next).copied() {
            self.select(hits.get(next).copied());
            self.gallery.reveal = true;
        }
        let chosen = self.selected.and_then(|i| self.gifs.get(i)).cloned();
        let converting = self.demo && self.gallery.scenario == "gif-converting";
        let failed = self.demo && self.gallery.scenario == "gif-failed";
        let request = services::Clip::parse(&self.query);
        if let Some((path, sequence)) = self.gallery.copied.take() {
            if chosen.as_ref().is_some_and(|g| g.path == path)
                && crate::clipboard_os::queue_gif(ui.ctx(), app, &path, sequence).is_ok()
            {
                self.gallery.paste_deadline = Some(Instant::now() + Duration::from_secs(3));
                self.notice = "Switch to the target window within 3 seconds".into();
            } else {
                self.notice = "Paste cancelled".into();
            }
        }
        if let Some(deadline) = self.gallery.paste_deadline {
            if Instant::now() >= deadline {
                self.gallery.paste_deadline = None;
                self.notice = "GIF copied. Use the system paste shortcut if needed.".into();
            } else if ui.button("Cancel GIF paste").clicked()
                || self.gallery.actions
                || !crate::clipboard_os::gif_allowed(app)
                || movement.is_some()
                || submit
                || refresh
                || reveal
                || copy_path
            {
                crate::clipboard_os::cancel_gif(ui.ctx());
                self.gallery.paste_deadline = None;
                self.notice = "Paste cancelled".into();
            } else {
                ui.weak(format!(
                    "Switch to the destination field. Paste in {:.1}s",
                    deadline
                        .saturating_duration_since(Instant::now())
                        .as_secs_f32()
                ));
                return;
            }
        }
        let mut paste_file = false;
        let mut copy_source = false;
        let mut edit = false;
        let mut create = false;
        let mut folder = false;
        egui::TopBottomPanel::bottom("gif-actions")
            .exact_height(35.)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if self.task.is_some() {
                        ui.spinner();
                        if ui.button("Cancel").clicked() {
                            self.task = None;
                            self.notice = "Cancelled".into();
                        }
                    }
                    let text = if converting {
                        "Shrinking to fit 2.0 MB · 340px 10 fps…".into()
                    } else if !self.notice.is_empty() {
                        self.notice.clone()
                    } else if let Some(g) = &chosen {
                        format!("{}  ·  {}", g.name, g.tags)
                    } else {
                        "GIF".into()
                    };
                    ui.add_space(11.);
                    let (icon, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                    let center = icon.center();
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            center + vec2(-3., -4.),
                            center + vec2(4., 0.),
                            center + vec2(-3., 4.),
                        ],
                        MUTED,
                        egui::Stroke::NONE,
                    ));
                    ui.weak(truncate(
                        &text,
                        ((ui.available_width() - 243.).max(80.) / 7.) as usize,
                    ))
                    .on_hover_text(text);
                    if converting {
                        return;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        super::chat::shortcut(ui, "K");
                        super::chat::shortcut(
                            ui,
                            if cfg!(target_os = "macos") {
                                "Cmd"
                            } else {
                                "Ctrl"
                            },
                        );
                        if ui.add(egui::Button::new("Actions").frame(false)).clicked() {
                            self.gallery.actions = !self.gallery.actions;
                        }
                        if request.is_some() || failed || chosen.is_some() {
                            ui.add_space(9.);
                            super::chat::shortcut(ui, "");
                            submit |= ui
                                .add(
                                    egui::Button::new(if request.is_some() || failed {
                                        "Convert"
                                    } else {
                                        "Copy GIF"
                                    })
                                    .frame(false),
                                )
                                .clicked();
                        }
                    });
                });
            });
        if self.gallery.actions {
            ui.horizontal_wrapped(|ui| {
                if let Some(gif) = &chosen {
                    preview = ui.button("Preview").clicked();
                    paste_file = ui
                        .add_enabled(
                            crate::clipboard_os::gif_allowed(app),
                            egui::Button::new("Paste GIF in 3s"),
                        )
                        .clicked();
                    edit = ui.button("Trim or caption").clicked();
                    copy_path |= ui.button("Copy path").clicked();
                    if gif.source.starts_with("https://") {
                        copy_source = ui.button("Copy source link").clicked();
                    }
                    reveal |= ui.button("Show in folder").clicked();
                }
                refresh |= ui.button("Reload library").clicked();
                create = ui.button("Create GIF").clicked();
                folder = ui.button("GIF settings").clicked();
            });
        }
        if hits.is_empty() {
            let rect = ui.available_rect_before_wrap();
            let center = rect.center();
            let p = ui.painter_at(rect);
            p.rect_filled(
                Rect::from_center_size(center - vec2(0., 35.), vec2(42., 42.)),
                8.,
                Color32::from_gray(43),
            );
            let (title, detail) = if failed {
                p.text(
                    center - vec2(0., 35.),
                    Align2::CENTER_CENTER,
                    "!",
                    FontId::proportional(23.),
                    AMBER,
                );
                (
                    "Couldn’t make the GIF",
                    "FFmpeg is unavailable. Install it with your package manager.",
                )
            } else {
                play(&p, center - vec2(0., 35.));
                if request.is_some() {
                    (
                        "Create GIF",
                        "Press Enter to review the source, trim and caption.",
                    )
                } else if self.query.is_empty() {
                    (
                        "No GIFs yet",
                        "Paste a link or media path and press Enter. Library · config/gifs",
                    )
                } else {
                    ("No matching GIFs", "Search by name, filename or tags.")
                }
            };
            p.text(
                center + vec2(0., 10.),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(15.),
                Color32::WHITE,
            );
            p.text(
                center + vec2(0., 35.),
                Align2::CENTER_CENTER,
                detail,
                FontId::proportional(13.),
                MUTED,
            );
            if failed {
                p.text(
                    center + vec2(0., 64.),
                    Align2::CENTER_CENTER,
                    "Convert   Enter",
                    FontId::proportional(13.),
                    MUTED,
                );
            }
        } else {
            self.movie_texture(ui.ctx());
            self.gallery.thumbs.poll(ui.ctx());
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8., 8.);
                    for row in hits.chunks(COLS) {
                        ui.horizontal(|ui| {
                            ui.add_space(4.);
                            for &id in row {
                                let (r, response) =
                                    ui.allocate_exact_size(vec2(width, height), Sense::click());
                                let selected = self.selected == Some(id);
                                if response.clicked() || response.secondary_clicked() {
                                    self.select(Some(id));
                                    submit = response.clicked();
                                    self.gallery.actions = response.secondary_clicked();
                                }
                                if selected && self.gallery.reveal {
                                    response.scroll_to_me(None);
                                    self.gallery.reveal = false;
                                }
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                let p = ui.painter_at(r);
                                p.rect_filled(
                                    r,
                                    8.,
                                    Color32::from_gray(if selected {
                                        52
                                    } else if response.hovered() {
                                        37
                                    } else {
                                        25
                                    }),
                                );
                                let display =
                                    Rect::from_min_max(r.min + vec2(6., 6.), r.max - vec2(6., 32.));
                                let texture = if selected && self.texture.is_some() {
                                    self.texture.as_ref().map(egui::TextureHandle::id)
                                } else if !self.demo {
                                    self.gallery.thumbs.tile(ui.ctx(), id, &self.gifs[id])
                                } else {
                                    None
                                };
                                if let Some(tex) = texture {
                                    p.image(
                                        tex,
                                        display,
                                        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    p.rect_filled(
                                        display,
                                        5.,
                                        Color32::from_gray(if selected { 63 } else { 44 }),
                                    );
                                    play(&p, display.center());
                                }
                                let name = &self.gifs[id].name;
                                p.text(
                                    r.center_bottom() - vec2(0., 17.),
                                    Align2::CENTER_CENTER,
                                    truncate(name, ((width - 20.) / 6.8) as usize),
                                    FontId::proportional(12.),
                                    Color32::from_gray(225),
                                );
                                response.on_hover_text(name);
                            }
                        });
                    }
                });
        }
        if self.demo || self.task.is_some() {
            return;
        }
        if refresh {
            self.scan(ui.ctx(), app);
        } else if folder {
            let config = app.home.join("config");
            let path = config.join("gif.tsv");
            if !path.exists() {
                let _ =
                    silex::private_dir(&config).and_then(|_| silex::save(&path, "max_kb\t2048\n"));
            }
            if !path.symlink_metadata().is_ok_and(|m| m.is_file())
                || silex::platform::open(&path.to_string_lossy()).is_err()
            {
                self.notice = "Could not open GIF settings".into();
            }
        } else if create || submit && request.is_some() {
            self.clip = request.unwrap_or_default();
            self.editing = true;
        } else if let Some(g) = self.selected.and_then(|i| self.gifs.get(i)).cloned() {
            if paste_file && crate::clipboard_os::gif_allowed(app) {
                self.start(ui.ctx(), move |stop| {
                    if stop.load(Ordering::Relaxed) {
                        return Err("Cancelled".into());
                    }
                    crate::clipboard_os::copy_gif(&g.path)
                        .map(|sequence| Reply::PasteGif(g.path, sequence))
                });
            } else if edit {
                self.clip = services::Clip::from_path(&g.path);
                self.clip.name.push_str(" edit");
                self.editing = true;
            } else if preview {
                self.start(ui.ctx(), move |stop| {
                    services::preview(&g.path, stop).map(|frames| Reply::Movie(g.path, frames))
                });
            } else if reveal {
                if let Some(dir) = g.path.parent()
                    && silex::platform::open(&dir.to_string_lossy()).is_err()
                {
                    self.notice = "Could not open folder".into();
                }
            } else if copy_path {
                ui.ctx().copy_text(g.path.to_string_lossy().into_owned());
            } else if copy_source {
                ui.ctx().copy_text(g.source);
            } else if submit {
                self.start(ui.ctx(), move |_| {
                    silex::native::copy_file(&g.path).map(Reply::Notice)
                });
            }
        }
        if refresh
            || paste_file
            || folder
            || submit
            || edit
            || preview
            || reveal
            || copy_path
            || copy_source
            || create
        {
            self.gallery.actions = false;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_keys_and_paths() {
        assert_eq!(navigate(Key::ArrowDown, 3, 12, 2), 7);
        assert_eq!(navigate(Key::ArrowUp, 3, 12, 2), 0);
        assert_eq!(navigate(Key::PageDown, 0, 12, 2), 8);
        assert_eq!(navigate(Key::End, 0, 0, 2), 0);
        assert_eq!(navigate(Key::ArrowRight, 10, 11, 2), 10);
        assert!(services::Clip::parse("https://example.test/item.mp4").is_some());
        let path = std::env::temp_dir().join("sample clip.mov");
        assert_eq!(
            services::Clip::parse(&path.to_string_lossy()).unwrap().name,
            "sample clip"
        );
    }
    #[test]
    fn demo_keyboard_moves_across_rows_and_filters() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "gif".into();
        let mut panel = ServicesPanel::default();
        let ctx = egui::Context::default();
        for (key, selected) in [
            (Key::ArrowDown, 4),
            (Key::ArrowRight, 5),
            (Key::End, 11),
            (Key::Home, 0),
        ] {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert_eq!(panel.selected, Some(selected));
        }
        panel.query = "keyboard".into();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
        });
        assert_eq!(panel.selected, Some(2));
        assert!(panel.task.is_none());
    }
    #[test]
    fn scenarios_select_and_close_without_external_actions() {
        for (name, count) in [
            ("gif-long", 40),
            ("gif-empty", 0),
            ("gif-converting", 12),
            ("gif-failed", 12),
        ] {
            let mut panel = ServicesPanel::default();
            let mut app = Launcher::new(Default::default(), true);
            app.mode = "gif".into();
            app.options.insert("_card".into(), name.into());
            let ctx = egui::Context::default();
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert!(!output.shapes.is_empty());
            assert_eq!(panel.gifs.len(), count);
            assert!(panel.task.is_none());
            panel.gallery.actions = true;
            assert!(panel.gif_back());
            assert!(!panel.gallery.actions);
        }
    }
}
