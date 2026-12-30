//! egui's TextEdit writes Preedit into the backing String and may leave
//! it there on Disabled. Keep marked text outside drafts until Commit.
use eframe::egui::{self, Context, Event, Id, ImeEvent, Response, Ui};

#[derive(Clone, Default)]
enum Composition {
    #[default]
    Idle,
    Marked {
        owner: Option<Id>,
        text: String,
    },
    Abandoned,
}

fn key() -> Id {
    Id::new("silex-marked-text")
}

pub(crate) fn cancel(ctx: &Context) {
    ctx.data_mut(|data| {
        if let Some(Composition::Marked { .. }) = data.get_temp::<Composition>(key()) {
            data.insert_temp(key(), Composition::Abandoned);
        }
        data.remove::<bool>(Id::new("silex-ime-preedit"));
    });
}

pub(super) fn prepare(ctx: &Context, active: bool) -> bool {
    let mut composition = ctx
        .data_mut(|d| d.remove_temp::<Composition>(key()))
        .unwrap_or_default();
    let visible = super::visibility(ctx) != Some(false);
    let focused = ctx.memory(|m| m.focused());
    if matches!(composition, Composition::Marked { owner: Some(id), .. } if Some(id) != focused) {
        composition = Composition::Abandoned;
    }
    // A result row can have assistive focus. Let the normal typing
    // path move focus to search before binding to a specific editor.
    let owner = focused.filter(|id| {
        ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::Ime(ImeEvent::Preedit(_))))
        }) && egui::TextEdit::load_state(ctx, *id).is_some()
    });
    let next = ctx.input_mut(|input| {
        let active = super::filter(&mut input.events, active);
        if !visible || !input.focused || input.events.contains(&Event::WindowFocused(false)) {
            if matches!(composition, Composition::Marked { .. }) {
                composition = Composition::Abandoned;
            }
            input.events.retain(|e| !matches!(e, Event::Ime(_)));
            return false;
        }
        if input.events.iter().any(|e| matches!(e, Event::Ime(_))) {
            composition.route(&mut input.events, owner);
        }
        active && !matches!(composition, Composition::Abandoned)
    });
    if !matches!(composition, Composition::Idle) {
        ctx.data_mut(|d| d.insert_temp(key(), composition));
    }
    next
}

impl Composition {
    fn route(&mut self, events: &mut Vec<Event>, owner: Option<Id>) {
        for event in std::mem::take(events) {
            let Event::Ime(ime) = event else {
                events.push(event);
                continue;
            };
            match ime {
                ImeEvent::Preedit(text) => {
                    // Empty Preedit can precede Commit in the same batch.
                    if !text.is_empty() {
                        *self = Self::Marked { owner, text };
                    } else if !matches!(self, Self::Abandoned) {
                        *self = Self::Idle;
                    }
                    // Keep the IME event visible to shortcut/focus routing
                    // without letting TextEdit replace the selected span.
                    events.push(Event::Ime(ImeEvent::Disabled));
                }
                ImeEvent::Commit(text) => {
                    if !matches!(self, Self::Abandoned)
                        && !matches!(text.as_str(), "" | "\n" | "\r")
                    {
                        // Capture the current selection even on backends
                        // which send Commit without a preceding Enabled.
                        events.push(Event::Ime(ImeEvent::Enabled));
                        events.push(Event::Ime(ImeEvent::Commit(text)));
                    }
                    *self = Self::Idle;
                }
                ImeEvent::Enabled | ImeEvent::Disabled => {
                    *self = Self::Idle;
                }
            }
        }
    }
}

