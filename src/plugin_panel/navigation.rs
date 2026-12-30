//! Only visible rows may own the primary action.
use super::{Message, Value, egui, field};

fn safe(owner: &Value) -> Option<&Value> {
    owner["actions"]
        .as_array()?
        .iter()
        .find(|a| a["destructive"] != true && !field(a, "id").is_empty())
}

pub(super) fn primary(meta: &Value, row: Option<&Value>) -> Option<(String, Message)> {
    if let Some(row) = row
        && !field(row, "id").is_empty()
        && let Some(action) = safe(row)
    {
        return Some(request(action, field(row, "id")));
    }
    Some(request(safe(meta)?, ""))
}

pub(super) fn request(action: &Value, target: &str) -> (String, Message) {
    let confirm = field(action, "confirm");
    let prompt = if confirm.is_empty() && action["destructive"] == true {
        format!("Confirm {}?", field(action, "title"))
    } else {
        confirm.into()
    };
    (
        prompt,
        Message::Action(field(action, "id").into(), target.into()),
    )
}

pub(super) fn key(ui: &egui::Ui, search: egui::Id, grid: bool) -> Option<egui::Key> {
    use egui::Key::*;
    if !ui.is_enabled()
        || ui.memory(|m| m.focused().is_some_and(|id| id != search))
        || ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        })
    {
        return None;
    }
    let horizontal = grid && !ui.memory(|m| m.has_focus(search));
    ui.input_mut(|input| {
        let mut pressed = None;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                repeat,
                ..
            } = event
                && modifiers.is_none()
                && (matches!(key, Enter | ArrowDown | ArrowUp | PageUp | PageDown)
                    || horizontal && matches!(key, ArrowLeft | ArrowRight))
            {
                if !*repeat || *key != Enter {
                    pressed.get_or_insert(*key);
                }
                return false;
            }
            true
        });
        pressed
    })
}

pub(super) fn destination(key: egui::Key, pos: usize, count: usize, width: usize) -> Option<usize> {
    use egui::Key::*;
    let last = count.checked_sub(1)?;
    let index = match key {
        ArrowUp => pos.saturating_sub(width),
        ArrowDown => (pos + width).min(last),
        ArrowLeft => pos.saturating_sub(1),
        ArrowRight => (pos + 1).min(last),
        PageUp => pos.saturating_sub(width * 6),
        PageDown => (pos + width * 6).min(last),
        _ => return None,
    };
    (index != pos).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn primary_falls_back_to_view_and_keeps_confirmation() {
        let meta = json!({"actions":[{"id":"refresh","confirm":"Reload?"}]});
        let mut row = json!({"id":"abc","actions":[{"id":""},{"id":"erase","destructive":true}]});
        assert!(primary(&Value::Null, Some(&row)).is_none());
        assert!(
            matches!(primary(&meta,Some(&row)),Some((p,Message::Action(id,t))) if p=="Reload?" && id=="refresh" && t.is_empty())
        );
        row["actions"][1] = json!({"id":"open"});
        assert!(
            matches!(primary(&meta,Some(&row)),Some((p,Message::Action(id,t))) if p.is_empty() && id=="open" && t=="abc")
        );
        assert!(matches!(primary(&meta,None),Some((_,Message::Action(_,t))) if t.is_empty()));
    }
    #[test]
    fn movement_stays_on_visible_rows() {
        use egui::Key::*;
        assert_eq!(destination(ArrowDown, 0, 0, 1), None);
        assert_eq!(destination(ArrowDown, 1, 9, 3), Some(4));
        assert_eq!(destination(ArrowDown, 4, 6, 3), Some(5));
        assert_eq!(destination(PageUp, 4, 6, 3), Some(0));
        assert_eq!(destination(PageDown, 5, 6, 3), None);
        assert_eq!(destination(Enter, 0, 1, 1), None);
    }
}
