//! Item shortcut assignment is an explicit edit. Recorder input is scoped to this panel.
use super::{Launcher, egui};
use silex::settings::bindings::{self, Bindings};

#[derive(Default)]
pub(super) struct ItemShortcuts {
    saved: Bindings,
    filter: String,
    selected: String,
    draft: String,
    message: String,
    transfer: Option<String>,
    recording: bool,
}

// Missing application IDs can contain absolute paths. Keep those out of labels and filters.
pub(super) fn unavailable(key: &str) -> String {
    let name = key
        .strip_prefix("app:")
        .and_then(|path| path.rsplit(['/', '\\']).next())
        .map(|file| file.strip_suffix(".app").unwrap_or(file))
        .filter(|name| !name.is_empty() && !name.chars().any(char::is_control))
        .unwrap_or("Item");
    format!("Unavailable · {name}")
}

fn matches_filter(label: &str, alias: &str, key: &str, terms: &[&str]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let kind = if key.starts_with("app:") {
        "app"
    } else {
        "command"
    };
    let haystack = format!(
        "{} {} {kind} hotkeys shortcut keybind",
        label.to_lowercase(),
        alias.to_lowercase()
    );
    terms.iter().all(|term| haystack.contains(term))
}

fn chord(key: egui::Key, m: egui::Modifiers) -> String {
    let mut parts = Vec::new();
    if m.ctrl {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    if m.mac_cmd {
        parts.push("Super");
    }
    use egui::Key;
    let label = match key {
        Key::Minus => "-",
        Key::Equals | Key::Plus => "=",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Quote => "'",
        Key::Semicolon | Key::Colon => ";",
        Key::Slash | Key::Questionmark => "/",
        Key::Backslash | Key::Pipe => "\\",
        Key::Backtick => "`",
        Key::OpenBracket | Key::OpenCurlyBracket => "[",
        Key::CloseBracket | Key::CloseCurlyBracket => "]",
        Key::Exclamationmark => "1",
        _ => key.name(),
    };
    parts.push(label);
    parts.join("+")
}

pub(super) fn capture(ui: &egui::Ui) -> Option<Result<String, String>> {
    ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => {
                // Option composition can mask the underlying key on macOS.
                let key = if cfg!(target_os = "macos")
                    && modifiers.alt
                    && !modifiers.ctrl
                    && !modifiers.mac_cmd
                {
                    physical_key.unwrap_or(*key)
                } else {
                    *key
                };
                Some(bindings::recorded(&chord(key, *modifiers)))
            }
            _ => None,
        })
    })
}

impl ItemShortcuts {
    pub(super) fn editing(&self) -> bool {
        self.recording || self.transfer.is_some()
    }

