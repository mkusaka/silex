//! Bind an action to a stable catalog owner while preserving the root query.
use super::{Action, Choice, Line, Panel, egui};
use egui::{Key, TextBuffer};
use silex::{Launcher, Row};

fn owner(row: &Row) -> Option<std::borrow::Cow<'_, str>> {
    if matches!(row.action, Action::Ask(_)) {
        return Some("command:ai".into());
    }
    if row.key.is_empty()
        || row.key == "snippet:"
        || !matches!(
            row.kind,
            "app"
                | "command"
                | "snippet"
                | "script"
                | "plugin"
                | "extension"
                | "quicklink"
                | "pane"
        )
    {
        return None;
    }
    if row.kind == "quicklink"
        && let Some(keyword) = row.key.strip_prefix("ql:")
    {
        return Some(format!("quicklink:{keyword}").into());
    }
    Some(row.key.as_str().into())
}

pub(crate) fn row_alias<'a>(app: &'a Launcher, row: &Row) -> Option<&'a str> {
    if app.profile.aliases().is_empty() {
        return None;
    }
    app.profile
        .aliases()
        .get(owner(row)?.as_ref())
        .map(String::as_str)
}

pub(super) fn add_lines(rows: &mut Vec<Line>, named: bool, filter: &str) {
    let query = filter.to_lowercase();
    let matches = |words: &str| query.split_whitespace().all(|term| words.contains(term));
    if matches("set edit alias nickname abbreviation short name keyword rename") {
        rows.push((
            "✎",
            if named { "Edit Alias" } else { "Set Alias" },
            "",
            Choice::Alias,
        ));
    }
    if named && matches("remove delete clear unbind alias nickname abbreviation keyword") {
        rows.push(("×", "Delete Alias", "", Choice::DeleteAlias));
    }
}

fn example(title: &str) -> String {
    let lower = title.to_ascii_lowercase();
    let initials: String = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter_map(|s| s.chars().next())
        .take(4)
        .collect();
    if initials.len() >= 2 {
        return initials;
    }
    let lead: String = lower
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(2)
        .collect();
    if lead.is_empty() { "go".into() } else { lead }
}

/// TextEdit deletes a selection before inserting. Bound only the insertion,
/// so a long paste in the middle cannot silently discard the suffix.
#[derive(Default)]
struct Draft(String);

impl TextBuffer for Draft {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        &self.0
    }
    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }
    fn insert_text(&mut self, text: &str, at: usize) -> usize {
        let mut insert = String::new();
        for c in text.chars().filter(|c| !c.is_control()) {
            if self.0.len() + insert.len() + c.len_utf8() > 16 {
                break;
            }
            insert.push(c);
        }
        self.0.insert_text(&insert, at)
    }
    fn delete_char_range(&mut self, range: std::ops::Range<usize>) {
        self.0.delete_char_range(range);
    }
    fn clear(&mut self) {
        self.0.clear();
    }
}

pub(crate) struct AliasEditor {
    key: String,
    title: String,
    expected: String,
    draft: Draft,
    note: String,
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Decision {
    Stay,
    Save,
    Delete,
    Cancel,
    Quit,
}

impl AliasEditor {
    pub(super) fn new(app: &Launcher, row: &Row) -> Option<Self> {
        let key = owner(row)?;
        let current = app.profile.aliases().get(key.as_ref());
        if current.is_none() && (row.key != key.as_ref() || row.kind == "pane") {
            return None;
        }
        let target = app
            .preference_rows()
            .iter()
            .find(|r| r.key == key.as_ref())?;
        let expected = current.cloned().unwrap_or_default();
        Some(Self {
            key: key.into_owned(),
            title: target.title.clone(),
            draft: Draft(expected.clone()),
            expected,
            note: String::new(),
            fresh: true,
        })
    }

    fn commit(&self, app: &mut Launcher, delete: bool) -> Result<String, String> {
        let value = if delete {
            String::new()
        } else {
            self.draft.0.trim().to_lowercase()
        };
        if value.is_empty() && self.expected.is_empty() {
            return Err("Type an alias first".into());
        }
        if value == self.expected {
            return Ok(String::new());
        }
        if let Some((key, _)) = app.profile.aliases().iter().find(|(_, a)| **a == value) {
            let other = app
                .preference_rows()
                .iter()
                .find(|r| r.key == *key)
                .map_or("another item", |r| r.title.as_str());
            return Err(format!("“{value}” already opens {other}"));
        }
        silex::settings::set_item_alias(app, &self.key, &self.expected, &value)?;
        Ok(if value.is_empty() {
            "Alias removed".into()
        } else {
            format!("Type “{value}” to open {}", self.title)
        })
    }

