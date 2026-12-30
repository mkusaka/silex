//! Settings tabs, typed preference editors and deterministic demo subviews.
mod presets;
use super::{Launcher, Page, Preferences, egui};
use crate::desktop::navigation;
use crate::startup::SETTINGS_TABS;
use serde_json::{Value, json};
use silex::settings::{ignored, registry};

#[derive(Default)]
pub(super) struct Nav {
    tab: usize,
    needle: String,
    row: usize,
    viewport: navigation::Page,
    key: String,
    draft: Value,
    entry: String,
    example: String,
    loaded: bool,
    focus: bool,
    reset_scroll: bool,
    selected_binding: Option<String>,
    presets: Option<usize>,
    preset_target: bool,
    summon: std::sync::OnceLock<Option<SummonOverride>>,
    stepper: super::stepper::Stepper,
}

// An explicit choice can equal the platform default. Compare both saved
// sources before clearing them, without looking up a native shortcut.
#[derive(PartialEq)]
struct SummonOverride {
    typed: Option<String>,
    legacy: String,
}

impl SummonOverride {
    fn label(&self) -> String {
        if let Some(portable) = &self.typed {
            return portable.chars().take(25).collect();
        }
        let legacy = self.legacy.trim();
        if legacy != "default"
            && let Ok(chord) = silex::settings::shortcut(legacy)
        {
            return chord.chars().take(25).collect();
        }
        "Custom".into()
    }

    fn read(app: &Launcher) -> Option<Self> {
        if app.demo {
            return None;
        }
        let config = app.home.join("config");
        let settings = registry::overrides(&config).ok()?;
        let typed = settings
            .get("summon_hotkey")
            .and_then(Value::as_str)
            .filter(|key| *key != "auto")
            .map(str::to_owned);
        let legacy = match std::fs::read_to_string(config.join("hotkey.txt")) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return None,
        };
        (typed.is_some() || !legacy.trim().is_empty()).then_some(Self { typed, legacy })
    }
}

fn summon_row(key: &str) -> bool {
    matches!(key, "Shortcut" | "summon_hotkey")
}

fn section(key: &str) -> usize {
    match key.split('.').next().unwrap_or_default() {
        "search" => 1,
        "appearance" | "accent" | "ui_scale" | "default_panel" | "app_icon" | "app_icon_thread"
        | "glass" => 2,
        "summon_hotkey" | "cmd_tab_switcher" | "hyperkey" => 3,
        "clipboard" => 4,
        "extensions" | "snippets" => 5,
        "opencode" => 6,
        "screen_share_private" => 7,
        "auto_updates" => 8,
        "labs" => 9,
        _ => 0,
    }
}
fn title(raw: &str) -> String {
    if raw == "screen_share_private" {
        return "Hide from Screen Share".into();
    }
    if raw == "opencode" {
        return "OpenCode".into();
    }
    raw.split(['.', '_', '-'])
        .map(|word| match word {
            "ai" | "ui" | "url" => word.to_uppercase(),
            "opencode" => "OpenCode".into(),
            _ => {
                let mut word = word.chars();
                word.next()
                    .map(|c| c.to_uppercase().collect::<String>() + word.as_str())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn specs(key: &str) -> Option<&'static Value> {
    registry::specs().iter().find(|r| r["key"] == key)
}
fn current(app: &Launcher, key: &str) -> Value {
    app.options
        .get(key)
        .cloned()
        .or_else(|| specs(key).map(|r| r["default"].clone()))
        .unwrap_or_default()
}
fn choice(key: &str, value: &str, windows: bool) -> String {
    match (key, value) {
        ("clipboard.retention", "7d") => "7 Days",
        ("clipboard.retention", "30d") => "30 Days",
        ("clipboard.retention", "3m") => "3 Months",
        ("clipboard.retention", "1y") => "1 Year",
        ("clipboard.retention", "forever") => "Forever",
        ("clipboard.max_items", "500") => "500",
        ("clipboard.max_items", "2000") => "2,000",
        ("clipboard.max_items", "5000") => "5,000",
        ("clipboard.max_bytes", "512mb") => "512 MB",
        ("clipboard.max_bytes", "2gb") => "2 GB",
        ("clipboard.max_bytes", "5gb") => "5 GB",
        ("clipboard.max_items" | "clipboard.max_bytes", "unlimited") => "Unlimited",
        ("clipboard.enter_action", "paste") => "Paste to App",
        ("clipboard.enter_action", "copy") => "Copy",
        ("hyperkey.key", "caps") | ("hyperkey.quick_press", "caps") => "Caps Lock",
        ("hyperkey.key", "rcmd") => {
            if windows {
                "Right Ctrl"
            } else {
                "Right ⌘"
            }
        }
        ("hyperkey.key", "ropt") => {
            if windows {
                "Right Alt"
            } else {
                "Right ⌥"
            }
        }
        ("hyperkey.quick_press", "summon") => "Open Silex",
        ("hyperkey.quick_press", "none") => "Nothing",
        _ => return title(value),
    }
    .into()
}

fn hyper_header(key: &str, shift: bool, windows: bool) -> String {
    let physical = choice("hyperkey.key", key, windows);
    let chord = match (windows, shift) {
        (false, false) => "✦ ⌃⌥⌘",
        (false, true) => "✦⇧ ⌃⌥⌘⇧",
        (true, false) => "Win+Ctrl+Alt",
        (true, true) => "Win+Ctrl+Alt+Shift",
    };
    format!("{physical} acts as {chord}")
}

fn summary(key: &str, v: &Value) -> String {
    match v {
        Value::Bool(b) => if *b { "On" } else { "Off" }.to_owned(),
        Value::String(s)
            if key.starts_with("hyperkey.")
                || matches!(
                    key,
                    "clipboard.retention"
                        | "clipboard.max_items"
                        | "clipboard.max_bytes"
                        | "clipboard.enter_action"
                ) =>
        {
            choice(key, s, cfg!(windows))
        }
        Value::String(s) if s.is_empty() => "Default".into(),
        Value::String(s) if key == "opencode.url" && !s.is_empty() => "Configured".into(),
        Value::String(s) => s.chars().take(25).collect(),
        Value::Number(n) => format!("{n} pt"),
        Value::Array(list) => format!("{} items", list.len()),
        _ => String::new(),
    }
}
fn supported(index: usize) -> bool {
    index != 7 || cfg!(any(target_os = "macos", windows))
}

impl Nav {
    fn removable(
        &self,
        app: &Launcher,
        index: usize,
        first_binding: usize,
        key: &str,
    ) -> Option<String> {
        (index >= first_binding
            || (summon_row(key)
                && self
                    .summon
                    .get_or_init(|| SummonOverride::read(app))
                    .is_some()))
        .then(|| key.to_owned())
    }

    fn select_tab(&mut self, tab: usize) {
        self.stepper.reset();
        self.tab = tab;
        let _ = self.summon.take();
        self.selected_binding = None;
        self.preset_target = false;
        self.needle.clear();
        self.row = 0;
        self.viewport = navigation::Page::default();
        self.focus = true;
        self.reset_scroll = true;
    }
    fn step_tab(&mut self, forward: bool) {
        let n = SETTINGS_TABS.len();
        let mut index = if supported(self.tab) { self.tab } else { 0 };
        for _ in 0..n {
            index = (index + if forward { 1 } else { n - 1 }) % n;
            if supported(index) {
                self.select_tab(index);
                break;
            }
        }
    }
    fn tab_input(&mut self, ctx: &egui::Context) {
        use egui::{Event, Key};
        if ctx
            .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
            .unwrap_or(false)
        {
            return;
        }
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } = event
                else {
                    return true;
                };
                let primary = m.command && !m.shift && !m.alt && !(m.ctrl && m.mac_cmd);
                match key {
                    Key::Tab if !m.alt && !m.command && !m.ctrl => self.step_tab(!m.shift),
                    Key::OpenBracket if primary => self.step_tab(false),
                    Key::CloseBracket if primary => self.step_tab(true),
                    _ => return true,
                }
                false
            });
        });
    }
}

