//! Editing and activation share the same profile-backed template implementation as the CLI.
mod browse;
use eframe::egui;
use silex::{Launcher, productivity};
use std::path::Path;

type Entry = (String, String, String);
#[derive(Default)]
pub struct Editor {
    mode: String,
    demo: bool,
    card: String,
    picker: bool,
    hover: bool,
    browser: String,
    entries: Vec<Entry>,
    filter: String,
    selected: usize,
    first: usize,
    actions: bool,
    menu_index: usize,
    focus: bool,
    draft: Option<Entry>,
    original: Option<Entry>,
    confirm: Option<bool>,
    query: String,
    fields: String,
    notice: String,
}

fn list(config: &Path, mode: &str, demo: bool) -> Result<Vec<Entry>, String> {
    if demo {
        return Ok(if mode == "quicklinks" {
            let mut rows = productivity::builtins();
            rows.extend([
                (
                    "docs".into(),
                    "Blood Docs".into(),
                    "https://docs.example.com/search?q={query}".into(),
                ),
                (
                    "board".into(),
                    "Team Board".into(),
                    "https://board.example.com/sprint".into(),
                ),
            ]);
            rows
        } else {
            [
                (";date","Today's Date","{date}"),
                (";standup","Standup Update","Standup · {day}, {date}\n\nYesterday:\n- \n\nToday:\n- \n\nBlockers:\n- None"),
                (";sig","Email Sign-off","Thanks so much,\n\nBest regards"),
                (";bug","Bug Report","**Steps to reproduce**\n1. \n\n**Expected**\n\n**Actual**\n{clipboard}\n\nReported {date} at {time}"),
                (";meet","Meeting Notes","# Meeting Notes · {day} {date} · {time}\n\nAttendees:\n\nNotes:\n- \n\nAction items:\n- [ ] "),
                (";due","Follow-up Note",r#"Follow up · {date format="EEE, MMM d" offset=+1w} at {time format="h:mm a"}
- {cursor}
- Context: {clipboard}"#),
            ].into_iter().map(|(k,n,v)|(k.into(),n.into(),v.into())).collect()
        });
    }
    let data = productivity::cli(&[mode.to_owned(), "list".into()], config)?;
    serde_json::from_str(&data).map_err(|_| "Invalid collection".into())
}
fn matches_filter(entry: &Entry, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let hay = format!("{}\n{}\n{}", entry.0, entry.1, entry.2).to_lowercase();
    filter.split_whitespace().all(|s| hay.contains(s))
}

impl Editor {
    pub fn stage_clipboard_text(&mut self, app: &Launcher, text: String) {
        self.create(app);
        self.draft = Some((String::new(), "Clipboard text".into(), text));
    }
    pub fn create(&mut self, app: &Launcher) {
        self.load(app);
        self.begin(None);
    }
    fn load(&mut self, app: &Launcher) {
        *self = Self {
            mode: app.mode.clone(),
            focus: true,
            demo: app.demo,
            ..Self::default()
        };
        match list(&app.home.join("config"), &self.mode, self.demo) {
            Ok(entries) => self.entries = entries,
            Err(e) => self.notice = e,
        }
        if self.demo
            && let Some(card) = app.options.get("_card").and_then(|s| s.as_str())
        {
            self.card = card.into();
            match (self.mode.as_str(), card) {
                ("snippets", "snippets-empty") => self.entries.clear(),
                ("snippets", "create-snippet") => self.begin(None),
                ("snippets", "edit-snippet") => self.begin(self.entries.last().cloned()),
                ("snippets", "save-snippet") => {
                    self.begin(None);
                    self.draft = Some((
                        String::new(),
                        "Clipboard text".into(),
                        crate::deck::SAMPLE.into(),
                    ));
                }
                ("quicklinks", "new-quicklink") => {
                    self.begin(None);
                    self.draft = Some((
                        "orders".into(),
                        "Your Orders".into(),
                        "https://www.amazon.com/gp/css/order-history".into(),
                    ));
                    self.browser = "Default browser".into();
                }
                ("quicklinks", "edit-quicklink" | "quicklink-apps" | "quicklink-apps-hover") => {
                    self.begin(self.entries.iter().find(|e| e.0 == "docs").cloned());
                    self.browser = "Safari".into();
                    self.picker = card.starts_with("quicklink-apps");
                    self.hover = card.ends_with("-hover");
                }
                _ => {}
            }
        }
    }
    pub fn back(&mut self) -> bool {
        if self.actions {
            self.actions = false;
        } else if self.confirm.take().is_some() {
            return true;
        } else if self.picker {
            self.picker = false;
            self.hover = false;
            return true;
        } else if self.draft.take().is_some() {
            self.original = None;
            self.notice.clear();
        } else if !self.filter.is_empty() {
            self.filter.clear();
            self.selected = 0;
            self.first = 0;
        } else {
            return false;
        }
        self.focus = true;
        true
    }
    fn begin(&mut self, row: Option<Entry>) {
        self.actions = false;
        self.draft = Some(row.clone().unwrap_or_default());
        self.original = row;
        self.confirm = None;
        self.query.clear();
        self.fields.clear();
        self.notice.clear();
    }
    fn commit(&self, config: &Path, remove: bool) -> Result<(), String> {
        if self.demo {
            return Err("Editing disabled in demo".into());
        }
        let (key, title, body) = self.draft.as_ref().ok_or("No item selected")?;
        if key.is_empty() {
            return Err("A keyword is required".into());
        }
        let entries = list(config, &self.mode, false)?;
        let mut found = entries
            .iter()
            .filter(|(k, _, _)| k.eq_ignore_ascii_case(key));
        let current = found.next();
        if found.next().is_some() {
            return Err("Ambiguous keyword".into());
        }
        if self.original.is_none() && current.is_some() {
            return Err("Keyword already in use".into());
        }
        if self.original.as_ref() != current {
            return Err("Collection changed. Refresh and retry.".into());
        }
        let args = if remove {
            if current.is_none() {
                return Err("No saved item selected".into());
            }
            vec![self.mode.clone(), "remove".into(), key.clone()]
        } else {
            if title.trim().is_empty() || body.is_empty() {
                return Err("Enter a title and value".into());
            }
            vec![
                self.mode.clone(),
                "set".into(),
                key.clone(),
                title.clone(),
                body.clone(),
            ]
        };
        productivity::cli(&args, config).map(|_| ())
    }
    fn expanded(&self, config: &Path) -> Result<String, String> {
        if self.demo {
            return Err("Activation disabled in demo".into());
        }
        let original = self.original.as_ref().ok_or("Save the entry first")?;
        if self.draft.as_ref() != Some(original) {
            return Err("Save changes first".into());
        }
        let current = list(config, &self.mode, false)?;
        let mut matches = current
            .iter()
            .filter(|(k, _, _)| k.eq_ignore_ascii_case(&original.0));
        if matches.next() != Some(original) || matches.next().is_some() {
            return Err("Collection changed or keyword is ambiguous".into());
        }
        let mut args = vec![self.mode.clone(), "expand".into(), original.0.clone()];
        if self.mode == "quicklinks" {
            args.push(self.query.clone());
        }
        args.extend(
            self.fields
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(str::to_owned),
        );
        productivity::cli(&args, config)
    }
    fn form(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let config = app.home.join("config");
        let link = self.mode == "quicklinks";
        let creating = self.original.is_none();
        if ui.button("Back to list").clicked() {
            self.back();
            return;
        }
        if self.demo && link && self.picker {
            ui.heading("Open with");
            ui.weak("Choose an app for this demo quicklink");
            for (index, name) in [
                "Default browser",
                "Safari",
                "Brave Browser",
                "Firefox",
                "Google Chrome",
                "Microsoft Edge",
            ]
            .iter()
            .enumerate()
            {
                let selected = self.browser == *name;
                let text = if selected {
                    format!("✓  {name}")
                } else {
                    (*name).into()
                };
                let button = egui::Button::selectable(selected, text);
                let response = ui.add_sized([ui.available_width(), 30.], button);
                if response.hovered() || (self.hover && index == 3) {
                    let fill = ui.visuals().strong_text_color().gamma_multiply(0.08);
                    ui.painter().rect_filled(response.rect, 7., fill);
                    ui.painter().text(
                        response.rect.right_center() - egui::vec2(10., 0.),
                        egui::Align2::RIGHT_CENTER,
                        "↵",
                        egui::FontId::proportional(14.),
                        ui.visuals().strong_text_color(),
                    );
                }
                if response.clicked() {
                    self.browser = (*name).into();
                    self.picker = false;
                    self.hover = false;
                }
            }
            return;
        }
        if let Some(remove) = self.confirm {
            ui.label(if remove {
                "Remove this saved entry?"
            } else {
                "Save this entry?"
            });
            if let Some((key, title, _)) = &self.draft {
                ui.strong(format!("{title} · {key}"));
            }
            ui.horizontal(|ui| {
                if ui
                    .button(if remove {
                        "Confirm removal"
                    } else {
                        "Confirm save"
                    })
                    .clicked()
                {
                    match self.commit(&config, remove) {
                        Ok(()) => {
                            let mut updated = Launcher::new(app.home.clone(), false);
                            if updated.set_mode(&self.mode).is_ok() {
                                *app = updated;
                            }
                            self.load(app);
                            self.notice = if remove { "Removed" } else { "Saved" }.into();
                        }
                        Err(e) => {
                            self.confirm = None;
                            self.notice = e;
                        }
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
            });
            return;
        }
        let Some((key, title, body)) = self.draft.as_mut() else {
            return;
        };
        if self.demo {
            ui.strong(match (link, creating) {
                (true, true) => "New Quicklink",
                (true, false) => "Edit Quicklink",
                (false, true) => "Create Snippet",
                (false, false) => "Edit Snippet",
            });
        }
        let edit = !self.demo && (creating || !key.is_empty());
        ui.horizontal(|ui| {
            ui.label("Keyword");
            ui.add_enabled(
                edit && creating,
                egui::TextEdit::singleline(key).desired_width(110.),
            );
            ui.label("Title");
            ui.add_enabled(
                edit,
                egui::TextEdit::singleline(title).desired_width(f32::INFINITY),
            );
        });
        ui.label(if link { "URL template" } else { "Snippet text" });
        ui.add_enabled(
            edit,
            egui::TextEdit::multiline(body)
                .desired_width(f32::INFINITY)
                .desired_rows(if link { 2 } else { 4 }),
        );
        if link {
            if self.demo && !self.browser.is_empty() {
                ui.horizontal(|ui| {
                    ui.label("Open with");
                    if ui.button(&self.browser).clicked() {
                        self.picker = true;
                    }
                    if creating {
                        ui.weak("From Brave Browser");
                    }
                });
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Query for {query}")
                    .desired_width(f32::INFINITY),
            );
        }
        if body.contains("{argument") || body.contains("{clipboard") || body.contains("{selection")
        {
            ui.add(
                egui::TextEdit::multiline(&mut self.fields)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Template values, one name=value per line"),
            );
        }
        let ready = !self.demo && !creating && self.draft == self.original;
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(edit, egui::Button::new("Save")).clicked() {
                self.confirm = Some(false);
            }
            if ui
                .add_enabled(edit && !creating, egui::Button::new("Remove"))
                .clicked()
            {
                self.confirm = Some(true);
            }
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(if link { "Copy URL" } else { "Copy snippet" }),
                )
                .clicked()
            {
                match self.expanded(&config) {
                    Ok(text) => {
                        ui.ctx().copy_text(text);
                        self.notice = "Copied".into();
                    }
                    Err(e) => self.notice = e,
                }
            }
            if link && ui.add_enabled(ready, egui::Button::new("Open")).clicked() {
                self.notice = match self
                    .expanded(&config)
                    .and_then(|url| silex::platform::open(&url))
                {
                    Ok(()) => "Opened".into(),
                    Err(e) => e,
                };
            }
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let fixture = app
            .options
            .get("_card")
            .and_then(|s| s.as_str())
            .unwrap_or_default();
        if self.mode != app.mode || self.demo != app.demo || (app.demo && self.card != fixture) {
            self.load(app);
        }
        // The capture driver hands the query off once. Never restore a
        // cleared search on repaint or carry it into another collection.
        if self.demo
            && let Some(value) = app.options.remove("_collection_query")
            && let Some(query) = value.as_str()
        {
            self.filter = query.chars().take(1024).collect();
            self.first = 0;
            self.selected = 0;
            self.actions = false;
        }
        if self.draft.is_none() {
            self.browse(ui, app);
            return;
        }
        ui.horizontal(|ui| {
            ui.heading(if self.mode == "quicklinks" {
                "Quicklinks"
            } else {
                "Snippets"
            });
            if self.demo {
                ui.weak("Demo · read only");
            }
        });
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        egui::ScrollArea::vertical().show(ui, |ui| self.form(ui, app));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_edit_expand_and_remove() {
        let config = std::env::temp_dir().join(format!("silex-editor-{}", std::process::id()));
        std::fs::create_dir(&config).unwrap();
        let mut panel = Editor {
            mode: "quicklinks".into(),
            ..Editor::default()
        };
        let row = (
            "testlookup".into(),
            "Example".into(),
            "https://example.org/?q={query}".into(),
        );
        panel.begin(None);
        panel.draft = Some(row.clone());
        panel.commit(&config, false).unwrap();
        assert!(panel.commit(&config, false).is_err());
        panel.begin(Some(row));
        panel.query = "A & B".into();
        assert_eq!(
            panel.expanded(&config).unwrap(),
            "https://example.org/?q=A%20%26%20B"
        );
        panel.draft.as_mut().unwrap().1 = "Updated".into();
        assert!(panel.expanded(&config).is_err());
        panel.commit(&config, false).unwrap();
        assert!(panel.commit(&config, true).is_err());
        panel.begin(panel.draft.clone());
        panel.commit(&config, true).unwrap();
        assert!(
            !list(&config, "quicklinks", false)
                .unwrap()
                .iter()
                .any(|v| v.0 == "testlookup")
        );
        std::fs::remove_dir_all(config).unwrap();
    }
    #[test]
    fn quicklink_picker_hover_changes_the_fourth_row() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "quicklinks".into();
        let mut images = std::collections::BTreeSet::new();
        for card in ["quicklink-apps", "quicklink-apps-hover"] {
            app.options.insert("_card".into(), card.into());
            let mut editor = Editor::default();
            let context = egui::Context::default();
            let frame = context.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut app));
            });
            assert!(editor.picker);
            assert!(images.insert(format!("{:?}", frame.shapes)));
        }
    }

    #[test]
    fn editor_cards_open_in_read_only_demo_state() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        let mut panel = Editor::default();
        for card in [
            "snippets-empty",
            "create-snippet",
            "edit-snippet",
            "save-snippet",
            "new-quicklink",
            "edit-quicklink",
            "quicklink-apps",
            "quicklink-apps-hover",
        ] {
            app.mode = if card.contains("snippet") {
                "snippets".into()
            } else {
                "quicklinks".into()
            };
            app.options.insert("_card".into(), card.into());
            let frame = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            assert!(!frame.shapes.is_empty());
            assert_eq!(panel.entries.is_empty(), card == "snippets-empty");
            assert_eq!(panel.picker, card.starts_with("quicklink-apps"));
            assert_eq!(panel.hover, card == "quicklink-apps-hover");
            assert_eq!(panel.draft.is_some(), card != "snippets-empty");
            if card == "edit-snippet" {
                assert_eq!(panel.original.as_ref().unwrap().0, ";due");
            }
            if card == "edit-quicklink" {
                assert_eq!(panel.browser, "Safari");
            }
            assert!(panel.commit(Path::new("."), false).is_err());
        }
    }

    #[test]
    fn seeded_filter_is_consumed_once_and_menu_keys_do_not_move_the_list() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "snippets".into();
        app.options
            .insert("_collection_query".into(), "Standup".into());
        let mut panel = Editor::default();
        let ctx = egui::Context::default();
        let render = |panel: &mut Editor, app: &mut Launcher, key: Option<egui::Key>| {
            let events = key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
            });
        };
        render(&mut panel, &mut app, None);
        assert_eq!(panel.filter, "Standup");
        assert!(!app.options.contains_key("_collection_query"));
        assert!(panel.back());
        render(&mut panel, &mut app, None);
        assert!(panel.filter.is_empty());
        panel.actions = true;
        render(&mut panel, &mut app, Some(egui::Key::ArrowDown));
        assert_eq!((panel.selected, panel.menu_index), (0, 1));
        render(&mut panel, &mut app, Some(egui::Key::ArrowUp));
        render(&mut panel, &mut app, Some(egui::Key::Enter));
        assert_eq!(panel.original.as_ref().unwrap().0, ";date");
        assert!(!panel.actions);
        assert!(panel.back());
        assert!(!panel.back());
    }

    #[test]
    fn demo_read_only() {
        let mut app = Launcher::new(std::path::PathBuf::new(), true);
        app.mode = "snippets".into();
        let mut panel = Editor::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
        });
        assert!(matches_filter(&panel.entries[0], "date ;date"));
        panel.begin(Some(panel.entries[0].clone()));
        assert!(panel.commit(Path::new("."), false).is_err());
        assert!(panel.expanded(Path::new(".")).is_err());
    }
}
