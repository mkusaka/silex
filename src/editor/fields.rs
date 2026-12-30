//! Keyboard ownership of the three editable collection fields.
//! Saving always enters the same review step as the pointer action.
use eframe::egui::{
    self, Event, Id, Key, Ui,
    text::{CCursor, CCursorRange},
};

const KEY: usize = 0;
const NAME: usize = 1;
const BODY: usize = 2;
const APP: usize = 3;

pub(super) fn route(
    ui: &Ui,
    edit: bool,
    link: bool,
    creating: bool,
    first: bool,
    resume: Option<Id>,
    values: [&str; 3],
) -> ([Id; 4], bool) {
    let ids =
        ["entry-keyword", "entry-title", "entry-body", "entry-app"].map(|id| ui.id().with(id));
    if !edit {
        return (ids, false);
    }
    if first {
        // An earlier item must not be reachable through Undo.
        for (index, id) in ids.iter().take(values.len()).enumerate() {
            let end = CCursor::new(values[index].chars().count());
            let mut state = egui::text_edit::TextEditState::default();
            state.cursor.set_char_range(Some(if !link && index == NAME {
                CCursorRange::two(CCursor::new(0), end)
            } else {
                CCursorRange::one(end)
            }));
            state.store(ui.ctx(), *id);
        }
        let field = match (link, creating) {
            (false, _) => NAME,
            (true, true) => KEY,
            (true, false) => BODY,
        };
        ui.memory_mut(|m| m.request_focus(ids[field]));
    } else if let Some(id) = resume.filter(|id| ids.contains(id)) {
        // The review hides the original widgets. Restore focus without
        // resetting the previous caret, selection or undo buffer.
        ui.memory_mut(|m| m.request_focus(id));
    }
    let Some(active) = ui.memory(|m| ids.iter().position(|&id| m.has_focus(id))) else {
        return (ids, false);
    };
    if ui
        .data(|d| d.get_temp::<bool>(Id::new("silex-ime-preedit")))
        .unwrap_or(false)
    {
        return (ids, false);
    }
    let mut next = None;
    let mut save = false;
    ui.input_mut(|input| {
        if !input.focused || input.events.iter().any(|e| matches!(e, Event::Ime(_))) {
            return;
        }
        input.events.retain_mut(|event| {
            let Event::Key {
                key,
                modifiers: m,
                pressed: true,
                repeat,
                ..
            } = event
            else {
                return true;
            };
            let backwards = match key {
                Key::Enter if active == APP && !m.command => return true,
                Key::Enter if m.shift || m.alt => {
                    if !link && active == BODY {
                        // egui deliberately ignores standalone newlines in
                        // Event::Text. Let the multiline editor handle Return,
                        // including selection replacement and undo.
                        *m = egui::Modifiers::NONE;
                        return true;
                    }
                    return false;
                }
                Key::Enter => {
                    save |= !*repeat;
                    return false;
                }
                Key::S if m.command && !m.shift && !m.alt && !(m.mac_cmd && m.ctrl) => {
                    save |= !*repeat;
                    return false;
                }
                Key::Tab if !m.command && !m.alt && !m.ctrl => m.shift,
                Key::ArrowUp | Key::ArrowDown if link || active != BODY => *key == Key::ArrowUp,
                _ => return true,
            };
            let order: &[usize] = if link {
                &[KEY, NAME, BODY, APP]
            } else {
                &[NAME, KEY, BODY]
            };
            let i = order.iter().position(|&n| n == active).unwrap_or(0);
            next = Some(order[(i + if backwards { order.len() - 1 } else { 1 }) % order.len()]);
            false
        });
    });
    if let Some(field) = next {
        // egui schedules focus movement before we consume Tab. A freshly
        // focused edit does not acquire its lock until the next frame, so
        // consecutive Tabs would otherwise move twice.
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        let id = ids[field];
        if field == APP {
            ui.memory_mut(|m| m.request_focus(id));
            return (ids, save);
        }
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(
                values[field].chars().count(),
            ))));
        state.store(ui.ctx(), id);
        ui.memory_mut(|m| m.request_focus(id));
    }
    (ids, save)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Editor, Launcher};
    use egui::{Context, Modifiers};

    fn frame(ctx: &Context, editor: &mut Editor, app: &mut Launcher, events: Vec<Event>) {
        let out = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| editor.form(ui, app));
            },
        );
        assert!(out.platform_output.commands.is_empty());
    }

    fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                modifiers,
                pressed,
                repeat: false,
            })
            .into()
    }

    #[test]
    fn snippet_title_starts_selected_tab_reaches_content_and_enter_only_opens_review() {
        let ctx = Context::default();
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Editor {
            mode: "snippets".into(),
            ..Default::default()
        };
        panel.begin(Some((";old".into(), "旧名".into(), "body".into())));
        frame(&ctx, &mut panel, &mut app, vec![]);
        frame(&ctx, &mut panel, &mut app, vec![Event::Text("新名".into())]);
        assert_eq!(panel.draft.as_ref().unwrap().1, "新名");
        for _ in 0..2 {
            frame(&ctx, &mut panel, &mut app, press(Key::Tab, Modifiers::NONE));
        }
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::Enter, Modifiers::SHIFT),
        );
        assert_eq!(panel.draft.as_ref().unwrap().2, "body\n");
        assert!(panel.confirm.is_none());
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(panel.confirm, Some(false));
        assert!(panel.back() && panel.draft.is_some());
    }

    #[test]
    fn dismissing_save_review_returns_typing_to_the_previous_caret() {
        let ctx = Context::default();
        let mut app = Launcher::new(Default::default(), true);
        let mut editor = Editor {
            mode: "snippets".into(),
            ..Default::default()
        };
        editor.begin(Some((";entry".into(), "Title".into(), "abc".into())));
        frame(&ctx, &mut editor, &mut app, vec![]);
        for _ in 0..2 {
            frame(
                &ctx,
                &mut editor,
                &mut app,
                press(Key::Tab, Modifiers::NONE),
            );
        }
        frame(
            &ctx,
            &mut editor,
            &mut app,
            press(Key::ArrowLeft, Modifiers::NONE),
        );
        frame(
            &ctx,
            &mut editor,
            &mut app,
            press(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(editor.confirm, Some(false));
        for _ in 0..2 {
            frame(&ctx, &mut editor, &mut app, vec![]);
        }
        assert!(editor.back());
        frame(&ctx, &mut editor, &mut app, vec![Event::Text("港".into())]);
        assert_eq!(editor.draft.as_ref().unwrap().2, "ab港c");
        assert!(editor.confirm.is_none() && editor.review_focus.is_none());
    }

    #[test]
    fn modified_return_only_inserts_lines_in_snippet_content() {
        use egui::os::OperatingSystem;
        for os in [
            OperatingSystem::Mac,
            OperatingSystem::Windows,
            OperatingSystem::Nix,
        ] {
            let ctx = Context::default();
            ctx.set_os(os);
            let mut app = Launcher::new(Default::default(), true);
            let mut panel = Editor {
                mode: "snippets".into(),
                ..Default::default()
            };
            panel.begin(Some((";key".into(), "Title".into(), "日本語".into())));
            frame(&ctx, &mut panel, &mut app, vec![]);
            for _ in 0..2 {
                frame(
                    &ctx,
                    &mut panel,
                    &mut app,
                    press(Key::Enter, Modifiers::ALT),
                );
                frame(&ctx, &mut panel, &mut app, press(Key::Tab, Modifiers::NONE));
            }
            for modifiers in [Modifiers::ALT, Modifiers::SHIFT] {
                frame(&ctx, &mut panel, &mut app, press(Key::Enter, modifiers));
            }
            let (key, title, body) = panel.draft.as_ref().unwrap();
            assert_eq!(key, ";key");
            assert_eq!(title, "Title");
            assert_eq!(body, "日本語\n\n");
            assert!(panel.confirm.is_none());
        }
    }

    #[test]
    fn link_creation_targets_keyword_and_editing_starts_at_url_end() {
        for creating in [true, false] {
            let ctx = Context::default();
            let mut app = Launcher::new(Default::default(), true);
            let mut panel = Editor {
                mode: "quicklinks".into(),
                ..Default::default()
            };
            panel.begin((!creating).then(|| {
                (
                    "ex".into(),
                    "Example".into(),
                    "https://example.test/".into(),
                )
            }));
            frame(&ctx, &mut panel, &mut app, vec![]);
            frame(&ctx, &mut panel, &mut app, vec![Event::Text("docs".into())]);
            let entry = panel.draft.as_ref().unwrap();
            if creating {
                assert_eq!(entry.0, "docs");
            } else {
                assert_eq!(entry.2, "https://example.test/docs");
            }
            frame(
                &ctx,
                &mut panel,
                &mut app,
                press(Key::S, Modifiers::COMMAND),
            );
            assert_eq!(panel.confirm, Some(false));
        }
    }
}