impl Preferences {
    pub(super) fn preset_open(&self) -> bool {
        self.nav.presets.is_some()
    }

    pub(crate) fn leave_settings(&mut self) {
        #[cfg(any(windows, target_os = "macos"))]
        self.cancel_startup();
        if self.nav.presets.take().is_some() {
            self.nav.focus = true;
        }
        self.nav.preset_target = false;
        self.nav.selected_binding = None;
        let _ = self.nav.summon.take();
    }

    pub fn back(&mut self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        if self.page == Page::Login && self.cancel_startup() {
            return true;
        }
        if self.nav.presets.take().is_some() {
            self.nav.focus = true;
            return true;
        }
        if (self.page == Page::Proof && std::mem::take(&mut self.editing_alias))
            || (self.page == Page::Shortcut && std::mem::take(&mut self.recording))
            || (self.page == Page::Bindings && self.bindings.cancel_recording())
        {
            self.message.clear();
            return true;
        }
        if self.page == Page::Overview {
            if self.nav.stepper.cancel() {
                return true;
            }
            if self.nav.needle.is_empty() {
                return false;
            }
            self.nav.select_tab(self.nav.tab);
            return true;
        }
        self.show_overview();
        true
    }

    fn show_overview(&mut self) {
        self.page = Page::Overview;
        let _ = self.nav.summon.take();
        self.nav.selected_binding = None;
        self.nav.focus = true;
        self.filter.clear();
        self.message.clear();
        self.selected.clear();
        self.confirm = false;
        self.nav.example.clear();
        self.nav.key.clear();
        self.nav.entry.clear();
        self.nav.draft = Value::Null;
        self.shortcut = None;
    }

    pub(crate) fn redirect_settings(&mut self, app: &mut Launcher) {
        // A navigation request must not confirm or reuse an old draft.
        self.leave_settings();
        self.recording = false;
        self.editing_alias = false;
        self.bindings.cancel_recording();
        self.show_overview();
        self.nav.select_tab(self.nav.tab);
        self.init_settings(app);
    }

