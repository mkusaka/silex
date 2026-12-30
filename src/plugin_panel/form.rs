//! The form keeps keyboard focus on editable fields across guest frames.
use super::{Color32, Message, Value, egui, field};

#[derive(Default)]
pub(super) struct Editor {
    widgets: Vec<(String, egui::Id)>,
    selected: String,
    edits: std::collections::BTreeMap<String, Edit>,
    queued_submit: Option<Vec<Value>>,
    pub(super) updating: bool,
}

struct Edit {
    kind: String,
    value: Value,
    dirty: bool,
}

fn cycle(row: &mut Value, backwards: bool) {
    let Some(options) = row["options"].as_array().filter(|items| !items.is_empty()) else {
        return;
    };
    let current = options
        .iter()
        .position(|item| item["value"] == row["value"])
        .unwrap_or(0);
    let next = if backwards {
        current + options.len() - 1
    } else {
        current + 1
    };
    row["value"] = options[next % options.len()]["value"].clone();
}

impl Editor {
    fn keys(&mut self, ui: &egui::Ui, fields: &mut [Value]) -> (Option<usize>, bool) {
        use egui::Key::*;
        if !ui.is_enabled()
            || egui::Popup::is_any_open(ui.ctx())
            || ui.data(|d| {
                d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                    .unwrap_or(false)
            })
        {
            return (None, false);
        }
        let focused = ui.memory(|m| m.focused());
        if let Some(id) = focused {
            let Some((name, _)) = self.widgets.iter().find(|(_, widget)| *widget == id) else {
                return (None, false);
            };
            self.selected.clone_from(name);
        }
        let editable: Vec<_> = fields
            .iter()
            .enumerate()
            .filter(|(_, row)| row["type"] != "secret")
            .map(|(idx, _)| idx)
            .collect();
        if editable.is_empty() {
            return (None, false);
        }
        let mut pos = editable
            .iter()
            .position(|&idx| field(&fields[idx], "id") == self.selected)
            .unwrap_or(0);
        let mut moved = focused.is_none();
        let mut submit = false;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } = event
                else {
                    return true;
                };
                if !modifiers.is_none() && *modifiers != egui::Modifiers::SHIFT {
                    return true;
                }
                let row = &mut fields[editable[pos]];
                match key {
                    Enter if modifiers.shift && row["type"] == "area" => return true,
                    Enter => submit |= !*repeat,
                    ArrowUp | ArrowDown | Tab => {
                        let reverse = *key == ArrowUp || (*key == Tab && modifiers.shift);
                        pos = (pos + if reverse { editable.len() - 1 } else { 1 }) % editable.len();
                        moved = true;
                    }
                    ArrowLeft | ArrowRight | Space if row["type"] == "drop" => {
                        cycle(row, *key == ArrowLeft)
                    }
                    _ => return true,
                }
                false
            })
        });
        let index = editable[pos];
        if moved {
            self.selected = field(&fields[index], "id").into();
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        (moved.then_some(index), submit)
    }

    // One entry per current non-secret field, bounded by the decoder's 64 fields.
    fn restore(&mut self, fields: &mut [Value]) {
        self.edits.retain(|id, edit| {
            fields
                .iter()
                .any(|row| field(row, "id") == id && field(row, "type") == edit.kind)
        });
        for row in fields {
            let kind = field(row, "type");
            if !matches!(kind, "text" | "area" | "check" | "drop") {
                continue;
            }
            let edit = self
                .edits
                .entry(field(row, "id").to_owned())
                .or_insert_with(|| {
                    let value = if kind == "drop"
                        && field(row, "value").is_empty()
                        && row["options"][0]["value"].is_string()
                    {
                        row["options"][0]["value"].clone()
                    } else {
                        row["value"].clone()
                    };
                    Edit {
                        kind: kind.into(),
                        value,
                        dirty: false,
                    }
                });
            if row["value"] != edit.value {
                row["value"] = edit.value.clone();
            }
        }
    }

    fn dispatch(&mut self, fields: &[Value], submit: bool, blocked: bool) -> Option<Message> {
        self.queued_submit = self
            .queued_submit
            .take()
            .filter(|rows| rows.as_slice() == fields);
        if submit && !fields.iter().any(|row| row["type"] == "secret") {
            self.queued_submit = Some(fields.to_vec());
        }
        if blocked {
            return None;
        }
        self.updating = false;
        for row in fields {
            if let Some(edit) = self.edits.get_mut(field(row, "id"))
                && std::mem::take(&mut edit.dirty)
            {
                self.updating = true;
                return Some(Message::Field(row.clone()));
            }
        }
        self.queued_submit.take().map(Message::Submit)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        meta: &mut Value,
        busy: bool,
    ) -> Option<Message> {
        let label = field(meta, "submit").to_owned();
        let rows = meta["fields"].as_array_mut()?;
        egui::ScrollArea::vertical()
            .id_salt("form")
            .max_height(ui.available_height() * 0.65)
            .show(ui, |ui| self.draw(ui, rows, &label, busy))
            .inner
    }

    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        fields: &mut [Value],
        label: &str,
        busy: bool,
    ) -> Option<Message> {
        self.restore(fields);
        let (focus, submit) = self.keys(ui, fields);
        self.widgets.clear();
        let mut denied = false;
        for (index, row) in fields.iter_mut().enumerate() {
            ui.push_id(field(row, "id").to_owned(), |ui| {
                ui.strong(field(row, "label"));
                let mut text = field(row, "value").to_owned();
                let response = match field(row, "type") {
                    "check" => {
                        let mut checked = row["value"].as_bool().unwrap_or(false);
                        let response = ui.checkbox(&mut checked, "Enabled");
                        if response.changed() {
                            row["value"] = Value::Bool(checked)
                        }
                        response
                    }
                    "drop" => {
                        let combo = egui::ComboBox::from_id_salt("option")
                            .selected_text(&text)
                            .show_ui(ui, |ui| {
                                for option in row["options"].as_array().into_iter().flatten() {
                                    ui.selectable_value(
                                        &mut text,
                                        field(option, "value").to_owned(),
                                        field(option, "label"),
                                    );
                                }
                            });
                        row["value"] = Value::String(text);
                        combo.response
                    }
                    "text" | "area" => {
                        let edit = if row["type"] == "area" {
                            egui::TextEdit::multiline(&mut text).desired_rows(3)
                        } else {
                            egui::TextEdit::singleline(&mut text)
                        };
                        let response =
                            ui.add(edit.char_limit(4096).hint_text(field(row, "placeholder")));
                        row["value"] = Value::String(text);
                        response
                    }
                    _ => {
                        ui.weak("Secret fields are unavailable in offline previews.");
                        denied = true;
                        return;
                    }
                };
                self.widgets.push((field(row, "id").into(), response.id));
                if focus == Some(index) {
                    response.request_focus();
                }
                if response.gained_focus() || focus == Some(index) {
                    response.scroll_to_me(None);
                    self.selected = field(row, "id").into();
                }
                if !field(row, "error").is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, field(row, "error"));
                }
                if let Some(edit) = self.edits.get_mut(field(row, "id"))
                    && edit.value != row["value"]
                {
                    edit.value = row["value"].clone();
                    edit.dirty = true;
                }
            });
        }
        let submit = !denied
            && (ui
                .button(if label.is_empty() { "Submit" } else { label })
                .clicked()
                || submit);
        let composing = ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        });
        self.dispatch(fields, submit && !composing, busy || composing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};
    use serde_json::json;

    fn frame(
        ctx: &egui::Context,
        editor: &mut Editor,
        fields: &mut [Value],
        key: Option<Key>,
        modifiers: Modifiers,
    ) -> Option<Message> {
        let mut input = egui::RawInput::default();
        if let Some(key) = key {
            for pressed in [true, false] {
                input.events.push(egui::Event::Key {
                    key,
                    modifiers,
                    pressed,
                    physical_key: None,
                    repeat: false,
                });
            }
        }
        let mut result = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                result = editor.draw(ui, fields, "", false);
            });
        });
        result
    }

    #[test]
    fn focus_wraps_and_dropdown_keys_change_the_submitted_value() {
        let mut editor = Editor::default();
        let ctx = egui::Context::default();
        let mut fields = vec![
            json!({"type":"text","id":"a","value":"text"}),
            json!({"type":"drop","id":"b","value":"x",
            "options":[{"label":"One","value":"x"},{"label":"Two","value":"y"}]}),
        ];
        for (key, mods, selected) in [
            (None, Modifiers::NONE, "a"),
            (Some(Key::Tab), Modifiers::SHIFT, "b"),
            (Some(Key::ArrowDown), Modifiers::NONE, "a"),
            (Some(Key::ArrowUp), Modifiers::NONE, "b"),
            (Some(Key::ArrowLeft), Modifiers::NONE, "b"),
        ] {
            let _ = frame(&ctx, &mut editor, &mut fields, key, mods);
            assert_eq!(editor.selected, selected);
        }
        assert_eq!(fields[1]["value"], "y");
        assert!(
            matches!(frame(&ctx,&mut editor,&mut fields,Some(Key::Enter),Modifiers::NONE),Some(Message::Submit(rows)) if rows==fields)
        );
    }

    #[test]
    fn multiline_shift_return_inserts_a_newline_and_secret_blocks_submit() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        let mut fields = vec![json!({"type":"area","id":"body","value":""})];
        let _ = frame(&ctx, &mut editor, &mut fields, None, Modifiers::NONE);
        assert!(!matches!(
            frame(
                &ctx,
                &mut editor,
                &mut fields,
                Some(Key::Enter),
                Modifiers::SHIFT
            ),
            Some(Message::Submit(_))
        ));
        assert_eq!(fields[0]["value"], "\n");
        fields.push(json!({"type":"secret","id":"unavailable"}));
        assert!(
            frame(
                &ctx,
                &mut editor,
                &mut fields,
                Some(Key::Enter),
                Modifiers::NONE
            )
            .is_none()
        );
    }

    #[test]
    fn busy_field_changes_coalesce_and_precede_submission() {
        let mut editor = Editor::default();
        let mut fields = vec![
            json!({"type":"text","id":"a","value":""}),
            json!({"type":"drop","id":"b","value":"",
            "options":[{"label":"One","value":"x"}]}),
        ];
        editor.restore(&mut fields);
        assert_eq!(fields[1]["value"], "x");
        for text in ["a", "ab", "abc"] {
            let edit = editor.edits.get_mut("a").unwrap();
            edit.value = text.into();
            edit.dirty = true;
            editor.restore(&mut fields);
            assert!(editor.dispatch(&fields, false, true).is_none());
        }
        assert!(
            matches!(editor.dispatch(&fields,true,false),Some(Message::Field(row)) if row["value"]=="abc")
        );
        fields[0]["value"] = "guest default".into();
        editor.restore(&mut fields);
        assert!(
            matches!(editor.dispatch(&fields,false,false),Some(Message::Submit(rows)) if rows[0]["value"]=="abc")
        );
        assert!(editor.dispatch(&fields, false, false).is_none());
    }

    #[test]
    fn queued_submit_and_edits_never_cross_into_secret_fields() {
        let mut editor = Editor::default();
        let mut fields = vec![json!({"type":"text","id":"a","value":"sample"})];
        editor.restore(&mut fields);
        editor.edits.get_mut("a").unwrap().dirty = true;
        assert!(editor.dispatch(&fields, true, true).is_none());
        fields[0] = json!({"type":"secret","id":"a","value":null});
        editor.restore(&mut fields);
        assert!(editor.edits.is_empty());
        assert!(fields[0]["value"].is_null());
        assert!(editor.dispatch(&fields, false, false).is_none());
    }
}
