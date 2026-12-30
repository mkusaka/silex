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

pub(super) fn title(action: &Value) -> &str {
    let label = field(action, "title");
    if label.is_empty() {
        field(action, "id")
    } else {
        label
    }
}

pub(super) fn request(action: &Value, target: &str) -> (String, Message) {
    let confirm = field(action, "confirm");
    let prompt = if confirm.is_empty() && action["destructive"] == true {
        format!("Run '{}'?", title(action))
    } else {
        confirm.into()
    };
    (
        prompt,
        Message::Action(field(action, "id").into(), target.into()),
    )
}

fn can_navigate(ui: &egui::Ui, search: egui::Id) -> bool {
    ui.is_enabled()
        && !ui.memory(|m| m.focused().is_some_and(|id| id != search))
        && !ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        })
}

/// Refresh a running foreground command without reloading its module.
pub(super) fn refresh(ui: &egui::Ui) -> bool {
    if !ui.is_enabled()
        || egui::Popup::is_any_open(ui.ctx())
        || ui.data(|d| {
            d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
                .unwrap_or(false)
        })
    {
        return false;
    }
    ui.input_mut(|input| {
        if !input.focused
            || input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
        {
            return false;
        }
        let mut refresh = false;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::R,
                modifiers,
                pressed: true,
                repeat,
                ..
            } = event
                && modifiers.matches_exact(egui::Modifiers::COMMAND)
            {
                refresh |= !*repeat;
                return false;
            }
            true
        });
        refresh
    })
}

pub(super) fn complete(
    ui: &egui::Ui,
    search: egui::Id,
    view: &Value,
    selected: &str,
    query: &mut String,
) -> bool {
    if view["view"] != "list"
        || selected.is_empty()
        || !ui.input(|i| {
            i.events.iter().any(|e| matches!(e,
            egui::Event::Key {key: egui::Key::Tab, modifiers, pressed:true, repeat:false, ..}
            if modifiers.is_none()
        ))
        })
        || !can_navigate(ui, search)
    {
        return false;
    }
    let Some(row) = view["items"].as_array().into_iter().flatten().find(|row| {
        field(row, "id") == selected
            && (view["metadata"]["filter"] != "host" || super::matches(row, query))
    }) else {
        return false;
    };
    let text = field(row, "completion");
    if text.is_empty() || !ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
        return false;
    }
    ui.memory_mut(|m| {
        m.move_focus(egui::FocusDirection::None);
        m.request_focus(search);
    });
    let mut state = egui::TextEdit::load_state(ui.ctx(), search).unwrap_or_default();
    let end = egui::text::CCursor::new(text.chars().count());
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(end)));
    egui::TextEdit::store_state(ui.ctx(), search, state);
    if query == text {
        return false;
    }
    text.clone_into(query);
    true
}

/// Natural scroll deltas move content up for positive row offsets.
pub(super) fn detail_delta(ui: &egui::Ui, search: egui::Id) -> f32 {
    use egui::Key::*;
    if !can_navigate(ui, search) {
        return 0.0;
    }
    let mut points = 0.0;
    ui.input_mut(|input| {
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } = event
            else {
                return true;
            };
            if !modifiers.is_none() && *modifiers != egui::Modifiers::SHIFT {
                return true;
            }
            let lines = match key {
                ArrowUp if !modifiers.shift => 1.0,
                ArrowDown if !modifiers.shift => -1.0,
                PageUp | ArrowUp => 8.0,
                PageDown | ArrowDown => -8.0,
                _ => return true,
            };
            points += lines * 18.0;
            false
        })
    });
    points
}

