//! The form keeps keyboard focus on editable fields across guest frames.
use super::{Color32, Message, Value, egui, field};

#[derive(Default)]
pub(super) struct Editor {
    widgets: Vec<(String, egui::Id)>,
    selected: String,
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

    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        fields: &mut [Value],
        label: &str,
    ) -> Option<Message> {
        let (focus, submit) = self.keys(ui, fields);
        self.widgets.clear();
        let mut next = None;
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
                if ui.small_button("Apply field").clicked() {
                    next = Some(Message::Field(row.clone()))
                }
            });
        }
        if !denied
            && (ui
                .button(if label.is_empty() { "Submit" } else { label })
                .clicked()
                || submit)
        {
            next = Some(Message::Submit(fields.to_vec()))
        }
        next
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
                result = editor.draw(ui, fields, "");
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
}
