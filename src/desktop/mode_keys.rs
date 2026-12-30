//! Launcher-local mode toggles. Registered system-wide shortcuts are handled separately.
use super::{Key, Panel, egui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    View(&'static str),
    Overlay(&'static str),
    Files,
    PinDev,
    Quit,
    Reload,
    Hide,
}

fn chord(
    key: Key,
    m: egui::Modifiers,
    mode: &str,
    dev: bool,
    empty: bool,
    actions: bool,
) -> Option<Target> {
    use Target::*;
    if mode == "file" && empty && !actions && key == Key::Backspace && m.is_none() {
        return Some(Files);
    }
    if !m.command || m.alt || (m.ctrl && m.mac_cmd) {
        return None;
    }
    Some(match (key, m.shift) {
        (Key::Q, false) if mode != "windows" || actions => Quit,
        (Key::R, false) if !actions && matches!(mode, "root" | "file") => Reload,
        (Key::H, false) if !actions && mode == "root" => Hide,
        (Key::Comma, false) => View("settings"),
        (Key::F, false) if !actions && matches!(mode, "root" | "file" | "screenshots") => Files,
        (Key::V, true) => View("clipboard"),
        (Key::E, true) => View("emoji"),
        (Key::M, true) if mode != "clipboard" => Overlay("camera"),
        (Key::W, true) => View("weather"),
        (Key::S, true) => View("schedule"),
        (Key::A, true) => Overlay("audio"),
        (Key::B, true) => Overlay("bluetooth"),
        (Key::P, true) if dev => PinDev,
        (Key::P, true) => View("processes"),
        _ => return None,
    })
}

impl Panel {
    pub(super) fn mode_keys(&mut self, ctx: &egui::Context) -> bool {
        crate::preferences::Preferences::guard_recorded_keys(ctx);
        if self.script.is_some()
            || self.layout.is_some()
            || self.layout_job.is_some()
            || self.arguments.is_some()
            || self.open_with.is_some()
            || self.app.mode == "tour"
            || self.app.mode == "settings" && self.preferences.editing()
            || self.app.mode == "emoji" && self.composing_emoji()
            || self.app.mode == "storage" && self.inspector.storage_busy()
            || self.editor.clipboard_active()
            || matches!(self.app.mode.as_str(), "quicklinks" | "snippets") && self.editor.editing()
            || ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return false;
        }

        let dev = self.session.is_some()
            || ["_dev_view", "_pin_dev", "_shader_dir", "_dev_toggled"]
                .iter()
                .any(|key| self.app.options.contains_key(*key));
        let overlay = self.native.overlay();
        let mode = overlay.unwrap_or(&self.app.mode);
        let latch = egui::Id::new("silex-mode-clipboard-held");
        let mut held = ctx.data(|d| d.get_temp::<bool>(latch)).unwrap_or(false);
        let target = ctx.input_mut(|input| {
            let mut target = None;
            let modifiers = input.modifiers;
            input.events.retain(|event| {
                let choice = match event {
                    // egui-winit turns primary+V into Paste even with Shift.
                    // No text event is emitted for an empty or non-text clipboard.
                    egui::Event::Paste(_)
                        if modifiers.command
                            && modifiers.shift
                            && !modifiers.alt
                            && !(modifiers.ctrl && modifiers.mac_cmd) =>
                    {
                        if std::mem::replace(&mut held, true) {
                            return false;
                        }
                        Some(Target::View("clipboard"))
                    }
                    egui::Event::Key {
                        key: Key::V,
                        pressed: false,
                        modifiers,
                        ..
                    } => {
                        if std::mem::take(&mut held) {
                            return true;
                        }
                        chord(
                            Key::V,
                            *modifiers,
                            mode,
                            dev,
                            self.query.is_empty(),
                            self.actions,
                        )
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => {
                        let choice = chord(
                            *key,
                            *modifiers,
                            mode,
                            dev,
                            self.query.is_empty(),
                            self.actions,
                        );
                        if *key == Key::V && choice.is_some() {
                            held = true;
                        }
                        choice
                    }
                    _ => None,
                };
                if target.is_none() && choice.is_some() {
                    target = choice;
                    return false;
                }
                true
            });
            held &= input.focused;
            target
        });
        ctx.data_mut(|d| d.insert_temp(latch, held));
        let Some(target) = target else { return false };

        // Reuse the overlay's own cancellation path, including its pending
        // confirmations. Do not replace an in-flight native operation.
        if self.native.busy() {
            if let Target::Overlay(key) = target
                && overlay == Some(key)
            {
                self.poll_native(ctx, true);
                ctx.request_repaint();
                return true;
            }
            return false;
        }
        match target {
            Target::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Target::Hide | Target::Reload => self.root_reload_key(ctx, target == Target::Hide),
            Target::PinDev => {
                self.app.options.insert("_dev_toggled".into(), true.into());
                self.notice = if silex::automation::pin_panel(&mut self.app, "toggle") {
                    "Dev panel pinned"
                } else {
                    "Dev panel unpinned"
                }
                .into();
                return false;
            }
            Target::Overlay(key) => {
                self.actions = false;
                self.quicklink_stage = None;
                self.start_native(key, ctx, false);
            }
            Target::Files => {
                let mode = if self.app.mode == "file" {
                    "root"
                } else {
                    "file"
                };
                let _ = self.app.set_mode(mode);
                self.refresh();
            }
            Target::View(view) => {
                let mode = if self.app.mode == view { "root" } else { view };
                let _ = self.app.set_mode(mode);
                self.query.clear();
                self.refresh();
            }
        }
        ctx.request_repaint();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    #[test]
    fn globals_respect_local_editors_and_modifier_distinctions() {
        let cmd = Modifiers::COMMAND;
        let shift = cmd | Modifiers::SHIFT;
        let target = |key, m, mode, dev| chord(key, m, mode, dev, false, false);
        assert_eq!(target(Key::M, shift, "clipboard", false), None);
        assert_eq!(target(Key::Q, cmd, "windows", false), None);
        assert_eq!(target(Key::Q, cmd, "root", false), Some(Target::Quit));
        assert_eq!(target(Key::R, cmd, "root", false), Some(Target::Reload));
        assert_eq!(target(Key::H, cmd, "root", false), Some(Target::Hide));
        assert_eq!(chord(Key::R, cmd, "root", false, false, true), None);
        assert_eq!(
            target(Key::M, shift, "root", false),
            Some(Target::Overlay("camera"))
        );
        assert_eq!(
            target(Key::A, shift, "root", false),
            Some(Target::Overlay("audio"))
        );
        assert_eq!(
            target(Key::B, shift, "root", false),
            Some(Target::Overlay("bluetooth"))
        );
        assert_eq!(
            target(Key::P, shift, "root", false),
            Some(Target::View("processes"))
        );
        assert_eq!(target(Key::P, shift, "root", true), Some(Target::PinDev));
        assert_eq!(target(Key::P, cmd, "root", false), None);
        assert_eq!(target(Key::E, cmd, "root", false), None);
        assert_eq!(target(Key::E, shift | Modifiers::ALT, "root", false), None);
        assert_eq!(
            target(Key::Comma, cmd, "root", false),
            Some(Target::View("settings"))
        );
        assert_eq!(chord(Key::F, cmd, "root", false, false, true), None);
        assert_eq!(
            chord(Key::Backspace, Modifiers::NONE, "file", false, true, false),
            Some(Target::Files)
        );
        assert_eq!(
            chord(Key::Backspace, Modifiers::NONE, "file", false, false, false),
            None
        );
    }

    fn press(panel: &mut Panel, ctx: &egui::Context, key: Key, modifiers: Modifiers) {
        let input = egui::RawInput {
            modifiers,
            events: [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .into(),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            panel.draw(ctx);
        });
    }
    #[test]
    fn file_scope_keeps_query_and_mode_chords_toggle_to_root() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.query = "example".into();
        panel.refresh();
        for mode in ["file", "root"] {
            press(&mut panel, &ctx, Key::F, Modifiers::COMMAND);
            assert_eq!(panel.query, "example");
            assert_eq!(panel.app.mode, mode);
        }
        for (key, mode) in [
            (Key::W, "weather"),
            (Key::S, "schedule"),
            (Key::V, "clipboard"),
            (Key::E, "emoji"),
        ] {
            for next in [mode, "root"] {
                press(&mut panel, &ctx, key, Modifiers::COMMAND | Modifiers::SHIFT);
                assert_eq!(panel.app.mode, next);
                assert!(panel.query.is_empty());
            }
        }
    }
    #[test]
    fn clipboard_chord_accepts_host_paste_or_release_without_replaying_the_contents() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        let modifiers = Modifiers::COMMAND | Modifiers::SHIFT;
        let release = egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        };
        for (event, mode) in [
            (egui::Event::Paste("synthetic".into()), "clipboard"),
            (egui::Event::Paste("synthetic".into()), "clipboard"),
            (release.clone(), "clipboard"),
            (release, "root"),
        ] {
            let input = egui::RawInput {
                modifiers,
                events: vec![event],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                panel.mode_keys(ctx);
                assert!(
                    ctx.input(|i| !i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))))
                );
            });
            assert_eq!(panel.app.mode, mode);
            assert!(panel.query.is_empty());
        }
    }
    #[test]
    fn close_only_requests_the_host_viewport_and_windows_reserves_its_chord() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        let modifiers = Modifiers::COMMAND;
        for (mode, actions, closes) in [
            ("root", false, true),
            ("windows", false, false),
            ("windows", true, true),
        ] {
            panel.app.mode = mode.into();
            panel.actions = actions;
            let input = egui::RawInput {
                modifiers,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key: Key::Q,
                        pressed,
                        modifiers,
                        physical_key: None,
                        repeat: false,
                    })
                    .into(),
                ..Default::default()
            };
            let frame = ctx.run(input, |ctx| {
                assert_eq!(panel.mode_keys(ctx), closes);
            });
            assert_eq!(
                frame.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::Close),
                closes
            );
        }
    }
}