/// Underline the translator's current candidate at the editor caret.
/// The preview never changes the draft, selection, undo stack or result.
pub(crate) fn paint_preedit(ui: &Ui, response: &Response) {
    if !response.has_focus() || !response.enabled() {
        return;
    }
    let Some(Composition::Marked { owner, text }) =
        ui.ctx().data(|d| d.get_temp::<Composition>(key()))
    else {
        return;
    };
    if text.is_empty() || owner.is_some_and(|id| id != response.id) {
        return;
    }
    let Some(ime) = ui.ctx().output(|o| o.ime) else {
        return;
    };
    let caret = ui
        .ctx()
        .layer_transform_from_global(ui.layer_id())
        .unwrap_or_default()
        * ime.cursor_rect;
    let painter = ui.painter().with_clip_rect(response.rect);
    let preview = text
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect::<String>();
    let color = ui.visuals().text_color();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = painter.layout_no_wrap(preview, font, color);
    let x = caret
        .left()
        .min(response.rect.right() - galley.size().x)
        .max(response.rect.left());
    let rect = egui::Rect::from_min_size(egui::pos2(x, caret.top()), galley.size());
    painter.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
    painter.galley(rect.min, galley, color);
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], (1., color));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::text::{CCursor, CCursorRange};

    struct Editor {
        ctx: Context,
        field: Id,
        text: String,
    }

    impl Editor {
        fn selected() -> Self {
            let mut editor = Self {
                ctx: Context::default(),
                field: Id::new("source"),
                text: "a文b".into(),
            };
            editor.frame(vec![]);
            let mut state = egui::TextEdit::load_state(&editor.ctx, editor.field).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(1), CCursor::new(2))));
            state.store(&editor.ctx, editor.field);
            editor
        }

        fn frame(&mut self, events: Vec<Event>) -> bool {
            let mut raw = egui::RawInput {
                events,
                ..Default::default()
            };
            super::super::guard_raw_ime(&self.ctx, &mut raw);
            let mut changed = false;
            let _ = self.ctx.run(raw, |ctx| {
                super::super::guard_ime(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.add(egui::TextEdit::multiline(&mut self.text).id(self.field));
                    response.request_focus();
                    paint_preedit(ui, &response);
                    changed |= response.changed();
                });
            });
            changed
        }

        fn begin(&mut self) {
            assert!(!self.frame(vec![
                Event::Ime(ImeEvent::Enabled),
                Event::Ime(ImeEvent::Preedit("にほん".into()))
            ]));
            assert!(!self.frame(vec![]));
            assert_eq!(self.text, "a文b");
        }
    }

    #[test]
    fn only_committed_text_replaces_selection_once() {
        let mut editor = Editor::selected();
        editor.begin();
        assert!(editor.frame(vec![
            Event::Ime(ImeEvent::Preedit(String::new())),
            Event::Ime(ImeEvent::Commit("日本".into())),
            Event::Ime(ImeEvent::Disabled),
        ]));
        assert!(!editor.frame(vec![]));
        assert_eq!(editor.text, "a日本b");
    }

    #[test]
    fn cancellation_preserves_selected_text_and_range() {
        for end in [
            ImeEvent::Disabled,
            ImeEvent::Preedit(String::new()),
            ImeEvent::Commit(String::new()),
        ] {
            let mut editor = Editor::selected();
            editor.begin();
            assert!(!editor.frame(vec![Event::Ime(end)]));
            assert_eq!(editor.text, "a文b");
            assert!(editor.frame(vec![Event::Text("x".into())]));
            assert_eq!(editor.text, "axb");
        }
    }

    #[test]
    fn late_commit_after_blur_hide_or_focus_transfer_is_ignored() {
        for action in ["blur", "hide", "navigation", "transfer"] {
            let mut editor = Editor::selected();
            editor.begin();
            match action {
                "blur" => assert!(!editor.frame(vec![Event::WindowFocused(false)])),
                "navigation" => super::super::cancel_composition(&editor.ctx),
                "hide" => {
                    super::super::remember_visibility(&editor.ctx, false);
                    super::super::remember_visibility(&editor.ctx, true);
                }
                _ => {
                    editor.field = Id::new("another");
                    editor.ctx.memory_mut(|m| m.request_focus(editor.field));
                }
            }
            assert!(!editor.frame(vec![Event::Ime(ImeEvent::Commit("stale".into()))]));
            assert_eq!(editor.text, "a文b");
            assert!(editor.frame(vec![Event::Ime(ImeEvent::Commit("新".into()))]));
            assert!(editor.text.contains('新'));
        }
    }
}
