//! Reuse the selected row's action without running a handler until confirmed.
use super::{Action, Choice, Panel, Picker, egui};

pub(super) fn selected_text(ctx: &egui::Context) -> bool {
    ctx.memory(|memory| memory.focused())
        .and_then(|id| egui::TextEdit::load_state(ctx, id))
        .and_then(|state| state.cursor.char_range())
        .is_some_and(|range| !range.is_empty())
}

fn shortcut(event: &egui::Event, current: egui::Modifiers) -> Option<Choice> {
    use egui::Key;
    let (key, m) = match event {
        // egui-winit translates command+C before the launcher sees key events.
        egui::Event::Copy => (Key::C, current),
        egui::Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            ..
        } => (*key, *modifiers),
        _ => return None,
    };
    if !m.command || m.alt || (m.ctrl && m.mac_cmd) {
        return None;
    }
    match (key, m.shift) {
        (Key::O, false) => Some(Choice::OpenIn),
        (Key::Y, false) => Some(Choice::Preview),
        (Key::C, true) => Some(Choice::Path),
        _ => None,
    }
}

impl Panel {
    pub(in crate::desktop) fn file_chord(&mut self, ctx: &egui::Context) -> bool {
        if self.inspection.is_some()
            || self.widget_focused()
            || self.root_plugins.focused()
            || !matches!(self.app.mode.as_str(), "root" | "file" | "app")
        {
            return false;
        }
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let Action::Open(path) = &row.action else {
            return false;
        };
        if !matches!(row.kind, "file" | "app") || silex::platform::packaged_app(path) {
            return false;
        }
        let Some(choice) = ctx.input(|input| {
            if input.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_)
                )
            }) {
                return None;
            }
            input
                .events
                .iter()
                .find_map(|event| shortcut(event, input.modifiers))
        }) else {
            return false;
        };
        if selected_text(ctx)
            || (choice == Choice::OpenIn
                && (row.kind != "file"
                    || !(self.app.demo || cfg!(any(windows, target_os = "macos")))))
        {
            return false;
        }
        ctx.input_mut(|input| {
            let current = input.modifiers;
            input.events.retain(|e| shortcut(e, current).is_none());
        });
        self.actions = false;
        self.apply_file_choice(ctx, choice);
        ctx.request_repaint();
        true
    }

    pub(super) fn apply_file_choice(&mut self, ctx: &egui::Context, choice: Choice) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let Action::Open(path) = &row.action else {
            return;
        };
        match choice {
            Choice::OpenIn => {
                self.open_with = Some(Picker::new(ctx, path.clone(), self.app.demo));
                ctx.request_repaint();
            }
            Choice::Preview => {
                self.inspection = Some(vec![
                    ("Name".into(), row.title.clone()),
                    ("Path".into(), path.clone()),
                ])
            }
            Choice::Path => ctx.copy_text(path.clone()),
            _ => unreachable!("file action"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Key, Modifiers};

    fn file() -> Panel {
        let mut p = Panel::new(silex::Launcher::demo_catalog(Default::default(), true));
        p.rows = vec![silex::Row {
            title: "Example".into(),
            key: "file:demo/preview".into(),
            kind: "file",
            detail: String::new(),
            action: Action::Open("demo/preview".into()),
        }];
        p.selected = 0;
        p
    }

    fn press(key: Key, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::COMMAND,
        }
    }

    #[test]
    fn demo_file_bindings_use_the_same_picker_and_preview_with_or_without_actions() {
        for menu in [false, true] {
            for key in [Key::O, Key::Y] {
                let ctx = Context::default();
                let mut p = file();
                p.actions = menu;
                let _ = ctx.run(
                    egui::RawInput {
                        events: vec![press(key, false)],
                        ..Default::default()
                    },
                    |ctx| {
                        assert!(p.file_chord(ctx));
                        assert!(!p.actions);
                        assert_eq!(p.open_with.is_some(), key == Key::O);
                        assert_eq!(p.inspection.is_some(), key == Key::Y);
                    },
                );
            }
        }
    }

    #[test]
    fn an_edit_selection_retains_the_translated_copy_event() {
        let mut panel = file();
        let output = Context::default().run(
            egui::RawInput {
                modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
                events: vec![Event::Copy],
                ..Default::default()
            },
            |ctx| {
                let id = egui::Id::new("file-shortcut-selected-text");
                let mut state = egui::text_edit::TextEditState::default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(3),
                    )));
                state.store(ctx, id);
                ctx.memory_mut(|m| m.request_focus(id));
                assert!(!panel.file_chord(ctx));
                assert!(ctx.input(|input| input.events.iter().any(|e| matches!(e, Event::Copy))));
            },
        );
        assert!(
            !output
                .platform_output
                .commands
                .iter()
                .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
        );
    }

    #[test]
    fn shifted_copy_is_distinct_from_plain_copy_paste_and_repeated_presses() {
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(shortcut(&Event::Copy, Modifiers::COMMAND), None);
        assert_eq!(shortcut(&press(Key::O, true), Modifiers::COMMAND), None);
        assert_eq!(shortcut(&Event::Paste("fixture".into()), shifted), None);
        let mut panel = file();
        let output = Context::default().run(
            egui::RawInput {
                modifiers: shifted,
                events: vec![Event::Copy],
                ..Default::default()
            },
            |ctx| {
                assert!(panel.file_chord(ctx));
            },
        );
        assert!(output.platform_output.commands.iter().any(
            |command| matches!(command,egui::OutputCommand::CopyText(text) if text=="demo/preview")
        ));
    }
}
