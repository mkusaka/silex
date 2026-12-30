//! Build a fresh action list from the active view. No stale guest messages are cached.
use super::{Message, Value, egui, field, matches, navigation};

#[derive(Default)]
pub(super) struct Menu {
    query: String,
    selected: usize,
}
pub(super) enum Choice {
    Run(String, Message),
    Reload,
    Reset,
    Close,
}

struct Entry {
    title: String,
    shortcut: String,
    choice: Choice,
    divider: bool,
}

fn entries(view: &Value, selected: &str, search: &str) -> Vec<Entry> {
    let meta = &view["metadata"];
    let mut entries = Vec::new();
    let row = view["items"].as_array().into_iter().flatten().find(|item| {
        !selected.is_empty()
            && field(item, "id") == selected
            && (meta["filter"] != "host" || matches(item, search))
    });
    for (owner, target) in row
        .map(|item| (item, selected))
        .into_iter()
        .chain([(meta, "")])
    {
        let mut divider = !entries.is_empty();
        for action in owner["actions"].as_array().into_iter().flatten() {
            let id = field(action, "id");
            if id.is_empty() {
                continue;
            }
            let title = field(action, "title");
            let (prompt, msg) = navigation::request(action, target);
            entries.push(Entry {
                title: if title.is_empty() { id } else { title }.into(),
                shortcut: field(action, "shortcut").into(),
                choice: Choice::Run(prompt, msg),
                divider: std::mem::take(&mut divider),
            });
        }
    }
    entries.push(Entry {
        title: "Reload Plugin".into(),
        shortcut: String::new(),
        choice: Choice::Reload,
        divider: !entries.is_empty(),
    });
    entries
}

pub(super) fn toggle(ui: &egui::Ui) -> bool {
    if !ui.is_enabled() || composing(ui) {
        return false;
    }
    ui.input_mut(|i| {
        let mut open = false;
        i.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::K,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.command
                && !modifiers.alt
                && !modifiers.shift
            {
                open |= !repeat;
                return false;
            }
            true
        });
        open
    })
}
fn composing(ui: &egui::Ui) -> bool {
    ui.data(|d| {
        d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
            .unwrap_or(false)
    })
}

impl Menu {
    pub(super) fn clear(&mut self) -> bool {
        if self.query.is_empty() {
            return false;
        }
        *self = Self::default();
        true
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &Value,
        selected: &str,
        search: &str,
        can_reset: bool,
    ) -> Option<Choice> {
        ui.horizontal(|ui| {
            ui.strong("Actions");
        });
        let id = ui.make_persistent_id("plugin-actions");
        let key = navigation::key(ui, id, false);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text("Search actions")
                .char_limit(256),
        );
        edit.request_focus();
        if edit.changed() {
            self.selected = 0;
        }
        let mut items = entries(view, selected, search);
        if can_reset {
            items.push(Entry {
                title: "Reset Plugin Data".into(),
                shortcut: String::new(),
                choice: Choice::Reset,
                divider: false,
            });
        }
        let q = self.query.to_lowercase();
        items.retain(|item| {
            let title = item.title.to_lowercase();
            q.split_whitespace().all(|term| title.contains(term))
        });
        self.selected = self.selected.min(items.len().saturating_sub(1));
        if let Some(key) = key
            && let Some(next) = navigation::destination(key, self.selected, items.len(), 1)
        {
            self.selected = next;
        }
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("guest-actions")
            .max_height(300.)
            .show(ui, |ui| {
                if items.is_empty() {
                    ui.weak("No matching actions");
                }
                for (i, item) in items.iter().enumerate() {
                    if i != 0 && item.divider {
                        ui.separator();
                    }
                    let response = ui
                        .push_id(i, |ui| {
                            ui.add(
                                egui::Button::selectable(self.selected == i, &item.title)
                                    .shortcut_text(&item.shortcut),
                            )
                        })
                        .inner;
                    if response.clicked() {
                        clicked = Some(i);
                    }
                    if key.is_some() && self.selected == i {
                        response.scroll_to_me(None);
                    }
                }
            });
        if ui.button("Cancel").clicked() {
            return Some(Choice::Close);
        }
        if key == Some(egui::Key::Enter) && !composing(ui) {
            clicked = Some(self.selected);
        }
        items.into_iter().nth(clicked?).map(|item| item.choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_item_precedes_view_and_hidden_targets_are_excluded() {
        let view = serde_json::json!({"metadata":{"filter":"host","actions":[{"id":"global"}]},
            "items":[{"id":"a","title":"Mercury","actions":[{"id":""},{"id":"erase","destructive":true}]}]});
        let list = entries(&view, "a", "mer");
        assert_eq!(list.len(), 3);
        assert!(
            matches!(&list[0].choice,Choice::Run(p,Message::Action(id,t)) if !p.is_empty() && id=="erase" && t=="a")
        );
        assert!(list[1].divider);
        let list = entries(&view, "a", "venus");
        assert_eq!(list.len(), 2);
        assert!(
            matches!(&list[0].choice,Choice::Run(_,Message::Action(id,t)) if id=="global" && t.is_empty())
        );
        assert!(matches!(list[1].choice, Choice::Reload));
    }
}