    fn edit(&mut self, app: &Launcher, key: &str) {
        self.nav.key = key.to_owned();
        self.nav.draft = current(app, key);
        self.nav.tab = section(key);
        self.nav.entry.clear();
        self.page = Page::Option;
        self.message.clear();
    }
    pub(super) fn init_settings(&mut self, app: &mut Launcher) {
        if let Some(key) = app.options.remove("_settings_tab")
            && let Some(tab) = SETTINGS_TABS.iter().position(|slug| key == *slug)
            && supported(tab)
        {
            self.nav.select_tab(tab);
        }
        if self.nav.loaded {
            return;
        }
        self.nav.loaded = true;
        self.bindings.open(app, "");
        self.nav.focus = true;
        if !app.demo {
            return;
        }
        let Some(value) = app.options.remove("_settings_page") else {
            return;
        };
        let Some(name) = value.as_str() else {
            return;
        };
        self.nav.example = name.to_owned();
        match name {
            name if name.starts_with("hotkey") => {
                self.nav.tab = 3;
                self.bindings.example(name);
                self.page = Page::Bindings;
            }
            "ignored-apps" | "ignored-apps-empty" => {
                self.edit(app, "clipboard.ignored_apps");
                self.nav.draft = if name.ends_with("empty") {
                    json!([])
                } else {
                    json!([
                        "com.1password.1password",
                        "com.bitwarden.desktop",
                        "com.apple.keychainaccess",
                        "ly.anoma.deadbolt"
                    ])
                };
            }
            "ignored-patterns" => {
                self.edit(app, "clipboard.ignored_patterns");
                self.nav.draft = json!(["sk-*", "ghp_*", "AKIA*"]);
                self.nav.entry = "Bearer *".into();
            }
            "ai-model" | "ai-model-set" => {
                self.edit(app, "opencode.ai_model");
                if name.ends_with("-set") {
                    self.nav.draft = json!("provider/model#variant");
                }
            }
            "fallbacks" => self.edit(app, "search.fallbacks"),
            "currency" => self.edit(app, "default_currency"),
            "applications" => {
                self.nav.tab = 1;
                self.page = Page::Apps;
            }
            "aliases-edit" => {
                self.nav.tab = 1;
                self.page = Page::Commands;
                let _ = app.profile.set_alias("command:clipboard", "cb");
                self.filter = "Clipboard".into();
            }
            "aliases" | "aliases-empty" => {
                self.nav.tab = 1;
                self.page = Page::Proof;
                if name == "aliases" {
                    let _ = app.profile.set_alias("command:clipboard", "cb");
                    let _ = app.profile.set_alias("app:Notes.app", "nt");
                }
            }
            "extensions-off" | "extensions-pack-off" => {
                self.edit(app, "extensions.disabled");
                self.nav.draft = if name == "extensions-off" {
                    json!(["sample/lookup"])
                } else {
                    json!(["sample"])
                };
            }
            _ => {
                self.nav.tab = if matches!(name, "opencode-password" | "personal-ai") {
                    6
                } else {
                    3
                };
                self.page = Page::Proof;
                if name.starts_with("hyperkey") {
                    self.nav.draft = json!({"hyperkey.enabled":true,"hyperkey.key":if name=="hyperkey-shift"{"rcmd"}else{"caps"},"hyperkey.shift":name=="hyperkey-shift","hyperkey.quick_press":if name=="hyperkey-shift"{"caps"}else{"escape"}});
                }
            }
        }
    }
    fn activate(&mut self, app: &mut Launcher, key: &str) {
        match key {
            "Applications" => self.page = Page::Apps,
            "Commands" => self.page = Page::Commands,
            "Aliases" => {
                self.page = Page::Proof;
                self.nav.example = "aliases".into();
            }
            "Ranking" => self.page = Page::Ranking,
            id if id == "Item shortcuts" || id.contains(':') => {
                if id == "Item shortcuts" {
                    self.bindings.open(app, "");
                } else {
                    self.bindings.record_saved(app, id);
                }
                self.page = Page::Bindings;
            }
            "Shortcut" => self.page = Page::Shortcut,
            "Login" => self.page = Page::Login,
            _ => self.edit(app, key),
        }
    }
    fn reset_summon(
        &mut self,
        app: &mut Launcher,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        let stored = self.nav.summon.take().flatten();
        if stored.is_none() || stored != SummonOverride::read(app) {
            self.report(Err("Shortcut changed. Reload before editing".into()), "");
            return;
        }
        match apply(app, "default") {
            Ok(message) => {
                app.options.remove("summon_hotkey");
                self.shortcut = None;
                self.report(Ok(()), &message);
            }
            Err(message) => self.report(Err(message), ""),
        }
    }

