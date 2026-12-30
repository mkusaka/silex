//! The Linux reference posts the favorite chord before opening the menu,
//! then ticks at 120 Hz. A baseline frame gives the moving rows their origins.
use super::{Panel, egui};

pub(super) struct Sequence {
    pub frames: usize,
    pin: bool,
    menu: bool,
}

impl Sequence {
    pub fn prepare(panel: &mut Panel, pin: bool, ticks: Option<usize>) -> Self {
        panel.motion.headless = true;
        // Do not override inspection, proof cards or restored session overlays.
        let pin = pin
            && panel.app.demo
            && panel.favorite_action()
            && !panel.app.options.contains_key("_card")
            && !panel.app.options.contains_key("_dev_view");
        let menu = pin && panel.actions;
        let frames = if pin {
            panel.actions = false;
            2 + usize::from(menu) + ticks.unwrap_or(16)
        } else {
            ticks.unwrap_or(2).max(2)
        };
        Self { frames, pin, menu }
    }

    pub fn advance(&self, frame: usize, panel: &mut Panel, input: &mut egui::RawInput) {
        if self.pin && frame == 1 {
            input
                .events
                .extend([true, false].map(|pressed| egui::Event::Key {
                    key: egui::Key::P,
                    physical_key: None,
                    modifiers: egui::Modifiers::COMMAND,
                    pressed,
                    repeat: false,
                }));
        }
        if self.menu && frame == 2 {
            panel.actions = true;
        }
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
                panel.selected = selection;
                panel.actions = menu;
                if menu {
                    panel.actions_query = "Unpin".into();
                }
                let key = panel.rows[selection].key.clone();
                let before = panel.app.profile.pins().to_vec();
                let sequence = Sequence::prepare(&mut panel, true, None);
                assert_eq!(sequence.frames, if menu { 19 } else { 18 });
                let ctx = egui::Context::default();
                for frame in 0..4 {
                    let mut input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(750., 460.),
                        )),
                        time: Some(frame as f64 / 120.),
                        ..Default::default()
                    };
                    sequence.advance(frame, &mut panel, &mut input);
                    let output = ctx.run(input, |ctx| panel.draw(ctx));
                    assert_eq!(panel.actions, menu && frame >= 2);
                    if menu && frame == 2 {
                        assert!(output.shapes.iter().any(|shape| matches!(
                            &shape.shape,
                            egui::Shape::Text(text) if text.galley.text() == "Unpin Favorite"
                        )));
                    }
                    assert_eq!(panel.rows[panel.selected].key, key);
                    if frame == 0 {
                        assert_eq!(panel.app.profile.pins(), before);
                    } else if selection == 0 {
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
    fn static_scenes_stay_fast_and_calculated_answers_are_not_pinned() {
        let mut panel = Panel::new(Launcher::demo_catalog(Default::default(), true));
        assert_eq!(Sequence::prepare(&mut panel, false, None).frames, 2);
        assert_eq!(Sequence::prepare(&mut panel, true, Some(0)).frames, 2);
        assert_eq!(Sequence::prepare(&mut panel, true, Some(7)).frames, 9);
        panel.query = "6*7".into();
        panel.refresh();
        assert_eq!(panel.rows[0].kind, "calculator");
        let sequence = Sequence::prepare(&mut panel, true, None);
        assert!(!sequence.pin);
        assert_eq!(sequence.frames, 2);
    }
}
