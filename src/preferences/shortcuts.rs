//! Item shortcut assignment is an explicit edit. Recorder input is scoped to this panel.
mod root;
use super::{Launcher, egui};
use silex::settings::bindings::{self, Bindings};

#[derive(Default)]
pub(super) struct ItemShortcuts {
    saved: Bindings,
    read_only: bool,
    #[cfg(feature = "hotkeys")]
    active_summon: Option<u32>,
    #[cfg(feature = "hotkeys")]
    changed: bool,
    filter: String,
    selected: String,
    draft: String,
    message: String,
    transfer: Option<String>,
    recording: bool,
}

#[cfg(feature = "hotkeys")]
impl super::Preferences {
    /// Keep listening only while the recorder is in the visible, focused
    /// settings page. A transfer confirmation is no longer listening.
    pub(crate) fn recording_scope(&mut self, focused: bool, key_down: bool) -> (bool, bool) {
        let summon = focused && self.page == super::Page::Shortcut;
        let items = focused && self.page == super::Page::Bindings;
        self.recording &= summon;
        self.bindings.recording &= items;
        (
            self.recording || self.bindings.recording,
            key_down && (summon || items),
        )
    }

    pub(crate) fn recording_error(&mut self, error: String) {
        if self.page == super::Page::Bindings {
            self.bindings.message = error;
        } else {
            self.report(Err(error), "");
        }
    }

    pub(crate) fn active_summon(&mut self, id: u32) {
        self.bindings.active_summon = Some(id);
    }

