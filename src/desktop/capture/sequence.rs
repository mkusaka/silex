//! Linux headless input is sampled at 120 Hz. Lay out the original list once
//! before navigating so moving rows have origins and editors can take focus.
use super::{Panel, egui};

pub(super) struct Sequence {
    pub frames: usize,
    downs: usize,
    pin: bool,
    menu: bool,
    filter: Vec<char>,
}

impl Sequence {
    pub fn prepare(panel: &mut Panel, downs: usize, pin: bool, ticks: Option<usize>) -> Self {
        panel.motion.headless = true;
        // Restored scenes and proof cards already have their own selection and overlays.
        let replay = panel.app.demo
            && !panel.app.options.contains_key("_card")
            && !panel.app.options.contains_key("_dev_view")
            && panel.inspection.is_none();
        let downs = if replay { downs.min(720) } else { 0 };
        // A Down may move from an answer to a pinnable result. Recheck at dispatch.
        let pin = replay && pin && (downs > 0 || panel.favorite_action());
        let menu = replay && panel.actions;
        let filter: Vec<char> = if menu {
            panel.actions = false;
            std::mem::take(&mut panel.actions_query)
                .chars()
                .take(720)
                .collect()
        } else {
            Vec::new()
        };
        let steps = downs + usize::from(pin) + usize::from(menu) + filter.len();
        let frames = if steps > 0 {
            1 + steps + ticks.unwrap_or(16).min(720)
        } else {
            ticks.unwrap_or(2).clamp(2, 720)
        };
        Self {
            frames,
            downs,
            pin,
            menu,
            filter,
        }
    }

    pub fn input(&self, frame: usize, panel: &Panel, command: bool) -> egui::RawInput {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            time: Some(frame as f64 / 120.),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(2.);
        input.modifiers.command = command;
        let after_downs = self.downs + 1;
        let after_pin = after_downs + usize::from(self.pin);
        let key = if (1..=self.downs).contains(&frame) {
            Some((egui::Key::ArrowDown, egui::Modifiers::NONE))
        } else if self.pin && frame == after_downs && panel.favorite_action() {
            Some((egui::Key::P, egui::Modifiers::COMMAND))
        } else if self.menu && frame == after_pin {
            Some((egui::Key::K, egui::Modifiers::COMMAND))
        } else {
            None
        };
        if let Some((key, modifiers)) = key {
            input.modifiers = modifiers;
            input
                .events
                .extend([true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    modifiers,
                    pressed,
                    repeat: false,
                }));
        } else if panel.actions
            && frame > after_pin
            && let Some(ch) = self.filter.get(frame - after_pin - 1)
        {
            input.modifiers = egui::Modifiers::NONE;
            input.events.push(egui::Event::Text(ch.to_string()));
        }
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silex::Launcher;

    #[test]
    fn captures_toggle_once_keep_the_moved_row_selected_and_never_save_overrides() {
        let home = std::env::temp_dir().join(format!("silex-pin-capture-{}", std::process::id()));
        std::fs::create_dir(&home).unwrap();
        for synthetic in [true, false] {
            for (selection, menu) in [(0, false), (3, true)] {
                let mut panel = Panel::new(Launcher::demo_catalog(home.clone(), synthetic));
                panel.actions = menu;
                if menu {
                    panel.actions_query = "Unpin".into();
                }
                let key = panel.rows[selection].key.clone();
                let before = panel.app.profile.pins().to_vec();
                let sequence = Sequence::prepare(&mut panel, selection, true, Some(0));
                assert_eq!(sequence.frames, if menu { 11 } else { 2 });
                let ctx = egui::Context::default();
                for frame in 0..sequence.frames {
                    let input = sequence.input(frame, &panel, false);
                    let output = ctx.run(input, |ctx| panel.draw(ctx));
                    assert_eq!(panel.actions, menu && frame >= selection + 2);
                    if menu && frame == sequence.frames - 1 {
                        assert_eq!(panel.actions_query, "Unpin");
                        assert!(output.shapes.iter().any(|shape| matches!(
                            &shape.shape,
                            egui::Shape::Text(text) if text.galley.text() == "Unpin Favorite"
                        )));
                    }
                    if frame <= selection {
                        assert_eq!(panel.selected, frame);
                        assert_eq!(panel.app.profile.pins(), before);
                        continue;
                    }
                    assert_eq!(panel.rows[panel.selected].key, key);
                    if selection == 0 {
                        assert_eq!(panel.app.profile.pins(), &before[1..]);
                    } else {
                        assert_eq!(panel.app.profile.pins().last(), Some(&key));
                        assert_eq!(panel.app.profile.pins().len(), before.len() + 1);
                    }
                }
            }
        }
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0);
        std::fs::remove_dir(home).unwrap();
    }

    #[test]
    fn filter_replays_unicode_scalars_without_command_modifiers() {
        let mut panel = Panel::new(Launcher::demo_catalog(Default::default(), true));
        panel.actions = true;
        panel.actions_query = "é🦀".into();
        let sequence = Sequence::prepare(&mut panel, 0, false, None);
        assert_eq!(sequence.frames, 20);
        let ctx = egui::Context::default();
        for (frame, filter) in ["", "", "é", "é🦀"].into_iter().enumerate() {
            let input = sequence.input(frame, &panel, true);
            let _ = ctx.run(input, |ctx| panel.draw(ctx));
            assert_eq!(panel.actions_query, filter);
            assert!(panel.query.is_empty());
        }
    }

    #[test]
    fn downs_reveal_lower_rows_at_capture_scale_even_with_the_command_hint() {
        for reduced in [false, true] {
            let mut panel = Panel::new(Launcher::demo_catalog(Default::default(), true));
            let ctx = egui::Context::default();
            if reduced {
                super::super::super::reduce_motion(&ctx);
            }
            let sequence =
                Sequence::prepare(&mut panel, 12, false, if reduced { Some(2) } else { None });
            let title = panel.rows[12].title.clone();
            for frame in 0..sequence.frames {
                let input = sequence.input(frame, &panel, true);
                let output = ctx.run(input, |ctx| panel.draw(ctx));
                assert_eq!(panel.selected, frame.min(12));
                if frame == 0 || frame == sequence.frames - 1 {
                    let visible = output.shapes.iter().any(|shape| {
                        matches!(
                            &shape.shape,
                            egui::Shape::Text(text) if text.galley.text() == title &&
                                shape.clip_rect.contains(text.pos + text.galley.size() * 0.5)
                        )
                    });
                    assert_eq!(visible, frame != 0);
                    assert_eq!(output.pixels_per_point, 2.);
                }
            }
        }
    }

    #[test]
    fn static_scenes_stay_fast_and_calculated_answers_are_not_pinned() {
        let mut panel = Panel::new(Launcher::demo_catalog(Default::default(), true));
        assert_eq!(Sequence::prepare(&mut panel, 0, false, None).frames, 2);
        assert_eq!(Sequence::prepare(&mut panel, 0, true, Some(0)).frames, 2);
        assert_eq!(Sequence::prepare(&mut panel, 0, true, Some(7)).frames, 9);
        panel.query = "6*7".into();
        panel.refresh();
        assert_eq!(panel.rows[0].kind, "calculator");
        let sequence = Sequence::prepare(&mut panel, 0, true, None);
        assert!(!sequence.pin);
        assert_eq!(sequence.frames, 2);
    }
}
