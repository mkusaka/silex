//! Preview and confirm a local launcher export using the CLI migration rules.
use eframe::egui;
use serde_json::Value;
use silex::{Launcher, migration};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct ImportPanel {
    path: String,
    preview: Option<Preview>,
    confirmed: bool,
    message: String,
}

// The report deliberately omits bodies and URLs. Compare the input bytes too
// so editing an omitted field invalidates the review.
#[derive(PartialEq)]
struct Preview {
    home: PathBuf,
    source: Vec<(PathBuf, Vec<u8>)>,
    report: Value,
}

fn snapshot(path: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let mut paths = Vec::new();
    if path.is_dir() {
        for entry in fs::read_dir(path).map_err(|_| "Cannot read collection")? {
            let file = entry.map_err(|_| "Cannot list collection")?.path();
            if file.extension().is_some_and(|s| s == "json") {
                paths.push(file);
                if paths.len() > 4096 {
                    return Err("Too many collection files".into());
                }
            }
        }
        paths.sort();
        let info = path.join("info.plist");
        if info.exists() {
            paths.push(info);
        }
    } else {
        paths.push(path.to_owned());
    }
    let mut remaining = if path.is_dir() {
        1024 * 1024
    } else {
        8 * 1024 * 1024
    };
    let mut files = Vec::new();
    for file in paths {
        if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err("Choose a regular file or extracted collection".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(&file)
            .and_then(|f| f.take(remaining + 1).read_to_end(&mut bytes))
            .map_err(|_| "Cannot read export")?;
        remaining = remaining
            .checked_sub(bytes.len() as u64)
            .ok_or("Export exceeds review size limit")?;
        files.push((file, bytes));
    }
    Ok(files)
}

fn report(path: &str, home: &Path, flag: &str) -> Result<Value, String> {
    let json = migration::cli(&[path.into(), flag.into()], &home.join("config"))?;
    serde_json::from_str(&json).map_err(|_| "Invalid import response".into())
}

impl Preview {
    fn read(path: &str, app: &Launcher) -> Result<Self, String> {
        if app.demo {
            return Err("Import is disabled in demo mode".into());
        }
        let source = snapshot(Path::new(path))?;
        Ok(Self {
            home: app.home.clone(),
            source,
            report: report(path, &app.home, "--dry-run")?,
        })
    }

    fn accepted(&self) -> &[Value] {
        self.report["accepted"]
            .as_array()
            .map_or(&[], Vec::as_slice)
    }

    fn skipped(&self) -> &[Value] {
        self.report["skipped"].as_array().map_or(&[], Vec::as_slice)
    }
}

fn label(value: &Value) -> String {
    let mut chars = value
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control());
    let mut text: String = chars.by_ref().take(64).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

impl ImportPanel {
    fn review(&mut self, app: &Launcher) {
        self.confirmed = false;
        self.preview = None;
        self.message.clear();
        match Preview::read(&self.path, app) {
            Ok(preview) => self.preview = Some(preview),
            Err(error) => self.message = error,
        }
    }

    fn apply(&mut self, app: &mut Launcher) -> Result<String, String> {
        if app.demo || !std::mem::take(&mut self.confirmed) {
            return Err("Confirm the preview first".into());
        }
        let preview = self.preview.take().ok_or("Preview the file first")?;
        if preview.accepted().is_empty() || preview != Preview::read(&self.path, app)? {
            return Err("Export or conflicts changed. Preview again.".into());
        }
        let result = report(&self.path, &app.home, "--apply");
        // A failed mixed import can still have committed its first collection.
        let mode = app.mode.clone();
        *app = Launcher::new(app.home.clone(), false);
        app.mode = mode;
        let applied = result?;
        let count = applied["accepted"].as_array().map_or(0, Vec::len);
        self.path.clear();
        Ok(format!("Imported {count} entries."))
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        ui.heading("Import snippets and quicklinks");
        if app.demo {
            *self = Self::default();
            ui.label("Import is disabled in demo mode. No local files are read.");
            return;
        }
        ui.label("Choose a local JSON, CSV, TSV, YAML, plist, TextExpander or Alfred export.");
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.path)
                .hint_text("Export path")
                .char_limit(4096)
                .desired_width(f32::INFINITY),
        );
        if response.changed() {
            self.confirmed = false;
            self.preview = None;
            self.message.clear();
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.path.is_empty(), egui::Button::new("Preview"))
                .clicked()
            {
                self.review(app);
            }
            if ui.button("Clear").clicked() {
                *self = Self::default();
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        let Some(preview) = &self.preview else { return };
        let accepted = preview.accepted();
        let skipped = preview.skipped();
        ui.label(format!(
            "{} ready · {} skipped · bodies and URLs hidden",
            accepted.len(),
            skipped.len()
        ));
        if !accepted.is_empty() {
            let mut apply = false;
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.confirmed, "Append all ready entries");
                apply = ui
                    .add_enabled(self.confirmed, egui::Button::new("Confirm import"))
                    .clicked();
            });
            if apply {
                self.message = self.apply(app).unwrap_or_else(|e| e);
                return;
            }
        }
        ui.separator();
        let height = ui.text_style_height(&egui::TextStyle::Body);
        egui::ScrollArea::vertical().show_rows(
            ui,
            height,
            accepted.len() + skipped.len(),
            |ui, rows| {
                for i in rows {
                    let text = if let Some(item) = accepted.get(i) {
                        format!(
                            "#{} · {} · {} · {}",
                            item["row"],
                            label(&item["kind"]),
                            label(&item["title"]),
                            label(&item["keyword"])
                        )
                    } else {
                        let item = &skipped[i - accepted.len()];
                        format!("#{} · Skipped · {}", item["row"], label(&item["reason"]))
                    };
                    ui.add(egui::Label::new(text).truncate());
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, RawInput, Rect, Shape, Vec2};

    const RAYCAST: &str = r#"{"snippets":[{"name":"Demo greeting","keyword":"zx42","text":"Original"},{"name":"Duplicate","keyword":"zx42","text":"Skipped"}]}"#;

    struct Fixture {
        root: PathBuf,
        panel: ImportPanel,
        app: Launcher,
        ctx: Context,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("silex-import-panel-{name}-{}", std::process::id()));
            fs::create_dir(&root).unwrap();
            let mut app = Launcher::new(root.clone(), true);
            app.demo = false;
            app.mode = "import".into();
            let panel = ImportPanel {
                path: root.join("export.json").to_string_lossy().into_owned(),
                ..Default::default()
            };
            Self {
                root,
                panel,
                app,
                ctx: Context::default(),
            }
        }
        fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
            self.ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Default::default(),
                        Vec2::new(750., 460.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| self.panel.show(ui, &mut self.app));
                },
            )
        }
        fn click(&mut self, name: &str) {
            self.frame(vec![]);
            let output = self.frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == name => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {name}"));
            for pressed in [true, false] {
                self.frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
        }
    }

    #[test]
    fn preview_confirm_apply_and_reload() {
        let mut f = Fixture::new("clicks");
        fs::write(&f.panel.path, RAYCAST).unwrap();
        f.click("Preview");
        let report = f.panel.preview.as_ref().unwrap();
        assert_eq!(report.accepted().len(), 1);
        assert_eq!(report.skipped().len(), 1);
        assert!(!report.report.to_string().contains("Original"));
        f.click("Confirm import");
        assert!(!f.root.join("config").exists());
        f.click("Append all ready entries");
        f.click("Confirm import");
        assert!(f.panel.preview.is_none());
        assert!(f.panel.path.is_empty());
        assert_eq!(f.app.mode, "import");
        assert!(
            f.app
                .preference_rows()
                .iter()
                .any(|r| r.title == "Demo greeting")
        );
        assert!(
            fs::read_to_string(f.root.join("config/snippets.tsv"))
                .unwrap()
                .contains("Original")
        );
    }

    #[test]
    fn rejects_body_only_edits_and_new_conflicts() {
        let mut f = Fixture::new("changed");
        fs::write(&f.panel.path, RAYCAST).unwrap();
        f.panel.review(&f.app);
        f.panel.confirmed = true;
        fs::write(&f.panel.path, RAYCAST.replace("Original", "Modified")).unwrap();
        assert!(f.panel.apply(&mut f.app).is_err());
        assert!(!f.root.join("config").exists());
        f.panel.review(&f.app);
        f.panel.confirmed = true;
        report(&f.panel.path, &f.root, "--apply").unwrap();
        assert!(f.panel.apply(&mut f.app).is_err());
        assert!(!f.panel.confirmed);
        assert!(f.panel.preview.is_none());
    }

    #[test]
    fn alfred_affix_changes_clear_review_and_demo_never_reads() {
        let mut f = Fixture::new("alfred");
        f.panel.path = f.root.to_string_lossy().into_owned();
        fs::write(
            f.root.join("row.json"),
            r#"{"alfredsnippet":{"name":"Sample","keyword":"hi","snippet":"Hello"}}"#,
        )
        .unwrap();
        f.panel.review(&f.app);
        assert_eq!(f.panel.preview.as_ref().unwrap().accepted().len(), 1);
        fs::write(
            f.root.join("info.plist"),
            "<plist><dict><key>snippetkeywordprefix</key><string>;</string></dict></plist>",
        )
        .unwrap();
        f.panel.confirmed = true;
        assert!(f.panel.apply(&mut f.app).is_err());
        f.app.demo = true;
        f.panel.review(&f.app);
        assert!(f.panel.preview.is_none());
        assert!(f.panel.message.contains("disabled"));
        f.frame(vec![]);
        assert!(f.panel.path.is_empty());
        assert!(!f.root.join("config").exists());
        assert_eq!(label(&Value::String("東".repeat(200))).chars().count(), 65);
    }
}
