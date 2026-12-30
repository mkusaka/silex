//! App Icon finish strip and preview, shared by the command and startup view.
use super::{Profile, ShellPrefs, Style};
use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, Sense, TextureId, Ui, pos2, vec2};
use silex::Launcher;

impl ShellPrefs {
    pub fn dismiss_actions(&mut self) -> bool {
        std::mem::take(&mut self.actions)
    }

    fn textures(&mut self, ui: &Ui) {
        if self.previews.is_empty() {
            for style in [Style::Vamp, Style::Velvet] {
                let icon = style.icon(self.profile.thread);
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                );
                self.previews.push((
                    style,
                    ui.ctx()
                        .load_texture(style.label(), image, Default::default()),
                ));
            }
        }
    }

    pub(super) fn picker(&mut self, ui: &mut Ui, app: &mut Launcher) {
        // Offscreen captures skip ShellPrefs::start. Initialize the preview
        // from synthetic flags only, never the host's desktop profile.
        if self.key.is_empty() {
            self.key = "app-icon".into();
            if app.demo {
                self.profile = Profile::load(app);
            }
        }
        let mut next = self.profile;
        self.textures(ui);
        ui.input(|i| {
            if i.modifiers.command && i.key_pressed(Key::K) {
                self.actions = !self.actions;
            } else if i.modifiers.is_none() {
                if i.key_pressed(Key::B) || (self.actions && i.key_pressed(Key::Enter)) {
                    next.thread = !next.thread;
                    self.actions = false;
                } else if !self.actions {
                    if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowRight) {
                        next.style = match next.style {
                            Style::Vamp => Style::Velvet,
                            Style::Velvet => Style::Vamp,
                        };
                    } else if i.key_pressed(Key::Num1) {
                        next.style = Style::Vamp;
                    } else if i.key_pressed(Key::Num2) {
                        next.style = Style::Velvet;
                    }
                }
            }
        });
        let area = ui.max_rect();
        let cx = area.center().x;
        let text = ui.visuals().strong_text_color();
        let dim = ui.visuals().text_color();
        let footer = area.bottom() - 14.;
        let strip = footer - 56.;
        ui.painter().text(
            pos2(area.left() + 43., area.top() + 20.),
            Align2::LEFT_CENTER,
            "App Icon",
            FontId::proportional(15.),
            text,
        );
        let center = pos2(cx, (area.top() + 50. + strip - 36.) / 2.);
        let size = (strip - area.top() - 92.).clamp(64., 96.);
        for (index, (style, texture)) in self.previews.iter().enumerate() {
            let card = Rect::from_center_size(
                pos2(cx - 60. + 120. * index as f32, strip),
                vec2(112., 48.),
            );
            let response = ui.interact(card, ui.id().with(("finish", index)), Sense::click());
            if response.clicked() {
                next.style = *style;
            }
            if self.profile.style == *style {
                let icon = Rect::from_center_size(center, egui::Vec2::splat(size));
                paint_icon(ui, texture.id(), icon);
                ui.painter()
                    .rect_filled(card, 10., Color32::from_white_alpha(22));
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(card, 10., Color32::from_white_alpha(12));
            }
            paint_icon(
                ui,
                texture.id(),
                Rect::from_center_size(card.center() - vec2(22., 0.), egui::Vec2::splat(28.)),
            );
            ui.painter().text(
                card.center(),
                Align2::LEFT_CENTER,
                style.label(),
                FontId::proportional(14.),
                text,
            );
            response.on_hover_text(format!("{} · {}", style.label(), index + 1));
        }
        if !self.message.is_empty() {
            ui.painter().text(
                pos2(cx, strip - 37.),
                Align2::CENTER_CENTER,
                &self.message,
                FontId::proportional(12.),
                dim,
            );
        }
        let right = area.right() - 11.;
        if area.width() > 440. {
            let badge = Rect::from_center_size(pos2(area.left() + 18., footer), vec2(9., 9.));
            ui.painter().rect_stroke(
                badge,
                2.,
                egui::Stroke::new(1.2_f32, dim),
                egui::StrokeKind::Inside,
            );
            ui.painter().circle_filled(badge.right_top(), 1.5, dim);
            ui.painter().text(
                pos2(area.left() + 31., footer),
                Align2::LEFT_CENTER,
                "App Icon",
                FontId::proportional(12.),
                dim,
            );
        }
        let hint = |end: f32, width: f32, label: &str, keys: &[&str], active: bool| {
            let rect =
                Rect::from_center_size(pos2(right - end - width / 2., footer), vec2(width, 24.));
            let response = ui.interact(rect, ui.id().with(label), Sense::click());
            let mut x = rect.right();
            let fill = if ui.visuals().dark_mode {
                Color32::from_gray(if active || response.hovered() { 62 } else { 40 })
            } else {
                Color32::from_gray(224)
            };
            for key in keys.iter().rev() {
                let w = if *key == "Ctrl" { 29. } else { 20. };
                let center = pos2(x - w / 2., footer);
                let cap = Rect::from_center_size(center, vec2(w, 20.));
                ui.painter().rect_filled(cap, 4., fill);
                ui.painter().rect_stroke(
                    cap,
                    4.,
                    egui::Stroke::new(1_f32, Color32::from_white_alpha(24)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    center,
                    Align2::CENTER_CENTER,
                    key,
                    FontId::proportional(12.),
                    dim,
                );
                x -= w + 3.;
            }
            ui.painter().text(
                pos2(x - 4., footer),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(12.),
                if response.hovered() || active {
                    text
                } else {
                    dim
                },
            );
            response.clicked()
        };
        if hint(203., 88., "Finish", &["←", "→"], false) {
            next.style = if next.style == Style::Vamp {
                Style::Velvet
            } else {
                Style::Vamp
            };
        }
        if hint(119., 70., "Thread", &["B"], next.thread) {
            next.thread = !next.thread;
        }
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        if hint(0., 108., "Actions", &[modifier, "K"], self.actions) {
            self.actions = !self.actions;
        }
        if self.actions {
            let popup = Rect::from_min_size(pos2(right - 170., footer - 62.), vec2(170., 40.));
            let label = if next.thread {
                "Hide Thread    B"
            } else {
                "Show Thread    B"
            };
            let response = ui.put(popup, egui::Button::new(label));
            if response.clicked() {
                next.thread = !next.thread;
                self.actions = false;
            }
        }
        if next != self.profile {
            if let Err(message) = self.apply(ui.ctx(), app, next) {
                self.message = message;
            }
            ui.ctx().request_repaint();
        }
    }
}