    pub(super) fn overview(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        if self.nav.presets.is_some() {
            self.preset_menu(ui, app, apply);
            return;
        }
        self.nav.tab_input(ui.ctx());
        let open_presets = self.nav.preset_target && presets::toggle(ui);
        // Only a previously displayed binding may claim primary+Backspace.
        // This keeps word deletion available for ordinary settings searches.
        let remove_key = self.nav.selected_binding.take().filter(|_| {
            !ui.ctx()
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
                && ui.input_mut(|input| {
                    let mut remove = false;
                    input.events.retain(|event| {
                        if let egui::Event::Key {
                            key: egui::Key::Backspace,
                            pressed: true,
                            repeat,
                            modifiers: m,
                            ..
                        } = event
                            && m.command
                            && !m.alt
                            && !m.shift
                            && !(m.ctrl && m.mac_cmd)
                        {
                            remove |= !*repeat;
                            return false;
                        }
                        true
                    });
                    remove
                })
        });
        let id = ui.id().with("settings-filter");
        let focus = std::mem::take(&mut self.nav.focus);
        if !super::contrast::keep_row_focus(ui.ctx(), id, focus)
            && (focus || !ui.memory(|memory| memory.has_focus(id)))
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        // Space activates a row only on an empty search. Paste and IME
        // commits must still reach the filter intact.
        let space = self.nav.needle.is_empty()
            && !ui
                .ctx()
                .data(|data| data.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
            && ui.input_mut(|input| {
                let activate = input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Text(text) if text == " "))
                    && !input.events.iter().any(|event| match event {
                        egui::Event::Paste(_) | egui::Event::Ime(_) => true,
                        egui::Event::Text(text) => text != " ",
                        _ => false,
                    });
                if activate {
                    input.events.retain(|event| {
                        !matches!(
                            event,
                            egui::Event::Text(_)
                                | egui::Event::Key {
                                    key: egui::Key::Space,
                                    ..
                                }
                        )
                    });
                }
                activate
            });
        let horizontal = self.nav.stepper.input(ui);
        let enter = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key {
                    key: egui::Key::Enter, pressed: true, repeat: false, modifiers, ..
                } if modifiers.is_none())
            }) && !input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Paste(_) | egui::Event::Ime(_) | egui::Event::Text(_)
                )
            })
        }) && !ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
            .unwrap_or(false);
        // Consume list movement before TextEdit so the filter caret and
        // selection survive paging. AccessKit focus was restored above.
        let step = navigation::Step::filtered_list(ui.ctx(), !self.nav.needle.is_empty());
        let query = ui.add(
            egui::TextEdit::singleline(&mut self.nav.needle)
                .id(id)
                .font(egui::FontId::proportional(19.))
                .hint_text("Filter settings…")
                .desired_width(f32::INFINITY)
                .frame(false),
        );
        if query.changed() {
            self.nav.stepper.reset();
            self.message.clear();
            self.nav.row = 0;
            self.nav.viewport = navigation::Page::default();
            self.nav.reset_scroll = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (i, tab) in SETTINGS_TABS.iter().enumerate() {
                if supported(i) && ui.selectable_label(self.nav.tab == i, title(tab)).clicked() {
                    self.nav.select_tab(i);
                    ui.ctx().request_repaint();
                }
            }
        });
        ui.add_space(6.);
        let term = self.nav.needle.trim().to_lowercase();
        let mut rows = Vec::new();
        let mut push = |tab, key: &'static str, label: String, value: String| {
            if (term.is_empty() && (self.nav.tab == tab || (self.nav.tab == 0 && key == "screen_share_private")))
                || (!term.is_empty()
                    && (label.to_ascii_lowercase().contains(&term)
                        || key.to_ascii_lowercase().contains(&term)
                        || (key == "screen_share_private" && "privacy recording zoom capture screenshot".contains(&term))
                        || (key == "Login" && "launch at login start with windows startup boot open automatically launch_at_login".contains(&term))
                        || (key == "Shortcut"
                            && ("summon_hotkey".contains(&term)
                                || "summon hotkey".contains(&term)))))
            {
                rows.push((key.to_owned(), label, value));
            }
        };
        for (tab, label) in [
            (1, "Applications"),
            (1, "Commands"),
            (1, "Aliases"),
            (1, "Ranking"),
            (3, "Shortcut"),
            (3, "Item shortcuts"),
        ] {
            let value = if label == "Shortcut" {
                if let Some(owner) = self.bindings.owner(app, None) {
                    format!("Conflict with {owner}")
                } else if cfg!(any(target_os = "macos", windows)) {
                    self.nav
                        .summon
                        .get_or_init(|| SummonOverride::read(app))
                        .as_ref()
                        .map(SummonOverride::label)
                        .unwrap_or_else(|| "Auto".into())
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            push(tab, label, label.into(), value);
        }
        for spec in registry::specs() {
            let key = spec["key"].as_str().unwrap_or_default();
            if key == "summon_hotkey" {
                continue;
            }
            if key == "launch_at_login" {
                if cfg!(any(target_os = "macos", windows)) {
                    push(0, "Login", "Login".into(), String::new());
                }
                continue;
            }
            if spec["platform"].as_str().is_some_and(|list| {
                !list.is_empty() && !list.split(',').any(|p| p == std::env::consts::OS)
            }) {
                continue;
            }
            let label = title(
                key.strip_prefix("clipboard.")
                    .or_else(|| key.strip_prefix("search."))
                    .unwrap_or(key),
            );
            push(section(key), key, label, summary(key, &current(app, key)));
        }
        let first_binding = rows.len();
        if self.nav.tab == 3 || !term.is_empty() {
            let terms = term.split_whitespace().collect::<Vec<_>>();
            rows.extend(self.bindings.saved_rows(app, &terms));
        }
        let end = rows.len().saturating_sub(1);
        self.nav.row = self.nav.row.min(end);
        if let Some(step) = step {
            self.nav.row = self.nav.viewport.advance(step, self.nav.row, rows.len());
        }
        self.nav.viewport.begin(ui.ctx());
        self.nav.selected_binding = rows
            .get(self.nav.row)
            .and_then(|(key, _, _)| self.nav.removable(app, self.nav.row, first_binding, key));
        let preset_row = cfg!(any(target_os = "macos", windows))
            && rows
                .get(self.nav.row)
                .is_some_and(|(key, _, _)| summon_row(key));
        self.nav.preset_target = preset_row;
        if preset_row && !query.changed() && open_presets {
            self.nav.presets = Some(0);
            ui.ctx().request_repaint();
            return;
        }
        let mut entered = enter;
        if let Some((key, _, value)) = rows.get_mut(self.nav.row) {
            if self.nav.stepper.select(key) {
                let selected = if let Some(forward) = horizontal {
                    self.message.clear();
                    entered = false;
                    self.nav
                        .stepper
                        .step_saved(&current(app, key), forward, app)
                } else if enter && self.nav.stepper.pending().is_some() {
                    entered = false;
                    self.nav.stepper.confirm()
                } else {
                    None
                };
                if let Some(new) = selected {
                    self.nav.key.clone_from(key);
                    self.nav.draft = new;
                    let result = self.store(app, false, None);
                    self.report(result, if app.demo { "Preview updated" } else { "Saved" });
                    *value = summary(key, &current(app, key));
                }
                if let Some(pending) = self.nav.stepper.pending() {
                    *value = format!("{} · draft", summary(key, pending));
                }
            }
        } else {
            self.nav.stepper.reset();
        }
        let mut remove = remove_key
            .filter(|key| self.nav.selected_binding.as_ref() == Some(key) && !query.changed());
        let mut action = None;
        let mut scroll = egui::ScrollArea::vertical();
        if std::mem::take(&mut self.nav.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll
            .id_salt(("section", self.nav.tab))
            .max_height((ui.available_height() - 30.).max(24.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                if rows.is_empty() {
                    ui.weak("No matching settings");
                }
                let ink = super::contrast::ink(ui.ctx());
                for (i, (key, label, value)) in rows.iter().enumerate() {
                    let size = egui::vec2(ui.available_width(), 36.);
                    let (rect, response) =
                        super::contrast::item(ui, size, (key, label), egui::Sense::click());
                    self.nav.viewport.row(i, rect, ui.clip_rect());
                    if super::contrast::requested_focus(&response) {
                        self.nav.row = i;
                        self.nav.stepper.select(key);
                        self.nav.selected_binding = self.nav.removable(app, i, first_binding, key);
                    }
                    let selected = i == self.nav.row;
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            label,
                        )
                    });
                    // Announce the displayed summary only. This keeps the
                    // configured server URL, ignored patterns and raw keys out.
                    if !value.is_empty() {
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_description(value.as_str());
                        });
                    }
                    if selected || response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            10.,
                            if ui.visuals().dark_mode {
                                egui::Color32::from_gray(if selected { 37 } else { 28 })
                            } else {
                                egui::Color32::from_gray(222)
                            },
                        );
                    }
                    if selected && let Some(color) = ink {
                        super::contrast::outline(ui.painter(), rect, 10., color);
                    }
                    let left = rect.left_center();
                    ui.painter().circle_filled(
                        left + egui::vec2(21., 0.),
                        11.,
                        egui::Color32::from_gray(69),
                    );
                    let text = ink.unwrap_or_else(|| ui.visuals().strong_text_color());
                    ui.painter().text(
                        left + egui::vec2(21., 0.),
                        egui::Align2::CENTER_CENTER,
                        label.chars().next().unwrap_or(' '),
                        egui::FontId::proportional(11.),
                        egui::Color32::WHITE,
                    );
                    ui.painter().text(
                        left + egui::vec2(43., 0.),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(14.),
                        text,
                    );
                    let binding = i >= first_binding;
                    let cross = egui::Rect::from_center_size(
                        rect.right_center() - egui::vec2(17., 0.),
                        egui::vec2(32., 32.),
                    );
                    if binding {
                        ui.painter().text(
                            cross.center(),
                            egui::Align2::CENTER_CENTER,
                            "×",
                            egui::FontId::proportional(17.),
                            ink.unwrap_or_else(|| ui.visuals().text_color()),
                        );
                    }
                    ui.painter().text(
                        rect.right_center() - egui::vec2(if binding { 40. } else { 10. }, 0.),
                        egui::Align2::RIGHT_CENTER,
                        format!("{value}  ›"),
                        egui::FontId::proportional(13.),
                        ink.unwrap_or_else(|| ui.visuals().text_color()),
                    );
                    if cfg!(any(target_os = "macos", windows))
                        && summon_row(key)
                        && response.secondary_clicked()
                    {
                        self.nav.row = i;
                        self.nav.selected_binding = self.nav.removable(app, i, first_binding, key);
                        self.nav.presets = Some(0);
                        ui.ctx().request_repaint();
                    } else if binding
                        && response.clicked_by(egui::PointerButton::Primary)
                        && response
                            .interact_pointer_pos()
                            .is_some_and(|p| cross.contains(p))
                    {
                        self.nav.row = i;
                        remove = Some(key.clone());
                    } else if response.clicked() || (selected && (entered || space)) {
                        self.nav.row = i;
                        action = Some(key.as_str());
                    }
                    if selected && (step.is_some() || focus) {
                        response.scroll_to_me(None);
                    }
                }
            });
        if let Some(key) = remove {
            if summon_row(&key) {
                self.reset_summon(app, apply);
            } else {
                let result = self.bindings.remove_saved(app, &key);
                self.report(
                    result,
                    if app.demo {
                        "Preview removed"
                    } else {
                        "Shortcut removed"
                    },
                );
            }
            self.nav.selected_binding = None;
            self.nav.focus = true;
            ui.ctx().request_repaint();
            action = None;
        }
        ui.horizontal(|ui| {
            ui.weak(if !self.message.is_empty() {
                self.message.as_str()
            } else if app.demo {
                "Settings  ·  Demo"
            } else {
                "Settings"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(if preset_row {
                    match (
                        cfg!(target_os = "macos"),
                        self.nav.selected_binding.is_some(),
                    ) {
                        (true, true) => "Reset  Cmd+Backspace      Actions  Cmd+K",
                        (false, true) => "Reset  Ctrl+Backspace      Actions  Ctrl+K",
                        (true, false) => "Actions  Cmd+K      Edit  Enter",
                        (false, false) => "Actions  Ctrl+K      Edit  Enter",
                    }
                } else if self.nav.selected_binding.as_deref().is_some_and(summon_row) {
                    if cfg!(target_os = "macos") {
                        "Reset  Cmd+Backspace      Edit  Enter"
                    } else {
                        "Reset  Ctrl+Backspace      Edit  Enter"
                    }
                } else if self.nav.selected_binding.is_some() {
                    if cfg!(target_os = "macos") {
                        "Remove  Cmd+Backspace      Edit  Enter"
                    } else {
                        "Remove  Ctrl+Backspace      Edit  Enter"
                    }
                } else {
                    self.nav.stepper.hint()
                });
            });
        });
        if let Some(key) = action {
            self.nav.stepper.reset();
            self.activate(app, key);
        }
    }
}

