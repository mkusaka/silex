//! Keep the search field editable while a single guest request is in flight.
use super::{Message, Value, egui, field};

pub(super) fn guest(view: &Value) -> bool {
    matches!(field(view, "view"), "list" | "grid") && view["metadata"]["filter"] != "host"
}

#[derive(Default)]
pub(super) struct Pending(bool);

impl Pending {
    pub(super) fn mark(&mut self) {
        self.0 = true;
    }

    pub(super) fn editor(
        &mut self,
        ui: &mut egui::Ui,
        id: egui::Id,
        text: &mut String,
        meta: &Value,
        busy: bool,
    ) -> Option<Message> {
        let changed = ui
            .add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .char_limit(4096)
                    .hint_text(field(meta, "placeholder")),
            )
            .changed();
        self.0 |= changed;
        let composing = ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        });
        if !busy && !composing && std::mem::take(&mut self.0) {
            Some(Message::Query(text.clone()))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_guest_lists_and_grids_receive_automatic_queries() {
        for (kind, mode, auto) in [
            ("grid", "guest", true),
            ("list", "guest", true),
            ("list", "host", false),
            ("grid", "host", false),
            ("inline", "guest", false),
            ("detail", "guest", false),
        ] {
            assert_eq!(
                guest(&serde_json::json!({"view":kind,"metadata":{"filter":mode}})),
                auto
            );
        }
    }

    #[test]
    fn edits_coalesce_until_the_guest_is_ready_and_composition_finishes() {
        let ctx = egui::Context::default();
        let mut pending = Pending::default();
        let mut text = String::new();
        let mut requests = Vec::new();
        for (edit, busy, composing) in [
            ("a", false, false),
            ("b", true, false),
            ("c", true, false),
            ("", false, true),
            ("", false, false),
            ("", false, false),
        ] {
            let mut input = egui::RawInput::default();
            if !edit.is_empty() {
                input.events.push(egui::Event::Text(edit.into()));
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let id = ui.make_persistent_id("query");
                    ui.memory_mut(|m| m.request_focus(id));
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), composing));
                    if let Some(Message::Query(value)) =
                        pending.editor(ui, id, &mut text, &Value::Null, busy)
                    {
                        requests.push(value);
                    }
                });
            });
        }
        assert_eq!(requests, ["a", "abc"]);
    }
}