    pub(super) fn cancel_recording(&mut self) -> bool {
        let active = std::mem::take(&mut self.recording);
        if active {
            self.message.clear();
        }
        active
    }
    pub(super) fn open(&mut self, app: &Launcher, selection: &str) {
        self.filter.clear();
        self.message.clear();
        if !app.demo {
            match bindings::load(&app.home.join("config")) {
                Ok(saved) => self.saved = saved,
                Err(e) => {
                    self.saved.clear();
                    self.message = e;
                }
            }
        }
        self.select(selection);
    }
    fn select(&mut self, key: &str) {
        self.selected = key.to_owned();
        self.draft = self.saved.get(key).cloned().unwrap_or_default();
        self.transfer = None;
        self.recording = false;
    }
    pub(super) fn example(&mut self, name: &str) {
        self.saved.clear();
        if name != "hotkeys-empty" {
            self.saved
                .insert("command:clipboard".into(), "Ctrl+Shift+V".into());
            self.saved
                .insert("command:emoji".into(), "Ctrl+Shift+E".into());
        }
        self.select("command:clipboard");
        if matches!(
            name,
            "hotkeys-filter" | "hotkeys-replace" | "hotkeys-held" | "hotkeys-missing"
        ) {
            self.saved
                .insert("app:Orbit.app".into(), "Ctrl+Alt+Shift+Super+O".into());
        }
        match name {
            "hotkeys-conflict" => {
                self.saved
                    .insert("command:windows".into(), "Ctrl+Shift+V".into());
                self.saved
                    .insert("command:emoji".into(), "Ctrl+Alt+Space".into());
                self.select("command:emoji");
                self.message =
                    "Emoji conflicts with Summon. Switch Window conflicts with Clipboard.".into();
            }
            "hotkeys-replace" => {
                self.draft = "Ctrl+Alt+Shift+Super+O".into();
                self.transfer = Some("app:Orbit.app".into());
                self.message = "Transfer the shortcut from Orbit?".into();
            }
            "hotkeys-held" => {
                self.draft = "Ctrl+Alt+Shift+Super".into();
                self.recording = true;
            }
            "hotkeys-filter" => self.filter = "orbit".into(),
            "hotkeys-missing" => self.select("app:Orbit.app"),
            "hotkeys-actions" => self.message = "Change or remove the shortcut".into(),
            "hotkeys-change" => self.recording = true,
            "hotkey" => {
                self.recording = true;
                self.draft.clear();
            }
            _ => {}
        }
    }
    fn change(&mut self, app: &Launcher, remove: bool) -> Result<(), String> {
        let key = &self.selected;
        self.recording = false;
        if !remove && bindings::target(app, key).is_none() {
            return Err("Item unavailable".into());
        }
        let raw = (!remove).then_some(self.draft.as_str());
        if let Some(raw) = raw {
            let spec = bindings::canonical(raw)?;
            if let Some((owner, _)) = self.saved.iter().find(|(id, v)| *id != key && **v == spec)
                && self.transfer.as_ref() != Some(owner)
            {
                self.transfer = Some(owner.clone());
                let label = bindings::target(app, owner).map_or("another item", |row| &row.title);
                return Err(format!("Already used by {label}. Transfer this shortcut?"));
            }
        }
        if app.demo {
            bindings::update(
                &mut self.saved,
                key,
                raw,
                self.transfer.as_deref(),
                "Ctrl+Alt+Space",
            )?;
        } else {
            self.saved = bindings::save(
                &app.home.join("config"),
                &self.saved,
                key,
                raw,
                self.transfer.as_deref(),
            )?;
        }
        self.transfer = None;
        self.draft = self.saved.get(key).cloned().unwrap_or_default();
        Ok(())
    }
    pub(super) fn remove_saved(&mut self, app: &Launcher, key: &str) -> Result<(), String> {
        if !self.saved.contains_key(key) {
            return Err("Shortcut changed. Reload before editing".into());
        }
        self.select(key);
        self.change(app, true)
    }

