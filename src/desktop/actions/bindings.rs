//! Root shortcut actions share the checked settings recorder and its
//! release barrier. A generated query can never become a global target.
use super::{Action, Choice, Line, Panel, egui, menu_key};
use silex::{Row, settings::bindings};

pub(in crate::desktop) fn binding_owner(row: &Row) -> Option<&str> {
    if matches!(row.action, Action::Ask(_)) {
        return Some("command:ai");
    }
    bindings::eligible(row)
        .then_some(row.key.as_str())
        .filter(|key| !key.is_empty())
}

pub(super) fn add_lines(lines: &mut Vec<Line>, named: bool, query: &str) {
    let query = query.to_lowercase();
    let matches = |words: &str| query.split_whitespace().all(|term| words.contains(term));
    let delete_alias = if lines
        .last()
        .is_some_and(|line| line.3 == Choice::DeleteAlias)
    {
        lines.pop()
    } else {
        None
    };
    if matches("configure change edit record hotkey keybind bind key keyboard shortcut") {
        lines.push((
            "⌨",
            if named {
                "Change Hotkey"
            } else {
                "Configure Hotkey"
            },
            if cfg!(target_os = "macos") {
                "Cmd  Shift  H"
            } else {
                "Ctrl  Shift  H"
            },
            Choice::Hotkey,
        ));
    }
    if named && matches("remove delete clear unbind hotkey key keyboard shortcut") {
        lines.push(("×", "Delete Hotkey", "", Choice::DeleteHotkey));
    }
    lines.extend(delete_alias);
}

impl Panel {
    #[cfg(any(test, feature = "hotkeys"))]
    pub(in crate::desktop) fn activate_bound_row(&mut self, ctx: &egui::Context, row: Row) {
        if row.kind == "snippet" {
            // Never replace a pending form or treat its input as the snippet query.
            if self.arguments.is_some() {
                return;
            }
            if let Some(form) = crate::editor::arguments::Prompt::new(&row, "") {
                if self.app.set_mode("root").is_err() {
                    return;
                }
                self.query.clear();
                self.refresh();
                self.arguments = Some(form);
                ctx.request_repaint();
                return;
            }
        }
        self.query.clear();
        self.activate_row(ctx, row);
    }

    pub(super) fn hotkey_owner(&self) -> Option<&str> {
        if self.app.mode != "root"
            || self.query.starts_with("uninstall ")
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.price_focused()
        {
            return None;
        }
        let row = self.rows.get(self.selected)?;
        let key = binding_owner(row)?;
        if matches!(row.action, Action::Ask(_)) && self.preferences.item_chord(key).is_none() {
            return None;
        }
        bindings::target(&self.app, key).map(|target| target.key.as_str())
    }

    #[cfg(feature = "hotkeys")]
    fn sync_binding_edit(&mut self, ctx: &egui::Context) {
        if let Some(shortcut) = &mut self.shortcut {
            self.preferences.apply_item_edits(|saved| {
                ctx.request_repaint();
                let result = shortcut.sync_items(&self.app, saved);
                if let Err(error) = &result {
                    self.notice.clone_from(error);
                }
                result
            });
        }
    }

    pub(super) fn open_root_shortcut(&mut self, ctx: &egui::Context, delete: bool) {
        let Some(key) = self.hotkey_owner().map(str::to_owned) else {
            return;
        };
        self.actions = false;
        #[cfg(feature = "hotkeys")]
        if let Some(shortcut) = &self.shortcut {
            self.preferences.active_summon(shortcut.active_id());
        }
        match self.preferences.edit_root_shortcut(&self.app, &key, delete) {
            Err(note) => self.notice = note,
            Ok(()) if delete => {
                self.notice = "Shortcut removed".into();
                #[cfg(feature = "hotkeys")]
                self.sync_binding_edit(ctx);
            }
            Ok(()) => self.binding_open = true,
        }
        ctx.request_repaint();
    }

    pub(in crate::desktop) fn root_hotkey_chord(&mut self, ctx: &egui::Context) -> bool {
        if self.actions
            || self.app.mode != "root"
            || !ctx.input(|i| {
                i.events
                    .iter()
                    .any(|event| menu_key(event) == Some(Choice::Hotkey))
            })
        {
            return false;
        }
        self.preferences.load_item_menu(&self.app);
        if self.hotkey_owner().is_none() {
            return false;
        }
        ctx.input_mut(|input| {
            input
                .events
                .retain(|event| menu_key(event) != Some(Choice::Hotkey))
        });
        self.open_root_shortcut(ctx, false);
        true
    }

