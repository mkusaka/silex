//! Editing and activation share the same profile-backed template implementation as the CLI.
pub(crate) mod arguments;
mod browse;
mod fields;
mod picker;
mod search;
mod snippet;
use eframe::egui;
use silex::{Launcher, productivity};
use std::path::Path;

type Entry = (String, String, String);
#[derive(Default)]
pub struct Editor {
    navigation_filter: Option<String>,
    mode: String,
    demo: bool,
    card: String,
    picker: bool,
    hover: bool,
    browser: String,
    apps: picker::Picker,
    save_page: bool,
    entries: Vec<Entry>,
    filter: String,
    selected: usize,
    first: usize,
    actions: bool,
    menu_index: usize,
    focus: bool,
    draft: Option<Entry>,
    from_root: bool,
    from_clipboard: bool,
    focus_form: bool,
    review_focus: Option<egui::Id>,
    prompt: Option<(arguments::Prompt, bool)>,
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
            productivity::starter_snippets()
        });
    }
    let data = productivity::cli(&[mode.to_owned(), "list".into()], config)?;
    serde_json::from_str(&data).map_err(|_| "Invalid collection".into())
}
impl Editor {
    pub(crate) fn navigation_create(&mut self, app: &Launcher) {
        if app.mode != "snippets" {
            return;
        }
        // A second Create link must not erase a draft from this collection,
        // commit it, or carry a pending delete confirmation across the link.
        if self.demo == app.demo && self.mode == app.mode && !self.from_clipboard && self.editing()
        {
            self.actions = false;
            self.confirm = None;
            self.from_root = false;
            self.navigation_filter = None;
        } else {
            self.create(app);
        }
    }

    pub(crate) fn navigation_clipboard(&mut self) {
        if self.clipboard_active() {
            self.confirm = None;
            self.actions = false;
        }
    }

    pub(crate) fn navigation_filter(&mut self, text: String) {
        // Clipboard drafts must be released when leaving that view. Reset
        // them before retain_for can discard the new collection filter.
        if self.from_clipboard {
            *self = Self::default();
        }
        // collection_key checks finished_root_edit before the next show.
        // Explicit navigation supersedes that return-to-root decision.
        self.from_root = false;
        self.navigation_filter = Some(text);
    }

    pub(crate) fn edit_result(
        &mut self,
        app: &mut Launcher,
        source: &silex::Row,
    ) -> Result<(), String> {
        let (mode, body) = match (source.kind, &source.action) {
            ("snippet", silex::Action::Copy(text)) => ("snippets", text),
            ("quicklink", silex::Action::Open(url)) => ("quicklinks", url),
            _ => return Err("No editable item selected".into()),
        };
        let entry = (source.detail.clone(), source.title.clone(), body.clone());
        let entries = list(&app.home.join("config"), mode, app.demo)?;
        let mut candidates = entries.iter().enumerate().filter(|(_, item)| {
            if entry.0.is_empty() {
                **item == entry
            } else {
                item.0.to_lowercase() == entry.0.to_lowercase()
            }
        });
        let Some((selected, original)) = candidates.next() else {
            return Err("Item is no longer available".into());
        };
        if original != &entry || candidates.next().is_some() {
            return Err("Collection changed or entry is ambiguous. Refresh and retry.".into());
        }
        app.set_mode(mode)?;
        *self = Self {
            mode: mode.into(),
            demo: app.demo,
            card: app
                .options
                .get("_card")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned(),
            entries,
            selected,
            from_root: true,
            ..Default::default()
        };
        self.begin(Some(entry));
        Ok(())
    }

    pub(crate) fn editing(&self) -> bool {
        self.draft.is_some() || self.prompt.is_some() || self.confirm.is_some()
    }