    fn show(&mut self, ctx: &egui::Context) -> Decision {
        let editing = !self.expected.is_empty();
        let mut decision = Decision::Stay;
        let id = egui::Id::new("root-alias-draft");
        if self.fresh {
            ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(id));
            let mut state = egui::text_edit::TextEditState::default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(self.draft.0.chars().count()),
                )));
            state.store(ctx, id);
        }
        ctx.memory_mut(|memory| memory.request_focus(id));
        // TextEdit removes the selection before inserting. If even the first
        // character cannot fit, keep the selection and the prior alias intact.
        let selected = egui::TextEdit::load_state(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .map_or(0, |r| self.draft.char_range(r.as_sorted_char_range()).len());
        let room = 16usize.saturating_sub(self.draft.0.len() - selected);
        ctx.input_mut(|input| {
            input.events.retain_mut(|event| {
                if let egui::Event::Paste(text) = event {
                    *text = text.trim().to_owned();
                }
                if let egui::Event::Paste(text) | egui::Event::Text(text) = event {
                    return text
                        .chars()
                        .find(|c| !c.is_control())
                        .is_some_and(|c| c.len_utf8() <= room);
                }
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let choice = match *key {
                    Key::Escape => Decision::Cancel,
                    Key::K if modifiers.command => Decision::Cancel,
                    Key::Q
                        if modifiers.command
                            && !modifiers.shift
                            && !modifiers.alt
                            && !(modifiers.ctrl && modifiers.mac_cmd) =>
                    {
                        Decision::Quit
                    }
                    Key::ArrowLeft | Key::ArrowRight if modifiers.command => {
                        *key = if *key == Key::ArrowLeft {
                            Key::Home
                        } else {
                            Key::End
                        };
                        *modifiers = egui::Modifiers {
                            shift: modifiers.shift,
                            ..egui::Modifiers::NONE
                        };
                        return true;
                    }
                    Key::Backspace if modifiers.command && editing => Decision::Delete,
                    Key::Backspace if modifiers.command => {
                        self.draft.clear();
                        self.note.clear();
                        return false;
                    }
                    Key::Enter => Decision::Save,
                    _ => return true,
                };
                if !*repeat && decision == Decision::Stay {
                    decision = choice;
                }
                false
            });
        });
        let area = egui::Area::new("edit-alias".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12., -50.))
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(if editing && cfg!(windows) { 350. } else { 304. });
                    ui.strong(if editing { "Edit Alias" } else { "Set Alias" });
                    ui.add(egui::Label::new(&self.title).truncate());
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.draft)
                            .id(id)
                            .hint_text(format!("Alias, e.g. {}", example(&self.title)))
                            .desired_width(f32::INFINITY),
                    );
                    field.request_focus();
                    crate::hotkeys::paint_preedit(ui, &field);
                    if field.changed() {
                        self.note.clear();
                    }
                    if !self.note.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &self.note);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if editing && ui.button("Remove").clicked() {
                            decision = Decision::Delete;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Save  ↵").clicked() {
                                decision = Decision::Save;
                            }
                            if ui.button("Cancel  Esc").clicked() {
                                decision = Decision::Cancel;
                            }
                        });
                    });
                });
            });
        if !self.fresh && area.response.clicked_elsewhere() {
            decision = Decision::Cancel;
        }
        self.fresh = false;
        decision
    }
}