    pub(crate) fn apply_item_edits(&mut self, apply: impl FnOnce(&Bindings) -> Result<(), String>) {
        if !std::mem::take(&mut self.bindings.changed) || self.bindings.read_only {
            return;
        }
        let result = apply(&self.bindings.saved);
        if self.page == super::Page::Bindings {
            self.bindings.message = result.err().unwrap_or_else(|| "Shortcuts updated".into());
        } else {
            self.report(result, "Shortcuts updated");
        }
    }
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
    } else if key.starts_with("snippet:") {
        "snippet"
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

fn modifier_names(m: egui::Modifiers) -> Vec<&'static str> {
    let mut parts = Vec::new();
    if m.ctrl || m.command && !m.mac_cmd && !cfg!(target_os = "macos") {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    if m.mac_cmd || m.command && !m.ctrl && cfg!(target_os = "macos") {
        parts.push("Super");
    }
    parts
}

pub(super) fn held_modifiers(ui: &mut egui::Ui) {
    let held = ui.input(|i| modifier_names(i.modifiers));
    if !held.is_empty() {
        ui.monospace(format!("{} + …", held.join(" + ")));
    }
}

fn chord(key: egui::Key, m: egui::Modifiers) -> String {
    let mut parts = modifier_names(m);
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

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Capture {
    Finish,
    Clear,
    Chord(Result<String, String>),
}

fn record_key(
    key: egui::Key,
    physical: Option<egui::Key>,
    m: egui::Modifiers,
    mac: bool,
    hyper: bool,
) -> Option<Capture> {
    use egui::Key;
    if mac && hyper && (key == Key::F18 || physical == Some(Key::F18)) {
        return None;
    }
    if m.is_none() {
        match key {
            Key::Enter | Key::Escape => return Some(Capture::Finish),
            Key::Backspace => return Some(Capture::Clear),
            _ => (),
        }
    }
    // Option composition can mask the underlying key on macOS.
    let key = if mac && m.alt && !m.ctrl && !m.mac_cmd {
        physical.unwrap_or(key)
    } else {
        key
    };
    Some(Capture::Chord(bindings::recorded(&chord(key, m))))
}

// egui-winit turns the press into Copy, Cut or Paste, but still sends a
// normal release. Remember only key identities, never clipboard contents.
#[derive(Default, Clone)]
struct RecordedKeys(Vec<egui::Key>);

impl RecordedKeys {
    fn id() -> egui::Id {
        egui::Id::new("silex-recorded-editing-keys")
    }

    fn consumed(&mut self, event: &egui::Event) -> bool {
        use egui::{Event, Key};
        let key = match event {
            Event::Copy => Key::C,
            Event::Cut => Key::X,
            Event::Paste(_) => Key::V,
            Event::Key {
                key,
                pressed: false,
                ..
            } => {
                let len = self.0.len();
                self.0.retain(|held| held != key);
                return self.0.len() != len;
            }
            Event::Key { key, .. } => *key,
            _ => return false,
        };
        self.0.contains(&key)
    }

    fn store(self, ctx: &egui::Context) {
        if !self.0.is_empty() && ctx.input(|i| i.focused) {
            ctx.data_mut(|data| data.insert_temp(Self::id(), self));
        }
    }
}

impl super::Preferences {
    /// Consume repeats and releases before launcher-local shortcuts, including
    /// the release-only fallback for primary+Shift+V with an empty clipboard.
    pub(crate) fn guard_recorded_keys(ctx: &egui::Context) {
        if let Some(mut held) =
            ctx.data_mut(|data| data.remove_temp::<RecordedKeys>(RecordedKeys::id()))
        {
            ctx.input_mut(|input| input.events.retain(|event| !held.consumed(event)));
            held.store(ctx);
        }
    }

    #[cfg(any(test, feature = "hotkeys"))]
    pub(crate) fn recorded_keys_down(ctx: &egui::Context) -> bool {
        ctx.data(|data| data.get_temp::<RecordedKeys>(RecordedKeys::id()).is_some())
    }
}

// The F18 bridge is scoped to the focused shortcut recorder. Winit reports
// the final held keys for a frame, so recover the state before its first
// transition and then consume transitions in event order.
fn f18(event: &egui::Event) -> Option<(bool, bool)> {
    match event {
        egui::Event::Key {
            key,
            physical_key,
            pressed,
            repeat,
            ..
        } if *key == egui::Key::F18 || *physical_key == Some(egui::Key::F18) => {
            Some((*pressed, *repeat))
        }
        _ => None,
    }
}

fn held_before(events: &[egui::Event], down: bool) -> bool {
    events
        .iter()
        .find_map(f18)
        .map_or(down, |(pressed, repeat)| !pressed || repeat)
}

fn hyper_modifiers(mut modifiers: egui::Modifiers, shift: bool) -> egui::Modifiers {
    modifiers.ctrl = true;
    modifiers.alt = true;
    modifiers.command = true;
    modifiers.mac_cmd = true;
    modifiers.shift |= shift;
    modifiers
}

pub(super) fn capture(ui: &egui::Ui, app: &Launcher) -> Option<Capture> {
    use egui::{Event, Key};
    let hyper = app
        .options
        .get("hyperkey.enabled")
        .is_some_and(|v| v == true);
    let mac = cfg!(target_os = "macos");
    let composing = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
        .unwrap_or(false);
    let mut held = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<RecordedKeys>(RecordedKeys::id()))
        .unwrap_or_default();
    let result = ui.input_mut(|input| {
        let mut result = (!input.focused).then_some(Capture::Finish);
        let current = input.modifiers;
        let bridge = mac && hyper && input.focused && !composing;
        let mut down = bridge && held_before(&input.events, input.key_down(Key::F18));
        let shift = app.options.get("hyperkey.shift").is_some_and(|v| v == true);
        // Capture before rendering any text field. Winit translates primary
        // C, V and X into editing events. Never treat their data as input.
        input.events.retain(|event| {
            if bridge && let Some((pressed, _)) = f18(event) {
                down = pressed;
                return false;
            }
            if held.consumed(event) {
                return false;
            }
            let sample = match event {
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => Some((*key, *physical_key, *modifiers)),
                Event::Key {
                    key: Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command => Some((Key::V, None, *modifiers)),
                Event::Copy if current.command => Some((Key::C, None, current)),
                Event::Cut if current.command => Some((Key::X, None, current)),
                Event::Paste(_) if current.command => Some((Key::V, None, current)),
                Event::Key { .. }
                | Event::Text(_)
                | Event::Copy
                | Event::Paste(_)
                | Event::Cut
                | Event::Ime(_) => None,
                _ => return true,
            };
            if let Some((key @ (Key::C | Key::V | Key::X), _, modifiers)) = sample
                && modifiers.command
                && !matches!(event, Event::Key { pressed: false, .. })
            {
                held.0.push(key);
            }
            if !composing
                && result.is_none()
                && let Some((key, physical, m)) = sample
            {
                let modifiers = if down { hyper_modifiers(m, shift) } else { m };
                result = record_key(key, physical, modifiers, mac, hyper);
            }
            false
        });
        result
    });
    held.store(ui.ctx());
    result
}

impl ItemShortcuts {
    pub(super) fn editing(&self) -> bool {
        self.recording || self.transfer.is_some()
    }

    pub(super) fn cancel_recording(&mut self) -> bool {
        let active = std::mem::take(&mut self.recording) || self.transfer.take().is_some();
        if active {
            self.message.clear();
        }
        active
    }
    pub(super) fn open(&mut self, app: &Launcher, selection: &str) {
        self.filter.clear();
        self.message.clear();
        self.read_only = false;
        if !app.demo {
            match bindings::review(&app.home.join("config")) {
                Ok((saved, read_only)) => {
                    self.saved = saved;
                    self.read_only = read_only;
                }
                Err(e) => {
                    self.saved.clear();
                    self.message = e;
                }
            }
        }
        self.select(selection);
    }
    pub(super) fn record_saved(&mut self, app: &Launcher, key: &str) {
        // Keep the snapshot that supplied the row. A concurrent edit must
        // invalidate a later removal or reassignment, even on first keypress.
        self.filter.clear();
        self.message.clear();
        self.select(key);
        self.recording =
            !self.read_only && self.saved.contains_key(key) && bindings::target(app, key).is_some();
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
        if self.read_only {
            return Err("Duplicate shortcuts · review only".into());
        }
        if !remove && bindings::target(app, key).is_none() {
            return Err("Item unavailable".into());
        }
        let raw = (!remove).then_some(self.draft.as_str());
        if let Some(raw) = raw {
            let spec = bindings::canonical(raw)?;
            #[cfg(feature = "hotkeys")]
            if let Some(active) = self.active_summon
                && spec
                    .parse::<global_hotkey::hotkey::HotKey>()
                    .is_ok_and(|key| key.id() == active)
            {
                return Err("Shortcut already used to open Silex".into());
            }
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
            #[cfg(feature = "hotkeys")]
            {
                self.changed = true;
            }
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

    fn uses_summon(&self, app: &Launcher, binding: &str) -> bool {
        if app.demo {
            return binding == "Ctrl+Alt+Space";
        }
        #[cfg(feature = "hotkeys")]
        if let Some(active) = self.active_summon {
            return binding
                .parse::<global_hotkey::hotkey::HotKey>()
                .is_ok_and(|key| key.id() == active);
        }
        false
    }

    pub(super) fn owner(&self, app: &Launcher, chord: Option<&str>) -> Option<String> {
        let (key, _) = self.saved.iter().find(|(_, binding)| {
            chord.map_or_else(
                || self.uses_summon(app, binding),
                |chord| chord == binding.as_str(),
            )
        })?;
        Some(bindings::target(app, key).map_or_else(|| unavailable(key), |r| r.title.clone()))
    }

    pub(super) fn saved_rows(
        &self,
        app: &Launcher,
        terms: &[&str],
    ) -> Vec<(String, String, String)> {
        // Resolve owners against the whole assignment list before filtering.
        let mut owners: std::collections::HashMap<_, Vec<_>> = Default::default();
        for (key, binding) in &self.saved {
            owners.entry(binding).or_default().push(key);
        }
        let mut rows = Vec::new();
        for (key, binding) in &self.saved {
            let name =
                bindings::target(app, key).map_or_else(|| unavailable(key), |r| r.title.clone());
            let alias = app.profile.aliases().get(key).map_or("", String::as_str);
            if terms.is_empty() || matches_filter(&format!("{name} {binding}"), alias, key, terms) {
                let conflict = if self.uses_summon(app, binding) {
                    Some("Summon Silex".to_owned())
                } else {
                    owners[binding]
                        .iter()
                        .copied()
                        .find(|peer| *peer != key)
                        .map(|peer| {
                            bindings::target(app, peer)
                                .map_or_else(|| unavailable(peer), |r| r.title.clone())
                        })
                };
                let label = match conflict {
                    Some(peer) => format!("{binding} · Conflict with {peer}"),
                    None => binding.clone(),
                };
                rows.push((key.clone(), name, label));
            }
        }
        rows.sort_by_cached_key(|(_, label, _)| label.to_lowercase());
        rows
    }
    fn save_binding(&mut self, app: &Launcher, remove: bool) {
        self.message = match self.change(app, remove) {
            Ok(()) => if app.demo {
                "Preview updated"
            } else {
                "Saved · requires an active shortcut listener"
            }
            .into(),
            Err(error) => error,
        };
    }

    fn recorder_input(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if !self.recording {
            if self.transfer.is_some()
                && ui.input_mut(|input| {
                    let confirm = input.events.iter().any(|event| {
                        matches!(event,egui::Event::Key {
                        key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..
                    } if modifiers.is_none())
                    });
                    confirm && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                })
            {
                self.save_binding(app, false);
            }
            return;
        }
        match capture(ui, app) {
            Some(Capture::Finish) => {
                self.cancel_recording();
            }
            Some(Capture::Clear) if self.saved.contains_key(&self.selected) => {
                self.save_binding(app, true)
            }
            Some(Capture::Clear) => self.message = "No shortcut to remove".into(),
            Some(Capture::Chord(Ok(value))) => {
                self.draft = value;
                self.recording = false;
                self.transfer = None;
                self.message.clear();
            }
            Some(Capture::Chord(Err(error))) => self.message = error,
            None => (),
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        self.recorder_input(ui, app);
        ui.heading("Item shortcuts");
        ui.weak(if app.demo {
            "Demo · assignments stay in memory"
        } else if cfg!(feature = "hotkeys") {
            "Assign a shortcut to request a global binding."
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
            if self.read_only {
                ui.weak("Duplicate shortcuts · review only. Resolve duplicate chords in item-hotkeys.json and reopen Settings.");
                return;
            }
            if self.saved.is_empty() {
                ui.weak("No custom shortcuts");
            }
            if self.recording {
                held_modifiers(ui);
                ui.label(
                    "Press a shortcut. Enter stops recording. Backspace removes the saved binding.",
                );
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
                    self.save_binding(app, remove);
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
    fn filtered_rows_resolve_conflicts_before_hiding_other_owners() {
        let app = Launcher::new(Default::default(), true);
        let mut list = ItemShortcuts::default();
        list.example("hotkeys-conflict");
        let owner = list.owner(&app, None).unwrap();
        let emoji = list.saved_rows(&app, &["emoji"]);
        assert_eq!(emoji.len(), 1);
        assert_eq!(emoji[0].1, owner);
        assert!(emoji[0].2.contains("Conflict with Summon Silex"));
        list.saved.clear();
        list.saved
            .insert("app:private-marker/Orbit.app".into(), "F13".into());
        list.saved.insert("command:clipboard".into(), "F13".into());
        let rows = list.saved_rows(&app, &["clipboard"]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].2, "F13 · Conflict with Unavailable · Orbit");
        assert!(list.saved_rows(&app, &["private-marker"]).is_empty());
    }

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
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn record(recorder: &mut ItemShortcuts, modifiers: egui::Modifiers, events: Vec<egui::Event>) {
        let app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let output = ctx.run(
            egui::RawInput {
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    recorder.recorder_input(ui, &app);
                    assert!(ui.input(|input| !input.events.iter().any(|event| matches!(
                        event,
                        egui::Event::Copy
                            | egui::Event::Cut
                            | egui::Event::Paste(_)
                            | egui::Event::Text(_)
                    ))));
                });
            },
        );
        assert!(output.platform_output.commands.is_empty());
    }

    #[test]
    fn translated_shortcuts_do_not_insert_clipboard_contents_or_change_the_filter() {
        use egui::{Event, Key, Modifiers};
        let m = Modifiers {
            ctrl: true,
            command: true,
            shift: true,
            ..Default::default()
        };
        for (event, expected) in [
            (Event::Copy, "Ctrl+Shift+C"),
            (Event::Cut, "Ctrl+Shift+X"),
            (Event::Paste("synthetic clipboard".into()), "Ctrl+Shift+V"),
            (
                Event::Key {
                    key: Key::V,
                    physical_key: Some(Key::V),
                    pressed: false,
                    repeat: false,
                    modifiers: m,
                },
                "Ctrl+Shift+V",
            ),
        ] {
            let mut recorder = ItemShortcuts::default();
            recorder.example("hotkeys-change");
            recorder.filter = "clipboard".into();
            let before = recorder.saved.clone();
            record(&mut recorder, m, vec![event, Event::Text("ignored".into())]);
            assert_eq!(recorder.draft, expected);
            assert!(!recorder.recording);
            assert_eq!(recorder.filter, "clipboard");
            assert_eq!(recorder.saved, before);
        }
    }

    #[test]
    fn f18_chords_respect_frame_order_and_keep_physical_shift() {
        use egui::{Event, Key, Modifiers};
        let press = key(Key::F18, Modifiers::NONE);
        let mut release = press.clone();
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        assert!(!held_before(&[press.clone(), release.clone()], false));
        assert!(held_before(&[release], false));
        assert!(!held_before(&[press], true));
        assert!(held_before(&[], true));
        assert!(!held_before(&[], false));
        let plain = hyper_modifiers(Modifiers::NONE, false);
        assert_eq!(modifier_names(plain), ["Ctrl", "Alt", "Super"]);
        assert_eq!(
            hyper_modifiers(Modifiers::SHIFT, false),
            hyper_modifiers(Modifiers::NONE, true)
        );
        assert!(hyper_modifiers(Modifiers::NONE, true).shift);
    }

    #[test]
    fn recorder_routes_finish_backspace_reserved_keys_and_transfer_confirmation() {
        use egui::{Key, Modifiers};
        let mut recorder = ItemShortcuts::default();
        recorder.example("hotkeys-change");
        let before = recorder.saved.clone();
        let plain = Modifiers::NONE;
        record(&mut recorder, plain, vec![key(Key::Enter, plain)]);
        assert!(!recorder.recording);
        assert_eq!(recorder.saved, before);
        recorder.recording = true;
        record(&mut recorder, plain, vec![key(Key::Backspace, plain)]);
        assert!(!recorder.recording);
        assert!(!recorder.saved.contains_key("command:clipboard"));
        recorder.recording = true;
        record(&mut recorder, plain, vec![key(Key::Backspace, plain)]);
        assert!(recorder.recording);
        assert_eq!(recorder.message, "No shortcut to remove");
        assert_eq!(record_key(Key::F18, None, plain, true, true), None);
        assert_eq!(
            record_key(Key::B, Some(Key::K), Modifiers::ALT, true, false),
            Some(Capture::Chord(Ok("Alt+K".into())))
        );

        recorder.example("hotkeys");
        recorder.draft = recorder.saved["command:emoji"].clone();
        let app = Launcher::new(Default::default(), true);
        assert!(recorder.change(&app, false).is_err());
        assert_eq!(recorder.transfer.as_deref(), Some("command:emoji"));
        record(
            &mut recorder,
            Modifiers::SHIFT,
            vec![key(Key::Enter, Modifiers::SHIFT)],
        );
        assert_eq!(recorder.saved, before);
        record(&mut recorder, plain, vec![key(Key::Enter, plain)]);
        assert_eq!(recorder.saved["command:clipboard"], "Ctrl+Shift+E");
        assert!(!recorder.saved.contains_key("command:emoji"));
    }
}

#[cfg(all(test, feature = "hotkeys"))]
#[test]
fn only_committed_item_edits_trigger_a_single_registration_update() {
    let mut preferences = super::Preferences {
        page: super::Page::Bindings,
        ..Default::default()
    };
    preferences.apply_item_edits(|_| panic!("no edit"));
    preferences
        .bindings
        .saved
        .insert("command:clipboard".into(), "Alt+K".into());
    preferences.bindings.changed = true;
    preferences.apply_item_edits(|map| {
        assert_eq!(map["command:clipboard"], "Alt+K");
        Err("Unavailable".into())
    });
    assert_eq!(preferences.bindings.message, "Unavailable");
    preferences.apply_item_edits(|_| panic!("no repeat"));
    preferences.bindings.saved.clear();
    preferences.bindings.changed = true;
    preferences.apply_item_edits(|map| {
        assert!(map.is_empty());
        Ok(())
    });
    assert_eq!(preferences.bindings.message, "Shortcuts updated");
}

#[cfg(all(test, feature = "hotkeys"))]
#[test]
fn shortcut_capture_exits_on_back_focus_loss_and_navigation() {
    use super::{Page, Preferences};
    for page in [Page::Shortcut, Page::Bindings] {
        let mut prefs = Preferences {
            page,
            ..Default::default()
        };
        let start = |p: &mut Preferences| {
            p.recording = page == Page::Shortcut;
            p.bindings.recording = page == Page::Bindings;
            assert_eq!(p.recording_scope(true, false), (true, false));
        };
        start(&mut prefs);
        assert!(prefs.back());
        assert_eq!(prefs.recording_scope(true, false), (false, false));
        start(&mut prefs);
        assert_eq!(prefs.recording_scope(false, true), (false, false));
        assert_eq!(prefs.recording_scope(true, false), (false, false));
        start(&mut prefs);
        prefs.page = Page::Overview;
        assert_eq!(prefs.recording_scope(true, true), (false, false));
        prefs.page = page;
        assert_eq!(prefs.recording_scope(true, false), (false, false));
    }
}

#[test]
fn translated_shortcuts_consume_repeats_and_release_without_replaying_commands() {
    use super::Preferences;
    use egui::{Event, Key, Modifiers};
    let app = Launcher::new(Default::default(), true);
    let modifiers = Modifiers {
        ctrl: true,
        command: true,
        shift: true,
        ..Default::default()
    };
    for (key, event) in [
        (Key::C, Event::Copy),
        (Key::X, Event::Cut),
        (Key::V, Event::Paste("synthetic".into())),
    ] {
        let ctx = egui::Context::default();
        let mut result = None;
        let frame = |events| egui::RawInput {
            modifiers,
            events,
            ..Default::default()
        };
        let _ = ctx.run(frame(vec![event.clone()]), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if result.is_none() {
                    result = capture(ui, &app);
                }
            });
        });
        assert!(matches!(result, Some(Capture::Chord(Ok(_)))));
        assert!(Preferences::recorded_keys_down(&ctx));
        let release = Event::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers,
        };
        let _ = ctx.run(frame(vec![event.clone(), release]), |ctx| {
            Preferences::guard_recorded_keys(ctx);
            assert!(ctx.input(|i| i.events.is_empty()));
        });
        assert!(!Preferences::recorded_keys_down(&ctx));
        let mut passed = false;
        let _ = ctx.run(frame(vec![event]), |ctx| {
            Preferences::guard_recorded_keys(ctx);
            passed |= ctx.input(|i| !i.events.is_empty());
        });
        assert!(passed);
    }
}