    pub(crate) fn finished_root_edit(&self) -> bool {
        self.from_root && self.draft.is_none()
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
                    self.draft = Some(snippet::draft(&self.entries, crate::deck::SAMPLE.into()));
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
                    if self.picker {
                        self.apps.start(app, &self.browser);
                    }
                    self.hover = card.ends_with("-hover");
                }
                _ => {}
            }
        }
    }
    pub fn back(&mut self) -> bool {
        if self.prompt.take().is_some() {
            self.focus = true;
            return true;
        }
        if self.actions {
            self.actions = false;
        } else if self.confirm.take().is_some() {
            return true;
        } else if self.picker {
            self.picker = false;
            self.hover = false;
            self.apps.close();
            return true;
        } else if self.draft.take().is_some() {
            self.original = None;
            self.notice.clear();
            if self.from_root {
                return false;
            }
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
        self.focus_form = true;
        self.review_focus = None;
        self.browser.clear();
        self.apps = Default::default();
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
        let draft = self.draft.as_ref().ok_or("No item selected")?;
        productivity::editor::commit_with_browser(
            config,
            &self.mode,
            self.original.as_ref(),
            (!remove).then_some(draft),
            if self.mode == "quicklinks" {
                self.apps.revision(&self.browser)
            } else {
                None
            },
        )
    }
    fn expanded(&self, config: &Path) -> Result<String, String> {
        if self.demo {
            return Err("Activation disabled in demo".into());
        }
        let original = self.original.as_ref().ok_or("Save the entry first")?;
        if self.draft.as_ref() != Some(original) {
            return Err("Save changes first".into());
        }
        let fields = self
            .fields
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        productivity::editor::resolve(config, &self.mode, original, &self.query, &fields)
    }
    fn form(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let config = app.home.join("config");
        let link = self.mode == "quicklinks";
        let creating = self.original.is_none();
        if ui
            .button(if self.from_clipboard {
                "Back to clipboard"
            } else {
                "Back to list"
            })
            .clicked()
        {
            self.back();
            return;
        }
        if link {
            if let Err(reason) = self
                .apps
                .load(app, self.original.as_ref(), &mut self.browser)
            {
                ui.label(reason);
                return;
            }
            if self.picker {
                if self.apps.draw(ui, &mut self.browser, self.hover) {
                    self.picker = false;
                    self.hover = false;
                }
                return;
            }
        }
        if let Some(remove) = self.confirm {
            ui.label(if remove {
                "Remove this saved entry?"
            } else {
                "Save this entry?"
            });
            if let Some((key, title, _)) = if remove { &self.original } else { &self.draft } {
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
                            if updated.set_mode(&app.mode).is_ok() {
                                *app = updated;
                            }
                            if self.from_clipboard {
                                *self = Self::default();
                                ui.ctx().request_repaint();
                                return;
                            }
                            let from_root = self.from_root;
                            let saved = self.draft.take().filter(|_| !remove);
                            self.load(app);
                            self.from_root = from_root;
                            if let Some(entry) = saved {
                                self.reveal_saved(&entry);
                            }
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
        let edit = !self.demo;
        let (ids, save) = fields::route(
            ui,
            edit,
            link,
            creating,
            std::mem::take(&mut self.focus_form),
            self.review_focus.take(),
            [key, title, body],
        );
        ui.horizontal(|ui| {
            ui.label(if link || self.demo {
                "Keyword"
            } else {
                "Keyword (optional)"
            });
            ui.add_enabled(
                edit,
                egui::TextEdit::singleline(key)
                    .id(ids[0])
                    .lock_focus(true)
                    .desired_width(110.),
            );
            ui.label("Title");
            ui.add_enabled(
                edit,
                egui::TextEdit::singleline(title)
                    .id(ids[1])
                    .lock_focus(true)
                    .desired_width(f32::INFINITY),
            );
        });
        ui.label(if link { "URL template" } else { "Snippet text" });
        ui.add_enabled(
            edit,
            egui::TextEdit::multiline(body)
                .id(ids[2])
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .desired_rows(if link { 2 } else { 4 }),
        );
        if link {
            ui.horizontal(|ui| {
                ui.label("Open with");
                if self.apps.button(ui, ids[3], &self.browser) {
                    self.apps.start(app, &self.browser);
                    self.picker = true;
                    ui.ctx().request_repaint();
                }
                if self.demo && creating {
                    ui.weak("From Brave Browser");
                }
            });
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
        let ready = !self.demo
            && !creating
            && self.draft == self.original
            && !self.apps.changed(&self.browser);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(edit, egui::Button::new("Save")).clicked() || save {
                self.review_focus = ui.memory(|m| m.focused()).filter(|id| ids.contains(id));
                self.confirm = Some(false);
            }
            if ui
                .add_enabled(edit && !creating, egui::Button::new("Remove"))
                .clicked()
            {
                self.review_focus = ui.memory(|m| m.focused()).filter(|id| ids.contains(id));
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
                self.notice = match self.expanded(&config).and_then(|url| {
                    productivity::editor::browser::open(
                        app,
                        &self.original.as_ref().unwrap().0,
                        &url,
                    )
                }) {
                    Ok(()) => "Opened".into(),
                    Err(e) => e,
                };
            }
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let navigation = self.navigation_filter.take();
        let fixture = app
            .options
            .get("_card")
            .and_then(|s| s.as_str())
            .unwrap_or_default();
        if !self.clipboard_active()
            && (self.mode != app.mode
                || self.demo != app.demo
                || (app.demo && self.card != fixture))
        {
            self.load(app);
        }
        // A navigation filter wins over a capture fixture. Clear any
        // pending confirmation, but preserve a same-collection draft and
        // return to the filtered list when the user dismisses the form.
        let fixture = if self.demo {
            app.options.remove("_collection_query")
        } else {
            None
        };
        if let Some(filter) = navigation {
            self.filter = filter;
            self.first = 0;
            self.selected = 0;
            self.actions = false;
            self.confirm = None;
            self.focus = true;
            self.menu_index = 0;
        } else if let Some(serde_json::Value::String(query)) = fixture {
            self.filter = query.chars().take(1024).collect();
            self.first = 0;
            self.selected = 0;
            self.actions = false;
        }
        if self.prompt.is_some() {
            self.arguments(ui, app);
            return;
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
    fn explicit_search_wins_over_a_completed_return_to_root() {
        let mut editor = Editor {
            from_root: true,
            ..Default::default()
        };
        assert!(editor.finished_root_edit());
        editor.navigation_filter("incoming".into());
        assert!(!editor.finished_root_edit());
        assert_eq!(editor.navigation_filter.as_deref(), Some("incoming"));
    }

    #[test]
    fn create_link_preserves_same_view_edits_and_never_carries_clipboard_text() {
        let mut app = Launcher::new(Default::default(), true);
        let mut editor = Editor::default();
        app.mode = "clipboard".into();
        editor.stage_clipboard_text(&app, "isolated demo".into());
        editor.confirm = Some(false);
        editor.navigation_clipboard();
        assert!(editor.clipboard_active() && editor.confirm.is_none());
        assert_eq!(editor.draft.as_ref().unwrap().2, "isolated demo");

        app.mode = "snippets".into();
        editor.navigation_create(&app);
        editor.retain_for(&app, true);
        assert!(!editor.clipboard_active());
        assert_eq!(editor.draft, Some(Entry::default()));
        editor.draft.as_mut().unwrap().2 = "unfinished".into();
        editor.confirm = Some(true);
        editor.navigation_create(&app);
        assert!(editor.editing() && editor.confirm.is_none());
        assert_eq!(editor.draft.as_ref().unwrap().2, "unfinished");
        assert!(editor.back());
        assert!(!editor.editing());
    }

    #[test]
    fn navigation_keeps_collection_search_under_drafts_and_drops_old_reviews() {
        let mut app = Launcher::new(Default::default(), true);
        let mut editor = Editor::default();
        let ctx = egui::Context::default();
        let show = |editor: &mut Editor, app: &mut Launcher| {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, app));
            });
        };
        app.mode = "clipboard".into();
        editor.stage_clipboard_text(&app, "temporary demo text".into());
        for mode in ["snippets", "quicklinks"] {
            app.mode = mode.into();
            app.options
                .insert("_collection_query".into(), "fixture".into());
            editor.navigation_filter("incoming".into());
            editor.retain_for(&app, true);
            show(&mut editor, &mut app);
            show(&mut editor, &mut app);
            assert_eq!(editor.filter, "incoming");
            assert!(!editor.clipboard_active() && editor.draft.is_none());
            editor.begin(None);
            editor.draft.as_mut().unwrap().1 = "Unsaved demo title".into();
            editor.confirm = Some(false);
            editor.from_root = true;
            editor.navigation_filter("different".into());
            show(&mut editor, &mut app);
            assert_eq!(editor.draft.as_ref().unwrap().1, "Unsaved demo title");
            assert!(editor.confirm.is_none() && !editor.actions);
            assert!(editor.back());
            assert_eq!(editor.filter, "different");
        }
    }

    #[test]
    fn root_edit_requires_the_saved_template_and_keeps_demo_read_only() {
        let mut app = Launcher::new(Default::default(), true);
        let mut editor = Editor::default();
        let source = app
            .preference_rows()
            .iter()
            .find(|r| r.kind == "quicklink" && r.detail == "gh")
            .unwrap()
            .clone();
        let changed = silex::Row {
            action: silex::Action::Open("https://example.test/stale".into()),
            ..source.clone()
        };
        assert!(editor.edit_result(&mut app, &changed).is_err());
        assert_eq!(app.mode, "root");
        editor.edit_result(&mut app, &source).unwrap();
        assert!(editor.demo);
        assert!(editor.draft.as_ref().unwrap().2.contains("{query}"));
        assert!(!editor.back());
        assert!(editor.finished_root_edit());

        let (detail, title, text) = productivity::starter_snippets().remove(0);
        let item = silex::Row {
            kind: "snippet",
            key: String::new(),
            detail,
            title,
            action: silex::Action::Copy(text.clone()),
        };
        editor.edit_result(&mut app, &item).unwrap();
        assert_eq!(app.mode, "snippets");
        assert_eq!(editor.original.unwrap().2, text);
    }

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
    fn manual_snippets_are_selected_by_their_saved_values() {
        let config =
            std::env::temp_dir().join(format!("silex-manual-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&config).unwrap();
        let mut editor = Editor {
            mode: "snippets".into(),
            ..Editor::default()
        };
        for title in ["First", "Second"] {
            editor.begin(None);
            editor.draft = Some((String::new(), title.into(), title.into()));
            editor.commit(&config, false).unwrap();
        }
        let selected = list(&config, "snippets", false).unwrap().remove(1);
        editor.begin(Some(selected));
        assert_eq!(editor.expanded(&config).unwrap(), "Second");
        editor.draft.as_mut().unwrap().0 = "🙂".repeat(20);
        editor.commit(&config, false).unwrap();
        assert!(editor.commit(&config, true).is_err());
        editor.begin(editor.draft.clone());
        editor.commit(&config, true).unwrap();
        assert_eq!(
            list(&config, "snippets", false).unwrap(),
            vec![(String::new(), "First".into(), "First".into())]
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
        assert_eq!(
            search::filter(&panel.entries, ";date", false).first(),
            Some(&0)
        );
        panel.begin(Some(panel.entries[0].clone()));
        assert!(panel.commit(Path::new("."), false).is_err());
        assert!(panel.expanded(Path::new(".")).is_err());
    }
}
