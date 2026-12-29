//! Four-column GIF browser, with local-only previews and explicit file actions.
use super::*;
use egui::{Align2, FontId, Key, Rect, Sense, Ui, vec2};
use std::path::Path;

#[derive(Default)]
pub(super) struct State {
    focused: bool,
    actions: bool,
    reveal: bool,
    scenario: String,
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
fn local_path(query: &str) -> Option<services::Clip> {
    let path = Path::new(query.trim().trim_matches('"'));
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    (path.is_absolute() && matches!(ext.as_str(), "gif" | "mov" | "mp4" | "m4v" | "webm" | "mkv"))
        .then(|| services::Clip::from_path(path))
}
impl ServicesPanel {
    pub fn gif_back(&mut self) -> bool {
        if self.gallery.actions {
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
        let mut back = false;
        ui.horizontal(|ui| {
            back = ui
                .add_sized(
                    [33., 40.],
                    egui::Button::new(RichText::new("‹").size(24.)).frame(false),
                )
                .clicked();
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search GIFs or paste a file path…")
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
                self.select(None);
                self.gallery.reveal = true;
                self.notice.clear();
                self.gallery.scenario.clear();
            }
            let n = services::filter(&self.gifs, &self.query).len();
            if n > 0 {
                ui.weak(format!("{n}"));
            }
        });
        if back {
            if !self.gif_back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        let hits = services::filter(&self.gifs, &self.query);
        let width = ((ui.available_width() - 32.) / COLS as f32).max(50.);
        let height = (width * 0.75).max(72.);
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
        let request = local_path(&self.query);
        let mut copy_source = false;
        let mut edit = false;
        let mut create = false;
        let mut folder = false;
        egui::TopBottomPanel::bottom("gif-actions")
            .exact_height(35.)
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
                    ui.weak(truncate(
                        &text,
                        ((ui.available_width() - 243.).max(80.) / 7.) as usize,
                    ))
                    .on_hover_text(text);
                    if converting {
                        return;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Actions   Ctrl K").clicked() {
                            self.gallery.actions = !self.gallery.actions;
                        }
                        if request.is_some() || failed {
                            submit |= ui.button("Convert  ↵").clicked();
                        } else if chosen.is_some() {
                            submit |= ui.button("Copy GIF  ↵").clicked();
                        }
                    });
                });
            });
        if self.gallery.actions {
            ui.horizontal_wrapped(|ui| {
                if let Some(gif) = &chosen {
                    preview = ui.button("Preview").clicked();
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
                        "Press Enter to review the local file, trim and caption.",
                    )
                } else if self.query.is_empty() {
                    (
                        "No GIFs yet",
                        "Paste a local video or GIF path and press Enter. Library · config/gifs",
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
                    "Convert   ↵",
                    FontId::proportional(13.),
                    MUTED,
                );
            }
        } else {
            self.movie_texture(ui.ctx());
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
                                if selected && let Some(tex) = &self.texture {
                                    p.image(
                                        tex.id(),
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
            if edit {
                self.clip = services::Clip::from_path(&g.path);
                self.clip.name.push_str(" edit");
                self.editing = true;
            } else if preview {
                self.start(ui.ctx(), move |stop| {
                    services::preview(&g.path, stop).map(Reply::Movie)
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
        assert!(local_path("https://example.test/item.mp4").is_none());
        let path = std::env::temp_dir().join("sample clip.mov");
        assert_eq!(
            local_path(&path.to_string_lossy()).unwrap().name,
            "sample clip"
        );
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