fn paint_icon(ui: &Ui, id: TextureId, rect: Rect) {
    ui.painter().image(
        id,
        rect,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

#[test]
fn finish_shortcuts_wrap_and_thread_is_independent() {
    let ctx = egui::Context::default();
    let home =
        std::env::temp_dir().join(format!("silex-icon-picker-{}", getrandom::u64().unwrap()));
    let mut app = Launcher::new(home.clone(), true);
    let mut startup = crate::startup::Start::default();
    let mut args = vec!["--mode".into(), "studio3d".into(), "--blood".into()];
    while startup.parse(&mut args).unwrap() {}
    startup.apply(&mut app).unwrap();
    assert_eq!(app.mode, "shell");
    let mut shell = ShellPrefs::default();
    let mut render = |shell: &mut ShellPrefs, key: Key, modifiers: egui::Modifiers| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(750., 460.))),
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                shell.show(ui, &mut app);
            });
        });
    };
    for (key, want) in [
        (Key::ArrowLeft, Style::Velvet),
        (Key::ArrowRight, Style::Vamp),
        (Key::Num2, Style::Velvet),
        (Key::Num1, Style::Vamp),
    ] {
        render(&mut shell, key, egui::Modifiers::NONE);
        assert_eq!(shell.profile.style, want);
        assert!(shell.profile.thread);
    }
    render(&mut shell, Key::B, egui::Modifiers::NONE);
    assert!(!shell.profile.thread);
    render(&mut shell, Key::K, egui::Modifiers::COMMAND);
    assert!(shell.actions);
    render(&mut shell, Key::Enter, egui::Modifiers::NONE);
    assert!(shell.profile.thread);
    assert!(!shell.dismiss_actions());
    assert_eq!(app.options["app_icon_thread"], true);
    assert!(!app.options.contains_key("app_icon"));
    assert!(!home.exists());
}
