//! Editing and activation share the same profile-backed template implementation as the CLI.
use eframe::egui::{self, RichText};
use silex::{Launcher, productivity};
use std::path::Path;

type Entry = (String, String, String);
#[derive(Default)]
pub struct Editor {
    mode: String,
    demo: bool,
    entries: Vec<Entry>,
    filter: String,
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
            productivity::builtins()
        } else {
            vec![
                (";hello".into(), "Welcome".into(), "Hello from Silex".into()),
                (";date".into(), "Current date".into(), "{date}".into()),
            ]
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
    pub fn create(&mut self, app: &Launcher) {
        self.load(app);
        self.begin(None);
    }
    fn load(&mut self, app: &Launcher) {
        *self = Self {
            mode: app.mode.clone(),
            demo: app.demo,
            ..Self::default()
        };
        match list(&app.home.join("config"), &self.mode, self.demo) {
            Ok(entries) => self.entries = entries,
            Err(e) => self.notice = e,
        }
    }
    fn begin(&mut self, row: Option<Entry>) {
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
    fn browse(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.demo, egui::Button::new("New"))
                .clicked()
            {
                self.begin(None);
            }
            if ui.button("Refresh").clicked() {
                self.load(app);
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(f32::INFINITY)
                    .hint_text("Filter title, keyword or value"),
            );
        });
        let filter = self.filter.to_lowercase();
        let mut selected = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut any = false;
            for (i, row) in self.entries.iter().enumerate() {
                if !matches_filter(row, &filter) {
                    continue;
                }
                any = true;
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.monospace(if row.0.is_empty() { "—" } else { &row.0 });
                        if ui
                            .add(egui::Button::new(RichText::new(&row.1).strong()).truncate())
                            .clicked()
                        {
                            selected = Some(row.clone());
                        }
                        let brief = row
                            .2
                            .chars()
                            .take(90)
                            .collect::<String>()
                            .replace(['\n', '\t', '\r'], " ");
                        ui.add(egui::Label::new(RichText::new(brief).weak()).truncate());
                    });
                });
            }
            if !any {
                ui.weak("No matching items");
            }
        });
        if let Some(row) = selected {
            self.begin(Some(row));
        }
    }

    fn form(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let config = app.home.join("config");
        let link = self.mode == "quicklinks";
        let creating = self.original.is_none();
        if ui.button("Back to list").clicked() {
            self.draft = None;
            self.original = None;
            self.notice.clear();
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
        if self.mode != app.mode || self.demo != app.demo {
            self.load(app);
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
        if self.draft.is_none() {
            self.browse(ui, app);
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| self.form(ui, app));
        }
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
    fn demo_read_only() {
        let mut app = Launcher::new(std::path::PathBuf::new(), true);
        app.mode = "snippets".into();
        let mut panel = Editor::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
        });
        assert!(matches_filter(&panel.entries[0], "welcome ;hello"));
        panel.begin(Some(panel.entries[0].clone()));
        assert!(panel.commit(Path::new("."), false).is_err());
        assert!(panel.expanded(Path::new(".")).is_err());
    }
}
