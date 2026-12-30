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
    icon: String,
    shortcut: String,
    choice: Choice,
    divider: bool,
}

/// Guest-provided hints are presentation only. A displayed chord never
/// registers a binding or bypasses action confirmation.
pub(super) fn shortcut(label: &str) -> String {
    shortcut_for(label, std::env::consts::OS)
}

fn shortcut_for(mut label: &str, os: &str) -> String {
    let windows = os == "windows";
    if !windows && os != "linux" {
        return label.to_owned();
    }
    if windows && label.contains('⌃') {
        return String::new();
    }
    let mut keys = Vec::new();
    while let Some(first) = label.chars().next() {
        let length = if first.is_ascii_alphanumeric() {
            label.bytes().take_while(u8::is_ascii_alphanumeric).count()
        } else {
            first.len_utf8()
        };
        let (key, rest) = label.split_at(length);
        label = rest;
        if key == " " || key == "+" && !rest.is_empty() {
            continue;
        }
        keys.push(match key {
            "⌘" => "Ctrl",
            "⌥" => "Alt",
            "⇧" => "Shift",
            "⎋" => "Esc",
            "⇥" if windows => "Tab",
            "↵" if windows => "Enter",
            "⌫" if windows => "Backspace",
            "✦" if windows => "Win+Ctrl+Alt",
            other => other,
        });
    }
    if windows {
        let rank = |key: &&str| match *key {
            "Win" => 0,
            "Ctrl" => 1,
            "Alt" => 2,
            "Shift" => 3,
            _ => 4,
        };
        let modifiers = keys.iter().take_while(|key| rank(key) < 4).count();
        keys[..modifiers].sort_by_key(rank);
    }
    keys.join("+")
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
            let icon = match field(action, "icon") {
                "" if action["destructive"] == true => "trash",
                "" => "arrow.right",
                name => name,
            };
            let (prompt, msg) = navigation::request(action, target);
            entries.push(Entry {
                title: navigation::title(action).into(),
                icon: icon.into(),
                shortcut: shortcut(field(action, "shortcut")),
                choice: Choice::Run(prompt, msg),
                divider: std::mem::take(&mut divider),
            });
        }
    }
    entries.push(Entry {
        title: "Reload Plugin".into(),
        icon: "arrow.clockwise".into(),
        shortcut: shortcut("⌘R"),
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
                icon: "trash".into(),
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
                            ui.horizontal(|ui| {
                                let (slot, _) = ui.allocate_exact_size(
                                    egui::vec2(22., 22.),
                                    egui::Sense::hover(),
                                );
                                super::detail::symbol(
                                    ui.painter(),
                                    slot,
                                    &item.icon,
                                    ui.visuals().text_color(),
                                );
                                ui.add(
                                    egui::Button::selectable(self.selected == i, &item.title)
                                        .shortcut_text(&item.shortcut),
                                )
                            })
                            .inner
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
        assert_eq!(list[0].icon, "trash");
        assert_eq!(list[1].icon, "arrow.right");
        assert_eq!(list[2].icon, "arrow.clockwise");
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

    #[test]
    fn guest_shortcuts_preserve_key_names_and_follow_platform_display_rules() {
        assert_eq!(shortcut_for("⌘⇧C", "macos"), "⌘⇧C");
        assert_eq!(shortcut_for("⌘⇧C", "linux"), "Ctrl+Shift+C");
        assert_eq!(shortcut_for("⌥Space", "linux"), "Alt+Space");
        assert_eq!(shortcut_for("⌘+", "linux"), "Ctrl++");
        assert_eq!(shortcut_for("Shift+Ctrl+F12", "windows"), "Ctrl+Shift+F12");
        assert_eq!(shortcut_for("⇧⌥⌘↵", "windows"), "Ctrl+Alt+Shift+Enter");
        assert_eq!(shortcut_for("⌃K", "windows"), "");
        assert_eq!(shortcut_for("✦Z", "windows"), "Win+Ctrl+Alt+Z");
        assert_eq!(shortcut_for("⎋", "windows"), "Esc");
    }
}