impl Panel {
    pub(in crate::desktop) fn alias_tick(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut editor) = self.alias_editor.take() else {
            return false;
        };
        if self.app.mode != "root" {
            return false;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.disable();
            ui.add(egui::Label::new(egui::RichText::new(&self.query).size(19.)).truncate());
            ui.add_space(10.);
            for (index, row) in self
                .rows
                .iter()
                .enumerate()
                .skip(self.selected.saturating_sub(6))
                .take(9)
            {
                super::super::results::row(
                    ui,
                    row,
                    index == self.selected,
                    super::super::results::Labels {
                        alias: row_alias(&self.app, row),
                        highlight: self.title_masks.get(index).copied().unwrap_or(0),
                        ..Default::default()
                    },
                    self.app.demo,
                    &self.query,
                    None,
                );
            }
        });
        let decision = editor.show(ctx);
        match decision {
            Decision::Stay => self.alias_editor = Some(editor),
            Decision::Cancel => (),
            Decision::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Decision::Save | Decision::Delete => {
                self.finish_alias(editor, decision == Decision::Delete)
            }
        }
        if self.alias_editor.is_none() {
            ctx.data_mut(|data| {
                data.remove::<egui::text_edit::TextEditState>(egui::Id::new("root-alias-draft"))
            });
            ctx.request_repaint();
        }
        true
    }
    pub(super) fn finish_alias(&mut self, mut editor: AliasEditor, delete: bool) {
        match editor.commit(&mut self.app, delete) {
            Ok(message) => {
                self.notice = message;
                self.refresh();
                if let Some(index) = self
                    .rows
                    .iter()
                    .position(|r| owner(r).as_deref() == Some(editor.key.as_str()))
                {
                    self.selected = index;
                }
            }
            Err(note) => {
                editor.note = note;
                self.alias_editor = Some(editor);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_and_utf8_edits_match_reference_limits() {
        for (title, expected) in [
            ("Visual Studio Code", "vsc"),
            ("OpenCode (Desktop)", "od"),
            ("Ghostty", "gh"),
            ("…", "go"),
        ] {
            assert_eq!(example(title), expected);
        }
        let mut draft = Draft("abcdefghijklmno".into());
        assert_eq!(draft.insert_text("é", 0), 0);
        assert_eq!(draft.insert_text("12345", 1), 1);
        assert_eq!(draft.0, "a1bcdefghijklmno");
        draft.delete_char_range(0..4);
        assert_eq!(draft.insert_text(" café", 0), 4);
        assert_eq!(draft.0, " cafdefghijklmno");
    }

    #[test]
    fn root_editor_shortcuts_cancel_save_conflict_and_remove_without_activation() {
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        let target = panel
            .app
            .preference_rows()
            .iter()
            .find(|r| r.kind == "command")
            .unwrap()
            .clone();
        panel.app.profile.set_alias(&target.key, "primary").unwrap();
        panel
            .app
            .profile
            .set_alias("command:other-example", "reserved")
            .unwrap();
        let ctx = egui::Context::default();
        let press = |panel: &mut Panel, key: Key, modifiers: egui::Modifiers| {
            let input = egui::RawInput {
                modifiers,
                // A second key-down without key-up is an auto-repeat.
                events: [true, false]
                    .into_iter()
                    .map(|pressed| egui::Event::Key {
                        key,
                        modifiers,
                        pressed,
                        repeat: false,
                        physical_key: None,
                    })
                    .collect(),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                panel.alias_tick(ctx);
            });
            assert!(output.platform_output.commands.is_empty());
        };
        let mut editor = AliasEditor::new(&panel.app, &target).unwrap();
        editor.draft.0 = "reserved".into();
        panel.alias_editor = Some(editor);
        press(&mut panel, Key::Enter, egui::Modifiers::NONE);
        assert!(
            panel
                .alias_editor
                .as_ref()
                .unwrap()
                .note
                .contains("already opens")
        );
        press(&mut panel, Key::K, egui::Modifiers::COMMAND);
        assert!(panel.alias_editor.is_none());
        assert_eq!(row_alias(&panel.app, &target), Some("primary"));
        let mut editor = AliasEditor::new(&panel.app, &target).unwrap();
        editor.draft.0 = "second".into();
        panel.alias_editor = Some(editor);
        press(&mut panel, Key::Enter, egui::Modifiers::NONE);
        assert_eq!(row_alias(&panel.app, &target), Some("second"));
        panel.alias_editor = AliasEditor::new(&panel.app, &target);
        press(&mut panel, Key::Backspace, egui::Modifiers::COMMAND);
        assert_eq!(row_alias(&panel.app, &target), None);
        assert_eq!(panel.app.mode, "root");
    }

    #[test]
    fn rejected_multibyte_replacement_keeps_the_old_selection() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("root-alias-draft");
        let mut editor = AliasEditor {
            key: "command:clipboard".into(),
            title: "Clipboard".into(),
            expected: String::new(),
            draft: Draft("abcdefghijklmnop".into()),
            note: String::new(),
            fresh: false,
        };
        let mut state = egui::text_edit::TextEditState::default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(2),
                egui::text::CCursor::new(3),
            )));
        state.store(&ctx, id);
        let input = egui::RawInput {
            events: vec![egui::Event::Paste("é".into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            assert!(editor.show(ctx) == Decision::Stay);
        });
        assert_eq!(editor.draft.0, "abcdefghijklmnop");
    }

    #[test]
    fn nickname_filters_and_demo_aliases_share_catalog_ownership() {
        let mut lines = vec![];
        add_lines(&mut lines, true, "nickname");
        assert_eq!(
            lines.iter().map(|l| l.1).collect::<Vec<_>>(),
            ["Edit Alias", "Delete Alias"]
        );
        let mut app = Launcher::new(Default::default(), true);
        let row = app
            .preference_rows()
            .iter()
            .find(|r| r.kind == "command")
            .unwrap()
            .clone();
        app.profile.set_alias(&row.key, "").unwrap();
        let mut editor = AliasEditor::new(&app, &row).unwrap();
        assert!(editor.commit(&mut app, false).is_err());
        editor.draft.0 = " MyKey ".into();
        editor.commit(&mut app, false).unwrap();
        assert_eq!(row_alias(&app, &row), Some("mykey"));
        assert_eq!(app.search("mykey", 1)[0].key, row.key);
        let edit = AliasEditor::new(&app, &row).unwrap();
        edit.commit(&mut app, true).unwrap();
        assert_eq!(row_alias(&app, &row), None);
    }
}