    pub(super) fn saved_rows(
        &self,
        app: &Launcher,
        terms: &[&str],
    ) -> Vec<(String, String, String)> {
        let mut rows = Vec::new();
        for (key, binding) in &self.saved {
            let name =
                bindings::target(app, key).map_or_else(|| unavailable(key), |r| r.title.clone());
            let alias = app.profile.aliases().get(key).map_or("", String::as_str);
            if terms.is_empty() || matches_filter(&format!("{name} {binding}"), alias, key, terms) {
                rows.push((key.clone(), name, binding.clone()));
            }
        }
        rows.sort_by_cached_key(|(_, label, _)| label.to_lowercase());
        rows
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        ui.heading("Item shortcuts");
        ui.weak(if app.demo {
            "Demo · assignments stay in memory"
        } else if cfg!(feature = "hotkeys") {
            "Assign explicitly to enable a global shortcut on next launch."
        } else {
            "This build cannot register global shortcuts."
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter by item or shortcut")
                .desired_width(f32::INFINITY),
        );
        let needle = self.filter.trim().to_lowercase();
        let terms = needle.split_whitespace().collect::<Vec<_>>();
        let mut rows = self
            .saved_rows(app, &terms)
            .into_iter()
            .map(|(key, name, binding)| (key, format!("{name}     {binding}")))
            .collect::<Vec<_>>();
        for row in app.preference_rows().iter().filter(|r| {
            bindings::eligible(r)
                && !app.profile.hidden().contains(&r.key)
                && !self.saved.contains_key(&r.key)
        }) {
            let alias = app
                .profile
                .aliases()
                .get(&row.key)
                .map_or("", String::as_str);
            if matches_filter(&row.title, alias, &row.key, &terms) {
                rows.push((row.key.clone(), row.title.clone()));
            }
        }
        if !rows.iter().any(|(key, _)| key == &self.selected) {
            self.select(rows.first().map_or("", |(key, _)| key.as_str()));
        }
        let height = ui.available_height();
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical().max_height(height).show_rows(
                &mut cols[0],
                25.,
                rows.len(),
                |ui, range| {
                    for (key, label) in &rows[range] {
                        if ui
                            .add_sized(
                                [ui.available_width(), 25.],
                                egui::Button::selectable(*key == self.selected, label).truncate(),
                            )
                            .clicked()
                        {
                            self.select(key);
                            self.message.clear();
                        }
                    }
                },
            );
            let ui = &mut cols[1];
            if self.selected.is_empty() {
                ui.weak("No matching items");
                return;
            }
            let row = bindings::target(app, &self.selected);
            ui.heading(row.map_or("Item unavailable", |r| &r.title));
            if self.saved.is_empty() {
                ui.weak("No custom shortcuts");
            }
            if self.recording {
                ui.label("Press a shortcut");
                if let Some(next) = capture(ui) {
                    match next {
                        Ok(value) => {
                            self.draft = value;
                            self.recording = false;
                            self.transfer = None;
                            self.message.clear();
                        }
                        Err(error) => self.message = error,
                    }
                }
            }
            let input = ui.add_enabled(
                !self.recording && row.is_some(),
                egui::TextEdit::singleline(&mut self.draft)
                    .hint_text("Ctrl+Shift+V")
                    .char_limit(80),
            );
            if input.changed() {
                self.transfer = None;
                self.message.clear();
            }
            ui.horizontal_wrapped(|ui| {
                if row.is_some()
                    && ui
                        .button(if self.recording {
                            "Stop recording"
                        } else {
                            "Record"
                        })
                        .clicked()
                {
                    self.recording = !self.recording;
                    self.message.clear();
                    self.transfer = None;
                }
                let assign = row.is_some()
                    && !self.recording
                    && ui
                        .button(if self.transfer.is_some() {
                            "Replace"
                        } else {
                            "Assign shortcut"
                        })
                        .clicked();
                let remove = self.saved.contains_key(&self.selected)
                    && ui.button("Remove shortcut").clicked();
                if remove || assign {
                    self.message = match self.change(app, remove) {
                        Ok(()) => if app.demo {
                            "Preview updated"
                        } else {
                            "Saved · restart to apply"
                        }
                        .into(),
                        Err(e) => e,
                    };
                }
                if self.transfer.is_some() && ui.button("Cancel").clicked() {
                    self.transfer = None;
                    self.message.clear();
                }
            });
            ui.label(&self.message);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_rows_never_search_the_directory_or_internal_id() {
        for key in [
            "app:private-marker/Orbit.app",
            r"app:private-marker\Orbit.app",
        ] {
            let label = unavailable(key);
            assert_eq!(label, "Unavailable · Orbit");
            assert!(matches_filter(
                &label,
                "Browser",
                key,
                &["orbit", "browser", "app"]
            ));
            assert!(!matches_filter(&label, "Browser", key, &["private-marker"]));
        }
        assert_eq!(unavailable("bt:private-marker"), "Unavailable · Item");
        assert!(matches_filter(
            "Clipboard Ctrl+Alt+V",
            "Paste",
            "command:clipboard",
            &["paste", "alt", "ctrl"]
        ));
    }
}
