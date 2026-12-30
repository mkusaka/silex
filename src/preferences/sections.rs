//! Settings tabs, typed preference editors and deterministic demo subviews.
use super::{Launcher, Page, Preferences, egui};
use crate::startup::SETTINGS_TABS;
use serde_json::{Value, json};
use silex::settings::registry;

#[derive(Default)]
pub(super) struct Nav {
    tab: usize,
    needle: String,
    row: usize,
    key: String,
    draft: Value,
    entry: String,
    example: String,
    loaded: bool,
    focus: bool,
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
fn specs(key: &str) -> Option<&'static Value> {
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
        Value::String(s) if key.starts_with("hyperkey.") => choice(key, s, cfg!(windows)),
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

impl Preferences {
    pub fn back(&mut self) -> bool {
        if (self.page == Page::Shortcut && std::mem::take(&mut self.recording))
            || (self.page == Page::Bindings && self.bindings.cancel_recording())
        {
            self.message.clear();
            return true;
        }
        if self.page == Page::Overview {
            return false;
        }
        self.page = Page::Overview;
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
        true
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
        if self.nav.loaded {
            return;
        }
        self.nav.loaded = true;
        self.bindings.open(app, "");
        self.nav.focus = true;
        if let Some(key) = app.options.remove("_settings_tab")
            && let Some(tab) = SETTINGS_TABS.iter().position(|slug| key == *slug)
            && supported(tab)
        {
            self.nav.tab = tab;
        }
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
                self.bindings
                    .open(app, if id == "Item shortcuts" { "" } else { id });
                self.page = Page::Bindings;
            }
            "Shortcut" => self.page = Page::Shortcut,
            "Login" => self.page = Page::Login,
            _ => self.edit(app, key),
        }
    }
    pub(super) fn overview(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let query = ui.add(
            egui::TextEdit::singleline(&mut self.nav.needle)
                .font(egui::FontId::proportional(19.))
                .hint_text("Filter settings…")
                .desired_width(f32::INFINITY)
                .frame(false),
        );
        if std::mem::take(&mut self.nav.focus) {
            query.request_focus();
        }
        if query.changed() {
            self.nav.row = 0;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            let n = SETTINGS_TABS.len();
            let step = if ui.input(|i| i.modifiers.shift) {
                n - 1
            } else {
                1
            };
            loop {
                self.nav.tab = (self.nav.tab + step) % n;
                if supported(self.nav.tab) {
                    break;
                }
            }
            self.nav.row = 0;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (i, tab) in SETTINGS_TABS.iter().enumerate() {
                if supported(i)
                    && ui
                        .selectable_value(&mut self.nav.tab, i, title(tab))
                        .changed()
                {
                    self.nav.row = 0;
                }
            }
        });
        ui.add_space(6.);
        let term = self.nav.needle.trim().to_lowercase();
        let mut rows = Vec::new();
        let mut push = |tab, key: &'static str, label: String, value: String| {
            if (term.is_empty() && self.nav.tab == tab)
                || (!term.is_empty()
                    && (label.to_ascii_lowercase().contains(&term)
                        || key.to_ascii_lowercase().contains(&term)))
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
            push(tab, label, label.into(), String::new());
        }
        for spec in registry::specs() {
            let key = spec["key"].as_str().unwrap_or_default();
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
        if self.nav.tab == 3 || !term.is_empty() {
            let terms = term.split_whitespace().collect::<Vec<_>>();
            rows.extend(self.bindings.saved_rows(app, &terms));
        }
        let end = rows.len().saturating_sub(1);
        self.nav.row = self.nav.row.min(end);
        let (up, down, enter) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if up {
            self.nav.row = self.nav.row.saturating_sub(1);
        }
        if down {
            self.nav.row = (self.nav.row + 1).min(end);
        }
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt(("section", self.nav.tab, &term))
            .max_height((ui.available_height() - 30.).max(24.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                if rows.is_empty() {
                    ui.weak("No matching settings");
                }
                for (i, (key, label, value)) in rows.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 36.),
                        egui::Sense::click(),
                    );
                    let selected = i == self.nav.row;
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
                    let left = rect.left_center();
                    ui.painter().circle_filled(
                        left + egui::vec2(21., 0.),
                        11.,
                        egui::Color32::from_gray(69),
                    );
                    let text = ui.visuals().strong_text_color();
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
                    ui.painter().text(
                        rect.right_center() - egui::vec2(10., 0.),
                        egui::Align2::RIGHT_CENTER,
                        format!("{value}  ›"),
                        egui::FontId::proportional(13.),
                        ui.visuals().text_color(),
                    );
                    if response.clicked() || (selected && enter) {
                        self.nav.row = i;
                        action = Some(key.as_str());
                    }
                    if selected && (up || down) {
                        response.scroll_to_me(None);
                    }
                }
            });
        ui.horizontal(|ui| {
            ui.weak(if app.demo {
                "Settings  ·  Demo"
            } else {
                "Settings"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak("Section  Tab      Choose  Enter");
            });
        });
        if let Some(key) = action {
            self.activate(app, key);
        }
    }
}

fn editor(ui: &mut egui::Ui, spec: &Value, value: &mut Value, entry: &mut String) {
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
            ui.horizontal_wrapped(|ui| {
                let input = ui.add(
                    egui::TextEdit::singleline(entry)
                        .hint_text("Add an item")
                        .char_limit(1024),
                );
                let value = entry.trim();
                if (ui.button("Add").clicked()
                    || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    && !value.is_empty()
                    && list.len() < 1024
                    && !list.iter().any(|s| s == value)
                {
                    list.push(json!(value));
                    entry.clear();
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
    fn store(&mut self, app: &mut Launcher, reset: bool) -> Result<(), String> {
        let key = &self.nav.key;
        let spec = specs(key).ok_or("Unknown setting")?;
        let mut value = registry::validate(
            key,
            if reset {
                spec["default"].clone()
            } else {
                self.nav.draft.clone()
            },
        )?;
        if !app.demo {
            let args = [key.to_owned(), value.to_string()];
            let report = if reset {
                registry::command(&app.home.join("config"), false, "reset", &args[..1])?
            } else {
                registry::command(&app.home.join("config"), false, "set-json", &args)?
            };
            value = report["value"].clone();
        }
        if value == spec["default"] {
            app.options.remove(key);
        } else {
            app.options.insert(key.clone(), value.clone());
        }
        self.nav.draft = value;
        Ok(())
    }
    pub(super) fn option(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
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
        editor(ui, spec, &mut self.nav.draft, &mut self.nav.entry);
        ui.horizontal_wrapped(|ui| {
            let save = ui.button("Save").clicked();
            let reset = ui.button("Restore default").clicked();
            if save || reset {
                let result = self.store(app, reset);
                self.report(
                    result,
                    if app.demo {
                        "Preview updated"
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
            ui.heading("Aliases");
            if app.profile.aliases().is_empty() {
                ui.weak("No aliases");
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (key, alias) in app.profile.aliases() {
                    let item = app.preference_rows().iter().find(|item| item.key == *key);
                    let label = item.map_or(key.as_str(), |r| &r.title);
                    if ui.button(format!("{alias}   ·   {label}")).clicked() {
                        self.page = if item.is_some_and(|item| item.kind == "app") {
                            Page::Apps
                        } else {
                            Page::Commands
                        };
                        self.filter = alias.clone();
                        self.selected.clear();
                    }
                }
            });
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
                            editor(ui, spec, &mut self.nav.draft[key], &mut self.nav.entry);
                        });
                    }
                }
            }
            _ => {}
        }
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
