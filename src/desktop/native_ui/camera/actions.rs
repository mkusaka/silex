//! Camera owns its commands while the launcher search field is hidden.
use super::{Camera, Path, egui};
use egui::{Event, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Copy,
    Photo,
    Save,
    Mirror,
    Device(usize),
}

pub(super) struct Menu {
    scan: Option<(&'static str, String)>,
    filter: String,
    cursor: usize,
}

impl Camera {
    fn scan_identity(&self) -> Option<(&'static str, &str)> {
        self.hit
            .as_ref()
            .map(|(hit, _)| (hit.kind, hit.payload.as_str()))
    }

    pub(super) fn open_menu(&mut self) {
        self.menu = Some(Menu {
            scan: self
                .scan_identity()
                .map(|(kind, payload)| (kind, payload.to_owned())),
            filter: String::new(),
            cursor: 0,
        });
    }

    fn choices(&self) -> Vec<(Action, String)> {
        use Action::*;
        let mut rows = Vec::new();
        if let Some((hit, _)) = &self.hit {
            if hit.url().is_some() {
                rows.push((Open, "Open Scanned URL".into()));
                rows.push((Copy, "Copy Scanned URL".into()));
            } else {
                rows.push((Copy, format!("Copy Scanned {}", hit.kind)));
            }
        }
        if self.demo || self.frame.is_some() {
            rows.extend([(Photo, "Copy Photo".into()), (Save, "Save Photo".into())]);
        }
        rows.push((
            Mirror,
            if self.mirrored {
                "Unmirror Preview"
            } else {
                "Mirror Preview"
            }
            .into(),
        ));
        if self.discovering.is_none() && !self.demo {
            rows.extend(
                self.devices
                    .iter()
                    .enumerate()
                    .map(|(idx, d)| (Device(idx), d.name.clone())),
            );
        }
        rows
    }

    fn shortcut(&self, event: &Event) -> Option<Action> {
        use Action::*;
        if matches!(event, Event::Copy) {
            return self.hit.as_ref().map(|_| Copy);
        }
        let Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers: m,
            ..
        } = event
        else {
            return None;
        };
        if m.alt || (m.ctrl && m.mac_cmd) {
            return None;
        }
        match (key, m.command, m.shift) {
            (Key::C, true, false) if self.hit.is_some() => Some(Copy),
            (Key::S, true, false) => Some(Save),
            (Key::S, false, _) if self.devices.len() > 1 && self.discovering.is_none() => {
                Some(Device((self.selected + 1) % self.devices.len()))
            }
            (Key::M, false, _) => Some(Mirror),
            (Key::Space, false, false) => Some(Photo),
            (Key::Enter, false, false) => self
                .choices()
                .first()
                .and_then(|(action, _)| (*action != Mirror).then_some(*action)),
            _ => None,
        }
    }

    pub(super) fn run_action(&mut self, ctx: &egui::Context, home: &Path, action: Action) {
        use Action::*;
        match action {
            Mirror => self.mirrored = !self.mirrored,
            _ if self.demo => self.message = "Demo · no system changes".into(),
            Device(index) => {
                if self.discovering.is_none()
                    && index < self.devices.len()
                    && index != self.selected
                {
                    self.stop();
                    self.selected = index;
                    self.message = "Camera selected. Start preview to use it.".into();
                }
            }
            Photo | Save => self.snap(ctx, home, action == Save),
            Copy | Open => {
                let Some((hit, _)) = &self.hit else { return };
                if action == Copy {
                    ctx.copy_text(hit.payload.clone());
                    self.message = "Code copied".into();
                } else if let Some(url) = hit.url() {
                    self.message = match silex::platform::open(url.as_str()) {
                        Ok(()) => "Opened scanned URL".into(),
                        Err(e) => e,
                    };
                }
            }
        }
    }

