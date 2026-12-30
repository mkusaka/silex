//! Keyboard and action-menu moves share the pointer drag's persistence path.
use super::{Key, Panel, egui};

impl Panel {
    /// Only the unfiltered, contiguous block of visible pins can move.
    pub(super) fn pin_position(&self) -> Option<(usize, usize)> {
        if self.app.mode != "root"
            || !self.query.is_empty()
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.widget_focused()
            || self.script.is_some()
            || self.open_with.is_some()
            || self.quicklink_stage.is_some()
            || self.arguments.is_some()
            || self.layout.is_some()
            || self.layout_job.is_some()
            || self.native.busy()
        {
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