fn append_exclusion(key: &str, list: &mut Vec<Value>, entry: &mut String) -> Result<(), String> {
    let value = ignored::normalize(key, entry)?;
    if list.len() >= ignored::MAX_ENTRIES {
        return Err("At most 64 entries are allowed".into());
    }
    if list
        .iter()
        .filter_map(Value::as_str)
        .any(|v| ignored::normalize(key, v).is_ok_and(|s| s == value))
    {
        return Err("Already ignored".into());
    }
    list.push(Value::String(value));
    entry.clear();
    Ok(())
}

fn pop_exclusion(ui: &egui::Ui) -> bool {
    use egui::{Event, Key, Modifiers};
    if ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
        .unwrap_or(false)
    {
        return false;
    }
    ui.input_mut(|input| {
        if input
            .events
            .iter()
            .any(|e| matches!(e, Event::Text(_) | Event::Paste(_) | Event::Ime(_)))
        {
            return false;
        }
        let press = input.events.iter().any(|e| {
            matches!(e,Event::Key {
                key:Key::Backspace,pressed:true,repeat:false,modifiers,..
            } if modifiers.is_none())
        });
        press && input.consume_key(Modifiers::NONE, Key::Backspace)
    })
}

fn editor(
    ui: &mut egui::Ui,
    spec: &Value,
    value: &mut Value,
    entry: &mut String,
    message: &mut String,
) {
    let key = spec["key"].as_str().unwrap_or_default();
    match value {
        Value::Bool(flag) => {
            ui.checkbox(flag, "Enabled");
        }
        Value::String(name) => {
            if let Some(choices) = spec["allowed"].as_array() {
                ui.horizontal_wrapped(|ui| {
                    for option in choices.iter().filter_map(Value::as_str) {
                        if cfg!(windows) && key == "hyperkey.quick_press" && option == "summon" {
                            continue;
                        }
                        ui.selectable_value(
                            name,
                            option.to_owned(),
                            choice(key, option, cfg!(windows)),
                        );
                    }
                });
            } else {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .desired_width(410.)
                        .char_limit(4096),
                );
            }
        }
        Value::Number(n) => {
            let mut gap = n.as_u64().unwrap_or_default();
            if ui
                .add(egui::Slider::new(&mut gap, 0..=64).suffix(" pt"))
                .changed()
            {
                *n = gap.into();
            }
        }
        Value::Array(list) => {
            let exclusion = matches!(key, "clipboard.ignored_apps" | "clipboard.ignored_patterns");
            let mut newest = false;
            ui.horizontal_wrapped(|ui| {
                let id = ui.id().with(("add-item", key));
                if exclusion {
                    ui.memory_mut(|m| m.request_focus(id));
                    if entry.is_empty() && pop_exclusion(ui) && list.pop().is_some() {
                        *message = "Removed last entry · Save to apply".into();
                        newest = true;
                    }
                }
                let hint = match key {
                    "clipboard.ignored_apps" => "Bundle ID or app name",
                    "clipboard.ignored_patterns" => "Pattern to ignore",
                    _ => "Add an item",
                };
                let input = ui.add(
                    egui::TextEdit::singleline(entry)
                        .id(id)
                        .hint_text(hint)
                        .char_limit(if exclusion { ignored::MAX_BYTES } else { 1024 }),
                );
                if exclusion && input.changed() {
                    message.clear();
                }
                if ui.button("Add").clicked()
                    || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    if exclusion {
                        match append_exclusion(key, list, entry) {
                            Ok(()) => {
                                newest = true;
                                *message = "Added · Save to apply".into();
                            }
                            Err(e) => *message = e,
                        }
                    } else {
                        let value = entry.trim();
                        if !value.is_empty()
                            && list.len() < 1024
                            && !list.iter().any(|s| s == value)
                        {
                            list.push(json!(value));
                            entry.clear();
                        }
                    }
                }
            });
            if list.is_empty() {
                ui.weak("No entries");
            }
            let mut remove = None;
            let mut swap = None;
            egui::ScrollArea::vertical()
                .id_salt(key)
                .max_height((ui.available_height() - 65.).max(72.))
                .show(ui, |ui| {
                    for (i, item) in list.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Remove").clicked() {
                                    remove = Some(i);
                                }
                                if i > 0 && ui.button("↑").clicked() {
                                    swap = Some(i);
                                }
                                if i + 1 < list.len() && ui.button("↓").clicked() {
                                    swap = Some(i + 1);
                                }
                                ui.add(
                                    egui::Label::new(item.as_str().unwrap_or_default()).truncate(),
                                );
                            });
                        });
                    }
                    if newest {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                });
            if let Some(i) = swap {
                list.swap(i - 1, i);
            }
            if let Some(i) = remove {
                list.remove(i);
            }
        }
        _ => {}
    }
}
impl Preferences {
    fn store(
        &mut self,
        app: &mut Launcher,
        reset: bool,
        shell: Option<(&egui::Context, &mut crate::shell_prefs::ShellPrefs)>,
    ) -> Result<(), String> {
        let key = &self.nav.key;
        let spec = specs(key).ok_or("Unknown setting")?;
        if key == "glass.preset" && !app.demo {
            let name = if reset {
                "dusk"
            } else {
                self.nav.draft.as_str().ok_or("Unknown glass preset")?
            };
            registry::save_glass_preset(&app.home, name)?;
            let value = json!(name);
            app.options.insert(key.clone(), value.clone());
            self.nav.draft = value;
            return Ok(());
        }
        let mut value = registry::validate(
            key,
            if reset {
                spec["default"].clone()
            } else {
                self.nav.draft.clone()
            },
        )?;
        if let Some((ctx, shell)) = shell
            && registry::SHELL_KEYS.contains(&key.as_str())
        {
            let result = shell.set_option(ctx, app, key, &value);
            self.nav.draft = current(app, key);
            return result;
        }
        let mut warning = None;
        if !app.demo {
            let args = [key.to_owned(), value.to_string()];
            let report = if reset {
                registry::command(&app.home.join("config"), false, "reset", &args[..1])?
            } else {
                registry::command(&app.home.join("config"), false, "set-json", &args)?
            };
            warning = report["warning"].as_str().map(str::to_owned);
            value = report["value"].clone();
        }
        if value == spec["default"] {
            app.options.remove(key);
        } else {
            app.options.insert(key.clone(), value.clone());
        }
        self.nav.draft = value;
        if let Some(message) = warning {
            return Err(message);
        }
        Ok(())
    }
    pub(super) fn option(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        shell: Option<&mut crate::shell_prefs::ShellPrefs>,
    ) {
        let Some(spec) = specs(&self.nav.key) else {
            return;
        };
        ui.heading(title(&self.nav.key));
        ui.label(
            spec["description"]
                .as_str()
                .unwrap_or_default()
                .replace("Switchblade", "Silex"),
        );
        if spec["read_only"] == true {
            ui.weak("Read-only. Secrets cannot be entered here.");
            return;
        }
        if self.nav.key == "screen_share_private" {
            ui.weak("Some capture tools ignore this setting. Check your share preview before entering private information.");
        }
        if self.nav.key == "default_currency" {
            ui.horizontal_wrapped(|ui| {
                for code in [
                    "USD", "EUR", "GBP", "JPY", "CAD", "AUD", "CHF", "CNY", "INR",
                ] {
                    if ui.selectable_label(self.nav.draft == code, code).clicked() {
                        self.nav.draft = json!(code);
                    }
                }
            });
        }
        if !app.demo && self.nav.key.starts_with("hyperkey.") {
            ui.weak("Settings only · No system keyboard remap is active.");
        }
        if matches!(
            self.nav.key.as_str(),
            "clipboard.retention" | "clipboard.max_items" | "clipboard.max_bytes"
        ) {
            ui.weak("Saving or restoring a limit can permanently remove older unpinned clips.");
        }
        editor(
            ui,
            spec,
            &mut self.nav.draft,
            &mut self.nav.entry,
            &mut self.message,
        );
        ui.horizontal_wrapped(|ui| {
            let save = ui.button("Save").clicked();
            let reset = ui.button("Restore default").clicked();
            if save || reset {
                let result = self.store(app, reset, shell.map(|host| (ui.ctx(), host)));
                self.report(
                    result,
                    if app.demo {
                        "Preview updated"
                    } else if self.nav.key == "screen_share_private" {
                        "Saved · verify in your capture tool"
                    } else if self.nav.key.starts_with("clipboard.")
                        || registry::SHELL_KEYS.contains(&self.nav.key.as_str())
                    {
                        "Saved"
                    } else if self.nav.key.starts_with("hyperkey.") {
                        "Saved · remap inactive"
                    } else {
                        "Saved · restart to apply"
                    },
                );
            }
            if ui.button("Cancel").clicked() {
                self.back();
            }
            ui.weak(&self.message);
        });
    }
    pub(super) fn proof(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let name = self.nav.example.as_str();
        if name == "aliases" || name == "aliases-empty" {
            self.aliases(ui, app);
            return;
        }
        if !app.demo {
            return;
        }
        ui.heading(title(name));
        ui.weak("Demo · local preview only");
        match name {
            "opencode-password" => {
                ui.label("Saved password");
                ui.monospace("••••••••••");
            }
            "personal-ai" => {
                ui.label("Summarize selected text in three sentences.");
                ui.label("Selection  ·  Ctrl + Shift + S");
            }
            n if n.starts_with("hyperkey") => {
                let draft = &self.nav.draft;
                if draft["hyperkey.enabled"] == true {
                    ui.strong(hyper_header(
                        draft["hyperkey.key"].as_str().unwrap_or("caps"),
                        draft["hyperkey.shift"] == true,
                        cfg!(windows),
                    ));
                } else {
                    ui.strong("Off");
                }
                ui.label(match n {
                    "hyperkey-ax" => "Accessibility access required",
                    "hyperkey-input" => "Input Monitoring access required",
                    "hyperkey-waiting" => "Waiting for a keyboard",
                    _ => "Active",
                });
                for key in [
                    "hyperkey.enabled",
                    "hyperkey.key",
                    "hyperkey.shift",
                    "hyperkey.quick_press",
                ] {
                    if let Some(spec) = specs(key) {
                        ui.push_id(key, |ui| {
                            ui.label(title(key));
                            editor(
                                ui,
                                spec,
                                &mut self.nav.draft[key],
                                &mut self.nav.entry,
                                &mut self.message,
                            );
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

#[test]
fn clipboard_limit_overview_matches_the_editor_and_preserves_wire_values() {
    for (key, slug, label) in [
        ("clipboard.retention", "3m", "3 Months"),
        ("clipboard.retention", "1y", "1 Year"),
        ("clipboard.max_items", "5000", "5,000"),
        ("clipboard.max_bytes", "512mb", "512 MB"),
        ("clipboard.max_bytes", "unlimited", "Unlimited"),
        ("clipboard.enter_action", "paste", "Paste to App"),
    ] {
        assert_eq!(choice(key, slug, false), label);
        assert_eq!(choice(key, slug, true), label);
        assert_eq!(summary(key, &json!(slug)), label);
        assert_eq!(registry::validate(key, json!(slug)).unwrap(), slug);
    }
}

#[test]
fn hyperkey_uses_platform_key_names() {
    assert_eq!(hyper_header("rcmd", true, false), "Right ⌘ acts as ✦⇧ ⌃⌥⌘⇧");
    assert_eq!(
        hyper_header("ropt", false, true),
        "Right Alt acts as Win+Ctrl+Alt"
    );
    assert_eq!(choice("hyperkey.key", "rcmd", true), "Right Ctrl");
    assert_eq!(choice("hyperkey.quick_press", "none", false), "Nothing");
    assert_eq!(
        choice("hyperkey.quick_press", "summon", false),
        "Open Silex"
    );
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    use egui::{Context, Event, Key, Modifiers, RawInput};

    #[test]
    fn navigation_changes_the_tab_even_after_initialization_and_closes_reviews() {
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        panel.init_settings(&mut app);
        panel.nav.needle = "stale filter".to_owned();
        panel.nav.row = 5;
        panel.nav.presets = Some(1);
        panel.confirm = true;
        panel.page = Page::Shortcut;
        panel.recording = true;
        app.options
            .insert("_settings_tab".into(), "clipboard".into());
        panel.redirect_settings(&mut app);
        assert!(panel.page == Page::Overview);
        assert!(!panel.confirm && !panel.recording && panel.nav.presets.is_none());
        assert_eq!(panel.nav.tab, 4);
        assert_eq!(panel.nav.row, 0);
        assert!(panel.nav.needle.is_empty() && panel.nav.focus);
        assert!(!app.options.contains_key("_settings_tab"));
    }

    #[test]
    fn leaving_settings_discards_presets_and_stale_removal_targets() {
        let mut panel = Preferences::default();
        panel.nav.presets = Some(2);
        panel.nav.preset_target = true;
        panel.nav.selected_binding = Some("Shortcut".into());
        panel.nav.summon.get_or_init(|| None);
        assert!(panel.editing());
        panel.leave_settings();
        assert!(!panel.editing());
        assert!(!panel.nav.preset_target);
        assert!(panel.nav.selected_binding.is_none());
        assert!(panel.nav.summon.get().is_none());
        assert!(!panel.back());
    }

    fn frame(ctx: &Context, panel: &mut Preferences, app: &mut Launcher, events: Vec<Event>) {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app, None));
            },
        );
    }
    fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            })
            .into()
    }

    #[test]
    fn list_shortcuts_use_the_visible_page_without_moving_the_filter_caret() {
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        let ctx = Context::default();
        let mut paint = |events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(750., 254.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app, None));
                },
            );
            (panel.nav.row, panel.nav.needle.clone())
        };
        paint(vec![Event::Text("clipboard.".into())]);
        paint(vec![]);
        // Check a full page before the end jumps animate the viewport.
        let (page, _) = paint(press(Key::PageDown, Modifiers::NONE));
        assert_eq!(paint(press(Key::ArrowUp, Modifiers::ALT)).0, 0);
        let (last, _) = paint(press(Key::ArrowDown, Modifiers::COMMAND));
        assert!(page > 1 && page < last);
        assert_eq!(paint(press(Key::ArrowUp, Modifiers::COMMAND)).0, 0);
        assert_eq!(paint(press(Key::End, Modifiers::COMMAND)).0, last);
        assert_eq!(paint(press(Key::Home, Modifiers::COMMAND)).0, 0);
        let (_, needle) = paint(vec![Event::Text("retention".into())]);
        assert_eq!(needle, "clipboard.retention");
    }

    #[test]
    fn list_does_not_consume_candidate_navigation_or_paste() {
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        let ctx = Context::default();
        frame(&ctx, &mut panel, &mut app, vec![]);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), true));
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::ArrowDown, Modifiers::COMMAND),
        );
        assert_eq!(panel.nav.row, 0);
        ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("silex-ime-preedit")));
        let mut events = press(Key::PageDown, Modifiers::NONE);
        events.push(Event::Paste("clipboard.".into()));
        frame(&ctx, &mut panel, &mut app, events);
        assert_eq!(panel.nav.row, 0);
        assert_eq!(panel.nav.needle, "clipboard.");
    }

    #[test]
    fn plain_arrows_cycle_filtered_rows_without_moving_the_search_caret() {
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        let ctx = Context::default();
        frame(
            &ctx,
            &mut panel,
            &mut app,
            vec![Event::Text("accent".into())],
        );
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::ArrowLeft, Modifiers::NONE),
        );
        assert_eq!(current(&app, "accent"), "teal");
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::ArrowRight, Modifiers::NONE),
        );
        assert_eq!(current(&app, "accent"), "sapphire");
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::ArrowLeft, Modifiers::SHIFT),
        );
        assert_eq!(current(&app, "accent"), "sapphire");
        assert_eq!(panel.nav.needle, "accent");
        assert!(panel.page == Page::Overview);
    }

    #[test]
    fn settings_tab_shortcuts_clear_filter_reset_row_and_keep_typing_focus() {
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        let ctx = Context::default();
        frame(
            &ctx,
            &mut panel,
            &mut app,
            vec![Event::Text("draft".into())],
        );
        assert_eq!(panel.nav.needle, "draft");
        for (key, modifiers, tab) in [
            (Key::Tab, Modifiers::SHIFT, 9),
            (Key::CloseBracket, Modifiers::COMMAND, 0),
            (Key::OpenBracket, Modifiers::COMMAND, 9),
            (Key::Tab, Modifiers::NONE, 0),
        ] {
            panel.nav.row = 4;
            frame(&ctx, &mut panel, &mut app, press(key, modifiers));
            assert_eq!((panel.nav.tab, panel.nav.row), (tab, 0));
            assert!(panel.nav.needle.is_empty());
            frame(
                &ctx,
                &mut panel,
                &mut app,
                vec![Event::Text("accent".into())],
            );
            assert_eq!(panel.nav.needle, "accent");
        }
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::OpenBracket, Modifiers::COMMAND | Modifiers::ALT),
        );
        assert_eq!(panel.nav.needle, "accent");
        assert!(panel.back());
        assert!(!panel.back());
    }

    #[test]
    fn tab_order_skips_unsupported_sections_and_reselecting_clears_search() {
        let mut nav = Nav::default();
        nav.select_tab(6);
        nav.step_tab(true);
        assert_eq!(
            nav.tab,
            if cfg!(any(target_os = "macos", windows)) {
                7
            } else {
                8
            }
        );
        nav.step_tab(false);
        assert_eq!(nav.tab, 6);
        nav.needle = "private filter".into();
        nav.row = 3;
        nav.select_tab(6);
        assert!(nav.needle.is_empty() && nav.reset_scroll && nav.focus);
        assert_eq!(nav.row, 0);
    }
    #[test]
    fn ignored_items_reject_duplicates_and_cap_the_list_without_clearing_invalid_input() {
        let key = "clipboard.ignored_apps";
        let mut list = vec![];
        let mut entry = " Editor ".to_owned();
        append_exclusion(key, &mut list, &mut entry).unwrap();
        assert!(entry.is_empty());
        entry = "EDITOR".into();
        assert!(append_exclusion(key, &mut list, &mut entry).is_err());
        assert_eq!(entry, "EDITOR");
        assert_eq!(list, [json!("editor")]);
        for i in 1..64 {
            append_exclusion(key, &mut list, &mut format!("application{i}")).unwrap();
        }
        entry = "last".into();
        assert!(append_exclusion(key, &mut list, &mut entry).is_err());
        assert_eq!(list.len(), 64);
        assert_eq!(entry, "last");
    }
    #[test]
    fn app_icon_editor_validates_and_resets_the_shared_preview() {
        let ctx = Context::default();
        let mut panel = Preferences::default();
        let mut shell = crate::shell_prefs::ShellPrefs::default();
        let mut app = Launcher::new(Default::default(), true);
        panel.edit(&app, "app_icon");
        panel.nav.draft = json!("velvet");
        panel
            .store(&mut app, false, Some((&ctx, &mut shell)))
            .unwrap();
        assert_eq!(app.options["app_icon"], "velvet");
        panel.nav.draft = json!("invalid");
        assert!(
            panel
                .store(&mut app, false, Some((&ctx, &mut shell)))
                .is_err()
        );
        assert_eq!(app.options["app_icon"], "velvet");
        panel
            .store(&mut app, true, Some((&ctx, &mut shell)))
            .unwrap();
        assert_eq!(panel.nav.draft, "vamp");
        assert!(!app.options.contains_key("app_icon"));
    }

    #[test]
    fn ignored_backspace_and_enter_edit_the_draft_until_explicit_save() {
        let ctx = Context::default();
        let mut panel = Preferences::default();
        let mut app = Launcher::new(Default::default(), true);
        panel.init_settings(&mut app);
        let key = "clipboard.ignored_patterns";
        panel.edit(&app, key);
        panel.nav.draft = json!(["first", "second"]);
        let original = app.options.get(key).cloned();
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::Backspace, Modifiers::NONE),
        );
        assert_eq!(panel.nav.draft, json!(["first"]));
        frame(
            &ctx,
            &mut panel,
            &mut app,
            vec![Event::Text("i:^token".into())],
        );
        frame(
            &ctx,
            &mut panel,
            &mut app,
            press(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(panel.nav.draft, json!(["first", "i:^token"]));
        assert_eq!(app.options.get(key), original.as_ref());
        panel.store(&mut app, false, None).unwrap();
        assert_eq!(app.options[key], json!(["first", "i:^token"]));
    }
}