    pub(super) fn camera_keys(&mut self, ctx: &egui::Context, home: &Path) {
        let was_open = self.menu.is_some();
        if ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::K)) {
            if self.menu.take().is_some() {
                return;
            }
            self.open_menu();
        }
        let Some(mut menu) = self.menu.take() else {
            let mut selected = None;
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    if let Some(action) = self.shortcut(event) {
                        selected.get_or_insert(action);
                        return false;
                    }
                    true
                })
            });
            if let Some(action) = selected {
                self.run_action(ctx, home, action);
            }
            return;
        };
        // A changed/expired result must never redirect Return to another
        // URL, to a photo copy, or to a different scan's text.
        if menu
            .scan
            .as_ref()
            .map(|(kind, payload)| (*kind, payload.as_str()))
            != self.scan_identity()
        {
            self.message = "Scan changed. Reopen Actions to review it.".into();
            return;
        }
        let needle = menu.filter.trim().to_lowercase();
        let mut rows = self.choices();
        rows.retain(|(_, label)| label.to_lowercase().contains(&needle));
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let moved = if key(Key::ArrowDown) {
            menu.cursor += 1;
            true
        } else if key(Key::ArrowUp) {
            menu.cursor = menu.cursor.saturating_sub(1);
            true
        } else {
            false
        };
        menu.cursor = menu.cursor.min(rows.len().saturating_sub(1));
        let mut selected = if key(Key::Enter) {
            rows.get(menu.cursor).map(|r| r.0)
        } else {
            None
        };
        let popup = egui::Area::new("camera-actions".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12., -42.))
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                if ui.is_sizing_pass() {
                    ctx.request_discard("paint camera actions");
                }
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(240.);
                    if rows.is_empty() {
                        ui.weak("No matching actions");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(230.)
                        .show(ui, |ui| {
                            for (index, (action, label)) in rows.iter().enumerate() {
                                let row = ui.add_sized(
                                    [240., 26.],
                                    egui::Button::selectable(index == menu.cursor, label),
                                );
                                if index == menu.cursor && moved {
                                    row.scroll_to_me(None);
                                }
                                if row.clicked() {
                                    selected = Some(*action);
                                }
                            }
                        });
                    let editor = ui.add(
                        egui::TextEdit::singleline(&mut menu.filter)
                            .id(egui::Id::new("camera-action-filter"))
                            .char_limit(255)
                            .hint_text("Filter actions..."),
                    );
                    editor.request_focus();
                    if editor.changed() {
                        menu.cursor = 0;
                        selected = None;
                        ctx.request_discard("apply camera action filter");
                    }
                });
            });
        if let Some(choice) = selected {
            self.run_action(ctx, home, choice);
        } else if !was_open || !popup.response.clicked_elsewhere() {
            self.menu = Some(menu);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        }
    }

    #[test]
    fn scan_actions_follow_payload_and_reject_changed_results() {
        let ctx = egui::Context::default();
        let mut cam = Camera::new(
            &ctx,
            true,
            Some("QR\thttps://example.org/Fixture\t.25\t.1\t.5\t.8"),
        );
        let enter = press(Key::Enter, Modifiers::NONE);
        assert_eq!(
            cam.choices().iter().map(|r| r.0).collect::<Vec<_>>(),
            [
                Action::Open,
                Action::Copy,
                Action::Photo,
                Action::Save,
                Action::Mirror
            ]
        );
        assert_eq!(cam.shortcut(&enter), Some(Action::Open));
        for copy in [Event::Copy, press(Key::C, Modifiers::COMMAND)] {
            assert_eq!(cam.shortcut(&copy), Some(Action::Copy));
        }
        assert_eq!(
            cam.shortcut(&press(Key::S, Modifiers::COMMAND)),
            Some(Action::Save)
        );
        assert_eq!(
            cam.shortcut(&press(Key::Space, Modifiers::NONE)),
            Some(Action::Photo)
        );
        cam.open_menu();
        cam.hit.as_mut().unwrap().0.payload = "second value".into();
        let output = ctx.run(
            egui::RawInput {
                events: vec![enter.clone()],
                ..Default::default()
            },
            |ctx| {
                cam.camera_keys(ctx, Path::new(""));
            },
        );
        assert!(output.platform_output.commands.is_empty());
        assert!(cam.menu.is_none() && cam.message.starts_with("Scan changed"));
        assert_eq!(cam.choices()[0].1, "Copy Scanned QR");
        assert_eq!(cam.shortcut(&enter), Some(Action::Copy));
        cam.hit = None;
        assert_eq!(cam.shortcut(&enter), Some(Action::Photo));
        assert_eq!(cam.shortcut(&Event::Copy), None);
    }

    #[test]
    fn demo_routes_are_inert_except_for_local_mirror() {
        let ctx = egui::Context::default();
        let mut cam = Camera::new(&ctx, true, Some("EAN-13\t9780201616224\t.25\t.25\t.5\t.5"));
        assert_eq!(cam.choices()[0].1, "Copy Scanned EAN-13");
        for action in [Action::Copy, Action::Save, Action::Open, Action::Photo] {
            cam.run_action(&ctx, Path::new(""), action);
            assert!(cam.message.starts_with("Demo"));
        }
        assert_eq!(cam.count, 0);
        assert!(cam.preview.is_none() && cam.saved.is_none());
        cam.run_action(&ctx, Path::new(""), Action::Mirror);
        assert!(!cam.mirrored);
        cam.open_menu();
        assert!(!cam.show(&ctx, Path::new(""), true));
        assert!(cam.show(&ctx, Path::new(""), true));
    }
}
