//! Linux headless input is sampled at 120 Hz. Lay out the original list once
//! before navigating so moving rows have origins and editors can take focus.
use super::{Panel, egui};

pub(super) struct Sequence {
    pub frames: usize,
    query: Vec<char>,
    downs: usize,
    pin: bool,
    menu: bool,
    filter: Vec<char>,
}

fn can_pin(panel: &Panel) -> bool {
    matches!(panel.app.mode.as_str(), "clipboard" | "emoji") || panel.favorite_action()
}

impl Sequence {
    pub fn prepare(
        panel: &mut Panel,
        downs: usize,
        pin: bool,
        ticks: Option<usize>,
        type_root_query: bool,
    ) -> Self {
        panel.motion.headless = true;
        // Restored scenes and proof cards already have their own selection and overlays.
        let replay = panel.app.demo
            && !panel.app.options.contains_key("_card")
            && !panel.app.options.contains_key("_dev_view")
            && panel.inspection.is_none();
        // A demo event starts with sample text. Replace the sample rather than
        // appending to it when the screenshot command supplies a draft.
        if panel.app.demo
            && panel.app.mode == "create-event"
            && !panel.app.options.contains_key("_dev_view")
            && !panel.app.options.contains_key("_event_query")
            && !panel.query.trim().is_empty()
        {
            panel.app.options.insert(
                "_event_query".into(),
                crate::startup::capture_text(std::mem::take(&mut panel.query)).into(),
            );
        }
        // These modes own an editor separate from the launcher's search bar.
        // Give it one layout pass to acquire focus before posting text.
        let own_editor = matches!(
            panel.app.mode.as_str(),
            "clipboard"
                | "dictionary"
                | "emoji"
                | "history"
                | "timers"
                | "translate"
                | "contacts"
                | "schedule"
                | "ai"
                | "weather"
                | "widgets"
                | "storage"
                | "plugin"
        ) || (panel.app.mode == "settings"
            && !panel.app.options.contains_key("_settings_page"))
            || panel
                .app
                .options
                .get("_overlay")
                .is_some_and(|key| key == "audio" || key == "bluetooth");
        let type_query = own_editor
            || (type_root_query
                && panel.app.mode == "root"
                && !panel.app.options.contains_key("_overlay"));
        let query: Vec<char> = if replay && type_query && !panel.query.is_empty() {
            let query = crate::startup::capture_text(std::mem::take(&mut panel.query));
            let actions = panel.actions;
            panel.refresh();
            panel.actions = actions;
            query.chars().collect()
        } else {
            Vec::new()
        };
        let downs = if replay { downs.min(720) } else { 0 };
        // A Down may move from an answer to a pinnable result. Recheck at dispatch.
        let pin = replay && pin && (!query.is_empty() || downs > 0 || can_pin(panel));
        let menu = replay && panel.actions;
        let filter: Vec<char> = if menu {
            panel.actions = false;
            crate::startup::capture_text(std::mem::take(&mut panel.actions_query))
                .chars()
                .collect()
        } else {
            Vec::new()
        };
        let steps = query.len() + downs + usize::from(pin) + usize::from(menu) + filter.len();
        let frames = if steps > 0 {
            1 + steps + ticks.unwrap_or(16).min(720)
        } else {
            ticks.unwrap_or(2).clamp(2, 720)
        };
        Self {
            frames,
            query,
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
        if frame > 0 && frame <= self.query.len() {
            input.modifiers = egui::Modifiers::NONE;
            input
                .events
                .push(egui::Event::Text(self.query[frame - 1].to_string()));
            return input;
        }
        let after_query = self.query.len() + 1;
        let after_downs = after_query + self.downs;
        let after_pin = after_downs + usize::from(self.pin);
        let key = if (after_query..after_downs).contains(&frame) {
            Some((egui::Key::ArrowDown, egui::Modifiers::NONE))
        } else if self.pin && frame == after_downs && can_pin(panel) {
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
        } else if (panel.actions
            || panel.native.camera_actions_open()
            || panel.native.device_actions_open()
            || (panel.app.mode == "dictionary" && panel.services.dictionary_actions_open()))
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
                let sequence = Sequence::prepare(&mut panel, selection, true, Some(0), false);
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
    fn clipboard_and_emoji_route_their_own_pin_shortcut() {
        for mode in ["clipboard", "emoji"] {
            let mut app = Launcher::demo_catalog(Default::default(), true);
            app.set_mode(mode).unwrap();
            let mut panel = Panel::new(app);
            let sequence = Sequence::prepare(&mut panel, 0, true, Some(0), false);
            assert_eq!(sequence.frames, 2);
            let input = sequence.input(1, &panel, false);
            assert_eq!(input.modifiers, egui::Modifiers::COMMAND);
            assert!(matches!(
                input.events.first(),
                Some(egui::Event::Key {
                    key: egui::Key::P,
                    pressed: true,
                    ..
                })
            ));
        }
    }

    #[test]
    fn service_filters_receive_capture_text_without_writing_the_root_query() {
        for mode in ["weather", "settings", "storage", "plugin"] {
            let mut app = Launcher::demo_catalog(Default::default(), true);
            app.set_mode(mode).unwrap();
            let mut panel = Panel::new(app);
            panel.query = "toK".into();
            let sequence = Sequence::prepare(&mut panel, 0, false, Some(1), false);
            assert_eq!(sequence.frames, 5, "{mode}");
            let ctx = egui::Context::default();
            for frame in 0..sequence.frames {
                let input = sequence.input(frame, &panel, false);
                let output = ctx.run(input, |ctx| panel.draw(ctx));
                if frame + 1 == sequence.frames {
                    assert!(
                        output.shapes.iter().any(|shape| matches!(
                            &shape.shape,
                            egui::Shape::Text(text) if text.galley.text() == "toK"
                        )),
                        "{mode} filter was not painted"
                    );
                }
            }
            assert!(panel.query.is_empty());
        }
    }

    #[test]
    fn device_overlays_type_into_the_action_filter_after_the_device_query() {
        for (mode, filter, expected) in [
            ("audio", "volume up", "Volume Up   +5%"),
            ("bluetooth", "settings", "Open Bluetooth Settings"),
        ] {
            let mut app = Launcher::demo_catalog(Default::default(), true);
            app.options.insert("_overlay".into(), mode.into());
            let mut panel = Panel::new(app);
            panel.query = "air".into();
            panel.actions = true;
            panel.actions_query = filter.into();
            let sequence = Sequence::prepare(&mut panel, 0, false, Some(0), false);
            let ctx = egui::Context::default();
            for frame in 0..sequence.frames {
                let output = ctx.run(sequence.input(frame, &panel, false), |ctx| panel.draw(ctx));
                if frame + 1 == sequence.frames {
                    assert!(panel.native.device_actions_open());
                    let visible = |label: &str| {
                        output.shapes.iter().any(|shape| {
                            matches!(
                        &shape.shape,egui::Shape::Text(text) if text.galley.text()==label)
                        })
                    };
                    assert!(visible(expected), "{mode}");
                    assert!(!visible("Refresh Devices"));
                    assert!(panel.query.is_empty());
                }
            }
        }
    }

    #[test]
    fn camera_action_filter_targets_the_simulated_scan() {
        let mut app = Launcher::demo_catalog(Default::default(), true);
        app.options.insert("_overlay".into(), "camera".into());
        app.options.insert(
            "_scan".into(),
            "QR\thttps://example.org/Fixture\t.25\t.1\t.5\t.8".into(),
        );
        let mut panel = Panel::new(app);
        panel.actions = true;
        panel.actions_query = "scanned".into();
        let sequence = Sequence::prepare(&mut panel, 0, false, Some(0), false);
        let ctx = egui::Context::default();
        for frame in 0..sequence.frames {
            let output = ctx.run(sequence.input(frame, &panel, false), |ctx| panel.draw(ctx));
            if frame + 1 == sequence.frames {
                assert!(panel.native.camera_actions_open());
                let visible = |label: &str| {
                    output.shapes.iter().any(|shape| {
                        matches!(
                            &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
                        )
                    })
                };
                assert!(visible("Open Scanned URL") && visible("Copy Scanned URL"));
                assert!(!visible("Copy Photo"));
                assert!(panel.query.is_empty());
            }
        }
    }

    #[test]
    fn dictionary_filter_reaches_the_popup_without_replacing_the_sample() {
        let mut app = Launcher::demo_catalog(Default::default(), true);
        app.set_mode("dictionary").unwrap();
        let mut panel = Panel::new(app);
        panel.actions = true;
        panel.actions_query = "headword".into();
        let sequence = Sequence::prepare(&mut panel, 0, false, Some(0), false);
        let ctx = egui::Context::default();
        for frame in 0..sequence.frames {
            let input = sequence.input(frame, &panel, false);
            let output = ctx.run(input, |ctx| panel.draw(ctx));
            if frame + 1 == sequence.frames {
                assert!(panel.services.dictionary_actions_open());
                let visible = |label: &str| {
                    output.shapes.iter().any(|shape| {
                        matches!(
                            &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
                        )
                    })
                };
                assert!(visible("Copy Headword"));
                assert!(!visible("Copy Definition"));
                assert!(visible("ephemeral"));
            }
        }
    }

    #[test]
    fn event_drafts_replace_the_sample_and_preserve_explicit_card_prefills() {
        let mut app = Launcher::demo_catalog(Default::default(), true);
        app.set_mode("create-event").unwrap();
        let mut panel = Panel::new(app);
        for text in ["Lunch tomorrow 1pm", "Ignored second draft"] {
            panel.query = text.into();
            let sequence = Sequence::prepare(&mut panel, 0, false, None, false);
            assert_eq!(sequence.frames, 2);
            assert_eq!(panel.app.options["_event_query"], "Lunch tomorrow 1pm");
        }
    }

    #[test]
    fn primary_text_reaches_the_focused_editor_before_navigation() {
        for mode in ["root", "clipboard"] {
            let mut app = Launcher::demo_catalog(Default::default(), true);
            app.set_mode(mode).unwrap();
            let mut panel = Panel::new(app);
            panel.query = "aé".into();
            panel.refresh();
            let sequence = Sequence::prepare(&mut panel, 1, false, Some(0), true);
            assert_eq!(sequence.frames, 4);
            let ctx = egui::Context::default();
            for (frame, expected) in ["", "a", "aé", "aé"].into_iter().enumerate() {
                let input = sequence.input(frame, &panel, true);
                let _ = ctx.run(input, |ctx| panel.draw(ctx));
                if mode == "clipboard" {
                    let mut snapshot = silex::dev_session::Snapshot::default();
                    panel.deck.snapshot(&mut snapshot);
                    assert_eq!(snapshot.query, expected);
                    assert!(panel.query.is_empty());
                } else {
                    assert_eq!(panel.query, expected);
                }
            }
        }
    }

    #[test]
    fn filter_replays_unicode_scalars_without_command_modifiers() {
        let mut panel = Panel::new(Launcher::demo_catalog(Default::default(), true));
        panel.actions = true;
        panel.actions_query = "é🦀".into();
        let sequence = Sequence::prepare(&mut panel, 0, false, None, false);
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
            let sequence = Sequence::prepare(
                &mut panel,
                12,
                false,
                if reduced { Some(2) } else { None },
                false,
            );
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
        assert_eq!(
            Sequence::prepare(&mut panel, 0, false, None, false).frames,
            2
        );
        assert_eq!(
            Sequence::prepare(&mut panel, 0, true, Some(0), false).frames,
            2
        );
        assert_eq!(
            Sequence::prepare(&mut panel, 0, true, Some(7), false).frames,
            9
        );
        panel.query = "6*7".into();
        panel.refresh();
        assert_eq!(panel.rows[0].kind, "calculator");
        let sequence = Sequence::prepare(&mut panel, 0, true, None, false);
        assert!(!sequence.pin);
        assert_eq!(sequence.frames, 2);
    }
}