    pub(in crate::desktop) fn binding_tick(&mut self, ctx: &egui::Context) -> bool {
        if !self.binding_open {
            return false;
        }
        let mut close = self.app.mode != "root" || crate::hotkeys::visibility(ctx) == Some(false);
        if !close {
            crate::preferences::Preferences::guard_recorded_keys(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(36.);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() * 0.5 - 180.).max(0.));
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(340.);
                        close = self.preferences.root_shortcut_panel(ui, &self.app);
                    });
                });
            });
            #[cfg(feature = "hotkeys")]
            self.sync_binding_edit(ctx);
        }
        if close {
            self.binding_open = false;
            self.preferences.close_root_shortcut();
            ctx.request_repaint();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    #[test]
    fn snippet_hotkey_from_a_view_opens_a_form_without_copying_the_template() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.app.set_mode("clipboard").unwrap();
        panel.query = "unrelated filter".into();
        let row = Row {
            kind: "snippet",
            key: "snippet:;greet".into(),
            title: "Greeting".into(),
            detail: ";greet".into(),
            action: Action::Copy(r#"Hello {argument name="Who"}"#.into()),
        };
        let ctx = egui::Context::default();
        panel.activate_bound_row(&ctx, row.clone());
        assert_eq!(panel.app.mode, "root");
        assert!(panel.query.is_empty());
        panel.arguments.as_mut().unwrap().values[0] = "Sam".into();
        panel.activate_bound_row(&ctx, row);
        assert_eq!(panel.arguments.as_ref().unwrap().values[0], "Sam");
    }

    #[test]
    fn actions_follow_alias_order_assignment_and_filter_terms() {
        let mut lines = vec![("×", "Delete Alias", "", Choice::DeleteAlias)];
        add_lines(&mut lines, true, "");
        assert_eq!(
            lines.iter().map(|l| l.3).collect::<Vec<_>>(),
            [Choice::Hotkey, Choice::DeleteHotkey, Choice::DeleteAlias]
        );
        assert_eq!(lines[0].1, "Change Hotkey");
        lines.clear();
        add_lines(&mut lines, false, "unbind");
        assert!(lines.is_empty());
        add_lines(&mut lines, false, "KEYBIND record");
        assert_eq!(lines[0].1, "Configure Hotkey");
    }

    #[test]
    fn scoped_recorder_keeps_selection_and_requires_an_explicit_assignment() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        let ctx = egui::Context::default();
        panel.query = "clipboard".into();
        panel.refresh();
        let key = "command:clipboard";
        let selected = panel.rows.iter().position(|r| r.key == key).unwrap();
        panel.selected = selected;
        let press = |panel: &mut Panel, key, modifiers| {
            let input = egui::RawInput {
                modifiers,
                events: vec![
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        modifiers,
                        pressed: true,
                        repeat: false,
                    },
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        modifiers,
                        pressed: false,
                        repeat: false,
                    },
                ],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                if !panel.binding_tick(ctx) {
                    panel.root_hotkey_chord(ctx);
                }
            });
        };
        let shortcut = Modifiers::COMMAND | Modifiers::SHIFT;
        press(&mut panel, Key::H, shortcut);
        assert!(panel.binding_open);
        press(&mut panel, Key::F8, Modifiers::NONE);
        assert_eq!(panel.preferences.item_chord(key), None);
        press(&mut panel, Key::Enter, Modifiers::NONE);
        assert_eq!(panel.preferences.item_chord(key), Some("F8"));
        press(&mut panel, Key::Escape, Modifiers::NONE);
        assert!(!panel.binding_open);
        press(&mut panel, Key::H, shortcut);
        press(&mut panel, Key::F9, Modifiers::NONE);
        press(&mut panel, Key::Escape, Modifiers::NONE);
        assert_eq!(panel.preferences.item_chord(key), Some("F8"));
        panel.preferences.load_item_menu(&panel.app);
        panel.open_root_shortcut(&ctx, true);
        assert!(panel.preferences.item_chord(key).is_none());
        assert_eq!(panel.query, "clipboard");
        assert_eq!(panel.selected, selected);
    }
}
