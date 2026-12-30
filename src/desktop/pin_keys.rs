//! Keyboard and action-menu moves share the pointer drag's persistence path.
use super::{Key, Panel, egui};

impl Panel {
    fn favorite_context(&self) -> bool {
        self.app.mode == "root"
            && !self.query.starts_with("uninstall ")
            && self.inspection.is_none()
            && !self.root_plugins.focused()
            && !self.widget_focused()
            && self.script.is_none()
            && self.open_with.is_none()
            && self.quicklink_stage.is_none()
            && self.arguments.is_none()
            && self.layout.is_none()
            && self.layout_job.is_none()
            && !self.native.busy()
    }

    pub(super) fn favorite_action(&self) -> bool {
        self.favorite_context()
            && self
                .rows
                .get(self.selected)
                .is_some_and(|row| self.app.can_favorite(row))
    }

    pub(super) fn save_favorite(&mut self, pin: bool) {
        let Some(row) = self
            .rows
            .get(self.selected)
            .filter(|_| self.favorite_context())
        else {
            return;
        };
        let key = row.key.clone();
        if let Err(message) = self.app.set_favorite(row, pin) {
            self.notice = message;
            return;
        }
        self.refresh();
        if let Some(index) = self.rows.iter().position(|row| row.key == key) {
            self.selected = index;
        }
        self.notice = if pin { "Pinned" } else { "Unpinned" }.into();
    }

    pub(super) fn favorite_chord(&mut self, ctx: &egui::Context) -> bool {
        if !ctx.input(|i| i.key_pressed(Key::P))
            || !self.favorite_action()
            || ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return false;
        }
        let toggle = ctx.input_mut(|input| {
            let mut toggle = false;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key: Key::P,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } = event
                    && modifiers.command
                    && !modifiers.shift
                    && !modifiers.alt
                    && !(modifiers.ctrl && modifiers.mac_cmd)
                {
                    toggle |= !repeat;
                    return false;
                }
                true
            });
            toggle
        });
        if toggle {
            let pin = !self
                .app
                .profile
                .pins()
                .contains(&self.rows[self.selected].key);
            self.save_favorite(pin);
        }
        toggle
    }

    /// Only the unfiltered, contiguous block of visible pins can move.
    pub(super) fn pin_position(&self) -> Option<(usize, usize)> {
        if !self.query.is_empty() || !self.favorite_context() {
            return None;
        }
        let pins = self.app.profile.pins();
        let n = self
            .rows
            .iter()
            .take_while(|row| pins.contains(&row.key))
            .count();
        if self.selected >= n || self.rows[n..].iter().any(|row| pins.contains(&row.key)) {
            return None;
        }
        Some((self.selected, n))
    }

    pub(super) fn step_pin(&mut self, up: bool) {
        let Some((at, count)) = self.pin_position() else {
            return;
        };
        let to = if up {
            at.saturating_sub(1)
        } else {
            (at + 1).min(count - 1)
        };
        if to != at
            && let Err(error) = self.reorder(at, to)
        {
            self.notice = error;
        }
    }

    pub(super) fn pin_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.actions || self.pin_position().is_none() {
            return false;
        }
        let direction = ctx.input_mut(|input| {
            let mut direction = None;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key: key @ (Key::ArrowUp | Key::ArrowDown),
                    pressed: true,
                    modifiers,
                    ..
                } = event
                    && modifiers.command
                    && modifiers.shift
                    && !modifiers.alt
                    && !(modifiers.mac_cmd && modifiers.ctrl)
                {
                    direction = Some(*key == Key::ArrowUp);
                    return false;
                }
                true
            });
            direction
        });
        if let Some(up) = direction {
            // The chord stays consumed at an endpoint so a widget cannot steal focus.
            self.step_pin(up);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn panel() -> Panel {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        for row in panel.rows.iter().take(3).rev() {
            panel.app.pin(&row.key, true).unwrap();
        }
        panel.refresh();
        panel
    }

    #[test]
    fn primary_p_toggles_in_root_and_actions_and_follows_the_item() {
        let mut panel = panel();
        panel.selected = panel.app.profile.pins().len();
        let key = panel.rows[panel.selected].key.clone();
        let ctx = egui::Context::default();
        for (menu, repeat, pinned) in [
            (false, false, true),
            (false, true, true),
            (true, false, false),
        ] {
            panel.actions = menu;
            let modifiers = Modifiers::COMMAND;
            let input = egui::RawInput {
                modifiers,
                // Keep the first press held so egui marks the next event as a repeat.
                events: [true, false]
                    .into_iter()
                    .filter(|pressed| *pressed || repeat || menu)
                    .map(|pressed| egui::Event::Key {
                        key: Key::P,
                        physical_key: None,
                        pressed,
                        repeat,
                        modifiers,
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| panel.draw(ctx));
            assert_eq!(panel.app.profile.pins().contains(&key), pinned);
            assert_eq!(panel.rows[panel.selected].key, key);
            assert!(!panel.actions);
        }
        panel.query = "define ephemeral".into();
        panel.refresh();
        assert!(!panel.favorite_action());
    }

    #[test]
    fn moves_preserve_selection_stop_at_edges_and_leave_ordinary_navigation_alone() {
        let mut panel = panel();
        let ctx = egui::Context::default();
        let original = panel.app.profile.pins().to_vec();
        let key = original[0].clone();
        let chord = Modifiers::COMMAND | Modifiers::SHIFT;
        for (code, mods, expected) in [
            (Key::ArrowUp, chord, 0),
            (Key::ArrowDown, chord, 1),
            (Key::ArrowDown, chord, 2),
            (Key::ArrowDown, chord, 2),
            (Key::ArrowUp, chord, 1),
            (Key::ArrowUp, chord, 0),
            (Key::ArrowDown, Modifiers::NONE, 1),
        ] {
            let input = egui::RawInput {
                modifiers: mods,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key: code,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: mods,
                    })
                    .into(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| panel.draw(ctx));
            assert_eq!(panel.selected, expected);
            if mods.command {
                assert_eq!(panel.rows[expected].key, key);
                assert_eq!(panel.app.profile.pins()[expected], key);
            }
        }
        assert_eq!(panel.app.profile.pins(), original);
    }

    #[test]
    fn filtered_overlaid_and_fragmented_lists_never_reorder() {
        let mut panel = panel();
        let original = panel.app.profile.pins().to_vec();
        panel.query = "filtered".into();
        assert!(panel.pin_position().is_none());
        panel.query.clear();
        panel.inspection = Some(vec![]);
        assert!(panel.pin_position().is_none());
        panel.inspection = None;
        panel.selected = 3;
        assert!(panel.pin_position().is_none());
        panel.selected = 0;
        panel.rows.swap(2, 3);
        assert!(panel.pin_position().is_none());
        panel.step_pin(false);
        assert_eq!(panel.app.profile.pins(), original);
    }
}