pub(super) fn key(ui: &egui::Ui, search: egui::Id, grid: bool) -> Option<egui::Key> {
    use egui::Key::*;
    if !can_navigate(ui, search) {
        return None;
    }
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
                && (matches!(key, Enter | ArrowDown | ArrowUp)
                    || !grid && matches!(key, PageUp | PageDown)
                    || grid && matches!(key, ArrowLeft | ArrowRight))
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
    if pos > last || width == 0 {
        return None;
    }
    let index = match key {
        ArrowUp => pos.checked_sub(width)?,
        ArrowDown => pos.checked_add(width)?,
        ArrowLeft => pos.checked_sub(1)?,
        ArrowRight => pos.checked_add(1)?,
        PageUp if width == 1 => pos.saturating_sub(6),
        PageDown if width == 1 => pos.saturating_add(6).min(last),
        _ => return None,
    };
    (index != pos && index < count).then_some(index)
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
        assert_eq!(destination(ArrowDown, 4, 7, 3), None);
        assert_eq!(destination(ArrowUp, 2, 7, 3), None);
        assert_eq!(destination(ArrowDown, 3, 7, 3), Some(6));
        assert_eq!(destination(ArrowRight, 2, 7, 3), Some(3));
        assert_eq!(destination(ArrowRight, 6, 7, 3), None);
        assert_eq!(destination(PageUp, 4, 6, 3), None);
        assert_eq!(destination(PageDown, 0, 6, 3), None);
        assert_eq!(destination(PageUp, 4, 6, 1), Some(0));
        assert_eq!(destination(PageDown, 0, 8, 1), Some(6));
        assert_eq!(destination(Enter, 0, 1, 1), None);
    }

    #[test]
    fn host_filter_matches_a_single_substring() {
        let row = json!({"title":"Hello","subtitle":"WORLD","keywords":["冬 空", "alias"],
            "accessory":"info", "section":"Tools"});
        for query in ["   ", "hEL", " WoRL ", "冬 空", "LIAS"] {
            assert!(super::super::matches(&row, query));
        }
        for query in ["world HEL alias", "hello world", "冬  空", "info", "tools"] {
            assert!(!super::super::matches(&row, query));
        }
    }

    #[test]
    fn tab_completes_only_visible_list_rows_outside_composition() {
        let view = json!({"view":"list", "metadata":{"filter":"host"},
            "items":[{"id":"a","title":"Venus", "completion":"Venus 金星"}]});
        for (kind, query, selected, composing, changed) in [
            ("list", "ve", "a", false, true),
            ("list", "hidden", "a", false, false),
            ("grid", "ve", "a", false, false),
            ("list", "ve", "b", false, false),
            ("list", "ve", "a", true, false),
        ] {
            let mut current = view.clone();
            current["view"] = kind.into();
            let ctx = egui::Context::default();
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            let mut text = query.to_owned();
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let search = ui.make_persistent_id("query");
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), composing));
                    assert_eq!(complete(ui, search, &current, selected, &mut text), changed);
                    if changed {
                        assert!(
                            ui.add(egui::TextEdit::singleline(&mut text).id(search))
                                .has_focus()
                        );
                        assert!(!ui.input(|i| i.key_pressed(egui::Key::Tab)));
                    }
                });
            });
            assert_eq!(text, if changed { "Venus 金星" } else { query });
        }
    }

    #[test]
    fn horizontal_keys_navigate_a_focused_grid_but_leave_list_edits_alone() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: egui::Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let search = ui.make_persistent_id("query");
                ui.memory_mut(|m| m.request_focus(search));
                assert_eq!(key(ui, search, false), None);
                assert_eq!(key(ui, search, true), Some(egui::Key::ArrowRight));
                assert_eq!(key(ui, search, true), None);
            });
        });
    }

    #[test]
    fn detail_keys_scroll_by_one_or_eight_lines_and_consume_repeats() {
        use egui::{Key::*, Modifiers};
        for (pressed, modifiers, delta) in [
            (ArrowDown, Modifiers::NONE, -18.0),
            (ArrowUp, Modifiers::NONE, 18.0),
            (ArrowDown, Modifiers::SHIFT, -144.0),
            (ArrowUp, Modifiers::SHIFT, 144.0),
            (PageUp, Modifiers::NONE, 144.0),
            (PageDown, Modifiers::NONE, -144.0),
            (PageUp, Modifiers::CTRL, 0.0),
        ] {
            let ctx = egui::Context::default();
            let mut input = egui::RawInput::default();
            for repeat in [false, true] {
                input.events.push(egui::Event::Key {
                    key: pressed,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let search = ui.make_persistent_id("query");
                    assert_eq!(detail_delta(ui, search), delta * 2.0);
                    assert_eq!(detail_delta(ui, search), 0.0);
                    assert_eq!(ui.input(|i| i.key_pressed(pressed)), delta == 0.0);
                });
            });
        }
    }

    #[test]
    fn refresh_requires_a_fresh_command_r_outside_ime() {
        use egui::Modifiers;
        for (mods, composing, expected) in [
            (Modifiers::COMMAND, false, true),
            (Modifiers::COMMAND, true, false),
            (Modifiers::COMMAND | Modifiers::SHIFT, false, false),
            (Modifiers::NONE, false, false),
        ] {
            let ctx = egui::Context::default();
            for repeat in [false, true] {
                let mut input = egui::RawInput::default();
                input.events.push(egui::Event::Key {
                    key: egui::Key::R,
                    modifiers: mods,
                    pressed: true,
                    repeat,
                    physical_key: None,
                });
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.data_mut(|d| {
                            d.insert_temp(egui::Id::new("silex-ime-preedit"), composing)
                        });
                        assert_eq!(refresh(ui), expected && !repeat);
                        assert!(!refresh(ui));
                    });
                });
            }
        }
    }

    #[test]
    fn destructive_prompts_fall_back_to_the_id_and_preserve_custom_text() {
        let mut action = json!({"id":"clear","title":"","destructive":true});
        assert_eq!(request(&action, "item").0, "Run 'clear'?");
        action["title"] = "Clear items".into();
        assert_eq!(request(&action, "item").0, "Run 'Clear items'?");
        action["confirm"] = "One\nTwo".into();
        assert_eq!(request(&action, "item").0, "One\nTwo");
    }
}
