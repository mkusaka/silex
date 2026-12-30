//! Desktop settings. Demo edits affect only the in-memory profile.
mod aliases;
#[cfg(feature = "capture")]
mod cards;
pub(crate) mod contrast;
mod sections;
mod shortcuts;
mod stepper;
#[cfg(feature = "capture")]
pub use cards::{draw_card, prepare_card};
use eframe::egui::{self, Color32, RichText};
use silex::{Launcher, search::Profile, settings};

#[derive(Default, PartialEq, Eq, Copy, Clone)]
enum Page {
    #[default]
    Overview,
    Option,
    Proof,
    Bindings,
    Apps,
    Commands,
    Shortcut,
    Login,
    Ranking,
}

#[derive(Default)]
pub struct Preferences {
    page: Page,
    nav: sections::Nav,
    bindings: shortcuts::ItemShortcuts,
    filter: String,
    selected: String,
    alias: String,
    editing_alias: bool,
    shortcut: Option<String>,
    recording: bool,
    confirm: bool,
    message: String,
    failed: bool,
}

fn persist(app: &Launcher, words: &[&str]) -> Result<(), String> {
    if app.demo {
        return Ok(());
    }
    let args: Vec<_> = words.iter().map(|s| s.to_string()).collect();
    settings::cli(&args, &app.home).map(|_| ())
}

/// These are the only OS destinations. No target comes from a saved profile.
fn login_panel(os: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match os {
        "macos" => Some((
            "Launch at Login",
            "/usr/bin/open",
            "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
        )),
        "windows" => Some((
            "Start with Windows",
            "explorer.exe",
            "ms-settings:startupapps",
        )),
        _ => None,
    }
}

fn open_login_panel(os: &str, demo: bool) -> Result<(), String> {
    use std::process::{Command, Stdio};
    if demo {
        return Err("System settings are disabled in demo mode.".into());
    }
    let (_, program, uri) = login_panel(os).ok_or("Login settings unavailable.")?;
    let mut child = Command::new(program)
        .arg(uri)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Cannot open login settings.")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl Preferences {
    pub(crate) fn editing(&self) -> bool {
        self.editing_alias
            || self.preset_open()
            || self.recording
            || self.confirm
            || self.page == Page::Option
            || self.page == Page::Bindings && self.bindings.editing()
    }

    pub fn open_shortcut(&mut self, ranking: bool) {
        self.leave_settings();
        self.page = if ranking {
            Page::Ranking
        } else {
            Page::Shortcut
        };
        self.confirm = ranking;
        self.recording = false;
        self.message.clear();
    }
    fn report(&mut self, result: Result<(), String>, success: &str) {
        self.failed = result.is_err();
        self.message = result.err().unwrap_or_else(|| success.into());
    }

    fn update(
        &mut self,
        app: &mut Launcher,
        args: &[&str],
        change: impl FnOnce(&mut Profile) -> Result<(), String>,
    ) {
        let mut next = app.profile.clone();
        let result = change(&mut next).and_then(|_| persist(app, args));
        if result.is_ok() {
            app.profile = next;
        }
        self.report(result, if app.demo { "Preview updated" } else { "Saved" });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        self.show_with_summon(ui, app, |app, spec| {
            persist(app, &["hotkey", spec]).map(|()| "Saved · restart to apply".to_owned())
        });
    }

    pub(crate) fn show_with_summon(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        self.init_settings(app);
        if self.page == Page::Overview {
            self.overview(ui, app, apply);
            return;
        }
        if self.page == Page::Option {
            self.option(ui, app);
            return;
        }
        if self.page == Page::Bindings {
            self.bindings.show(ui, app);
            return;
        }
        if self.page == Page::Proof {
            self.proof(ui, app);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Settings");
            if app.demo {
                ui.weak("Demo · changes stay in memory");
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (page, label) in [
                (Page::Apps, "Applications"),
                (Page::Commands, "Commands"),
                (Page::Shortcut, "Shortcut"),
                (Page::Ranking, "Ranking"),
                (Page::Login, "Login"),
            ] {
                if ui.selectable_value(&mut self.page, page, label).changed() {
                    self.confirm = false;
                    self.recording = false;
                    self.message.clear();
                    self.filter.clear();
                    self.selected.clear();
                }
            }
        });
        ui.separator();
        if !self.message.is_empty() {
            let color = if self.failed {
                ui.visuals().error_fg_color
            } else {
                Color32::from_rgb(155, 220, 204)
            };
            ui.colored_label(color, &self.message);
        }
        match self.page {
            Page::Overview | Page::Option | Page::Proof | Page::Bindings => {}
            Page::Apps | Page::Commands => self.items(ui, app),
            Page::Shortcut => self.shortcut(ui, app, apply),
            Page::Login => self.login(ui, app),
            Page::Ranking => {
                ui.heading("Learned ranking");
                ui.label("Clear launch frequency and query preferences for every result. Pins, hidden items and aliases will remain.");
                if self.confirm {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Confirm reset").clicked() {
                            self.update(app, &["reset", "usage"], |p| {
                                p.reset_usage();
                                Ok(())
                            });
                            self.confirm = false;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm = false;
                        }
                    });
                } else if ui.button("Reset all usage…").clicked() {
                    self.confirm = true
                }
            }
        }
    }

    fn items(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let kind = if self.page == Page::Apps {
            "app"
        } else {
            "command"
        };
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .id_salt("preferences_filter")
                .desired_width(f32::INFINITY)
                .hint_text("Filter by name or alias"),
        );
        if filter.changed() {
            self.message.clear();
            self.confirm = false;
        }
        let needle = self.filter.trim().to_lowercase();
        let rows = app.preference_rows();
        let ids: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                (row.kind == kind
                    && (needle.is_empty()
                        || row.title.to_lowercase().contains(&needle)
                        || app
                            .profile
                            .aliases()
                            .get(&row.key)
                            .is_some_and(|a| a.contains(&needle))))
                .then_some(i)
            })
            .collect();
        if ids.is_empty() {
            ui.weak("No matching items");
            return;
        }
        let active = ids
            .iter()
            .position(|&i| rows[i].key == self.selected)
            .unwrap_or(0);
        let mut current = active;
        if filter.has_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                current = (current + 1).min(ids.len() - 1)
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                current = current.saturating_sub(1)
            }
        }
        let height = ui.available_height();
        ui.columns(2, |cols| {
            let mut choice = current;
            egui::ScrollArea::vertical()
                .id_salt(("preference_rows", kind, &needle))
                .max_height(height)
                .show_rows(&mut cols[0], 26., ids.len(), |ui, range| {
                    for pos in range {
                        let row = &app.preference_rows()[ids[pos]];
                        let suffix = if app.profile.hidden().contains(&row.key) {
                            " · Hidden"
                        } else if app.profile.pins().contains(&row.key) {
                            " · Pinned"
                        } else {
                            ""
                        };
                        let res = ui
                            .add_sized(
                                [ui.available_width(), 26.],
                                egui::Button::selectable(
                                    current == pos,
                                    format!("{}{suffix}", row.title),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&row.detail);
                        if res.clicked() {
                            choice = pos
                        }
                        if active != current && current == pos {
                            res.scroll_to_me(None)
                        }
                    }
                });
            let row = &app.preference_rows()[ids[choice]];
            let key = row.key.clone();
            let title = row.title.clone();
            if self.selected != key {
                self.selected = key.clone();
                self.alias = app.profile.aliases().get(&key).cloned().unwrap_or_default();
                self.confirm = false;
                self.message.clear();
            }
            egui::ScrollArea::vertical()
                .id_salt("preference_editor")
                .max_height(height)
                .show(&mut cols[1], |ui| {
                    ui.label(RichText::new(title).size(18.).strong());
                    ui.add(egui::Label::new(RichText::new(&key).weak().small()).truncate())
                        .on_hover_text(&key);
                    ui.separator();
                    ui.label("Search alias");
                    let input = ui.add(
                        egui::TextEdit::singleline(&mut self.alias)
                            .id_salt(("alias", &key))
                            .desired_width(f32::INFINITY)
                            .hint_text("Short name"),
                    );
                    ui.horizontal_wrapped(|ui| {
                        let save = ui.button("Save alias").clicked()
                            || (input.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        let clear = ui.button("Clear").clicked();
                        if save || clear {
                            let value = if clear {
                                String::new()
                            } else {
                                self.alias.trim().to_lowercase()
                            };
                            let mut args = vec!["unalias", key.as_str()];
                            if !value.is_empty() {
                                args = vec!["alias", &key, &value]
                            }
                            self.update(app, &args, |p| {
                                p.set_alias(&key, &value).map_err(String::from)
                            });
                            if !self.failed {
                                self.alias = value
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        let pinned = app.profile.pins().contains(&key);
                        if ui
                            .button(if pinned { "Unpin" } else { "Pin first" })
                            .clicked()
                        {
                            self.update(app, &[if pinned { "unpin" } else { "pin" }, &key], |p| {
                                if pinned {
                                    p.unpin(&key)
                                } else {
                                    p.pin(&key, 0)
                                }
                                Ok(())
                            })
                        }
                        let hidden = app.profile.hidden().contains(&key);
                        if ui.button(if hidden { "Unhide" } else { "Hide" }).clicked() {
                            self.update(
                                app,
                                &[if hidden { "unhide" } else { "hide" }, &key],
                                |p| {
                                    p.hide(&key, !hidden);
                                    Ok(())
                                },
                            );
                        }
                    });
                    if settings::bindings::target(app, &key).is_some()
                        && ui.button("Edit item shortcut").clicked()
                    {
                        self.bindings.open(app, &key);
                        self.page = Page::Bindings;
                    }
                    if self.confirm {
                        ui.label("Clear learning for this item?");
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Confirm").clicked() {
                                self.update(app, &["reset", "usage", &key], |p| {
                                    p.reset_item(&key);
                                    Ok(())
                                });
                                self.confirm = false;
                            }
                            if ui.button("Cancel").clicked() {
                                self.confirm = false;
                            }
                        });
                    } else if ui.button("Reset item usage…").clicked() {
                        self.confirm = true;
                    }
                });
        });
    }

    fn login(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let os = std::env::consts::OS;
        let Some((title, _, _)) = login_panel(os) else {
            ui.heading("Launch at Login");
            ui.label("Login items are managed by your desktop environment. Silex supports this preference on macOS and Windows.");
            return;
        };
        ui.heading(title);
        ui.label("System Settings controls startup. Saving a preference here only records your choice in this profile.");
        if os == "macos" {
            ui.label("In Login Items, add or remove the installed Silex.app under Open at Login.");
        } else {
            ui.label("In Startup Apps, change Silex if it appears. The portable ZIP does not register a startup entry.");
        }
        if app.demo {
            ui.weak("Login preferences and system settings are disabled in demo mode.");
            return;
        }
        let mut desired = app
            .options
            .get("launch_at_login")
            .and_then(|v| v.as_bool())
            .unwrap_or_default();
        if ui
            .checkbox(&mut desired, "Remember that I want Silex to start at login")
            .changed()
        {
            let result = settings::registry::command(
                &app.home.join("config"),
                false,
                "set",
                &["launch_at_login".into(), desired.to_string()],
            )
            .map(|_| {
                app.options.insert("launch_at_login".into(), desired.into());
            });
            self.report(
                result,
                "Preference saved. Check the actual setting in the OS.",
            );
        }
        let label = if os == "macos" {
            "Open Login Items"
        } else {
            "Open Startup Apps"
        };
        if ui.button(label).clicked() {
            self.report(open_login_panel(os, app.demo), "Requested system settings.");
        }
    }

    fn shortcut(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        ui.heading("Global shortcut");
        ui.label("Use Ctrl, Alt or Super with one key, or press F1–F20.");
        if app.demo {
            ui.weak("Shortcut changes are disabled in demo mode.");
            return;
        }
        if self.shortcut.is_none() {
            match settings::cli(&["hotkey".into()], &app.home).and_then(|data| {
                serde_json::from_str::<serde_json::Value>(&data).map_err(|e| e.to_string())
            }) {
                Ok(data) => {
                    self.shortcut = Some(data["hotkey"].as_str().unwrap_or_default().to_string())
                }
                Err(e) => {
                    // Record Hotkey can arm capture before the initial read.
                    self.recording = false;
                    self.report(Err(e), "");
                    return;
                }
            }
        }
        let Some(spec) = &mut self.shortcut else {
            return;
        };
        if self.recording {
            use shortcuts::Capture;
            let key = shortcuts::capture(ui, app);
            shortcuts::held_modifiers(ui);
            ui.label("Press a shortcut. Enter or Escape stops recording. Backspace stages the default shortcut.");
            if ui.button("Stop recording").clicked() || key == Some(Capture::Finish) {
                self.recording = false;
                self.message.clear();
            } else {
                match key {
                    Some(Capture::Clear) => {
                        *spec = "default".into();
                        self.recording = false;
                        self.failed = false;
                        self.message = "Restore default · Save shortcut to apply".into();
                    }
                    Some(Capture::Chord(Ok(value))) => {
                        *spec = value;
                        self.recording = false;
                        self.failed = false;
                        self.message.clear();
                    }
                    Some(Capture::Chord(Err(error))) => {
                        self.message = error;
                        self.failed = true;
                    }
                    _ => (),
                }
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut *spec);
            if ui.button("Record").clicked() {
                self.recording = true;
                self.message.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            let presets: &[&str] = if cfg!(windows) {
                &["Alt+Space", "Ctrl+Space"]
            } else {
                &["Super+Space", "Alt+Space", "Ctrl+Space"]
            };
            for &preset in presets {
                if ui.button(format!("Use {preset}")).clicked() {
                    *spec = preset.into();
                    self.message.clear();
                }
            }
        });
        if cfg!(target_os = "macos") && spec == "Super+Space" {
            ui.weak("If Spotlight uses this shortcut, change it in System Settings first.");
        }
        let mut save = ui.button("Save shortcut").clicked();
        if ui.button("Restore default").clicked() {
            *spec = "default".into();
            save = true;
        }
        if save {
            match apply(app, spec) {
                Ok(message) => {
                    self.shortcut = None;
                    self.report(Ok(()), &message);
                }
                Err(message) => self.report(Err(message), ""),
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, FullOutput, PointerButton, RawInput, Rect, Shape, Vec2};
    use std::{fs, path::PathBuf};

    struct Fixture {
        app: Launcher,
        panel: Preferences,
        ctx: Context,
        path: PathBuf,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
    impl Fixture {
        fn new(demo: bool) -> Self {
            let path = std::env::temp_dir().join(format!(
                "silex-prefs-{demo}-{}-{}",
                std::process::id(),
                getrandom::u64().unwrap()
            ));
            fs::create_dir(&path).unwrap();
            let mut app = Launcher::new(path.clone(), true);
            app.demo = demo;
            Self {
                app,
                panel: Preferences::default(),
                ctx: Context::default(),
                path,
            }
        }
        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Default::default(),
                    Vec2::new(750., 460.),
                )),
                events,
                ..Default::default()
            };
            self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| self.panel.show(ui, &mut self.app));
            })
        }
        fn click(&mut self, label: &str) {
            self.frame(vec![]);
            let output = self.frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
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
        fn type_text(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())]);
        }
    }

    #[test]
    fn login_settings_are_fixed_destinations_and_disabled_in_demo() {
        assert!(login_panel("linux").is_none());
        assert_eq!(login_panel("windows").unwrap().2, "ms-settings:startupapps");
        assert_eq!(
            login_panel("macos").unwrap().2,
            "x-apple.systempreferences:com.apple.LoginItems-Settings.extension"
        );
        for os in ["macos", "windows"] {
            assert!(open_login_panel(os, true).is_err());
        }
    }

    #[test]
    fn demo_settings_tabs_and_pages_render_without_disk() {
        for (flag, names) in [
            ("--settings-tab", crate::startup::SETTINGS_TABS),
            ("--settings-page", crate::startup::SETTINGS_PAGES),
        ] {
            for &name in names {
                let mut f = Fixture::new(true);
                let mut start = crate::startup::Start::default();
                let mut args = vec![flag.to_string(), name.to_string()];
                assert!(start.parse(&mut args).unwrap());
                assert!(args.is_empty());
                start.apply(&mut f.app).unwrap();
                assert_eq!(f.app.mode, "settings");
                assert!(!f.frame(vec![]).shapes.is_empty(), "{name}");
                if flag == "--settings-page" {
                    assert!(f.panel.back(), "{name}");
                }
                assert_eq!(f.path.read_dir().unwrap().count(), 0);
            }
        }
    }

    #[test]
    fn settings_start_checks_values_and_rejects_fixtures_in_live_mode() {
        let mut start = crate::startup::Start::default();
        assert!(
            start
                .parse(&mut vec!["--settings-tab".into(), "oops".into()])
                .is_err()
        );
        assert!(start.parse(&mut vec!["--settings-page".into()]).is_err());
        assert!(
            start
                .parse(&mut vec!["--settings-page".into(), "currency".into()])
                .unwrap()
        );
        let mut f = Fixture::new(false);
        assert!(start.apply(&mut f.app).is_err());
        assert_eq!(f.path.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn unavailable_aliases_can_be_renamed_and_removed_without_showing_paths() {
        let mut f = Fixture::new(false);
        let missing = "app:private-marker/Orbit.app";
        for (key, alias) in [(missing, "aa"), ("command:clipboard", "cb")] {
            f.app.profile.set_alias(key, alias).unwrap();
            persist(&f.app, &["alias", key, alias]).unwrap();
        }
        f.click("Search");
        f.click("Aliases");
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let output = f.frame(Vec::new());
        assert!(output.shapes.iter().all(|shape| !matches!(&shape.shape, Shape::Text(t) if t.galley.text().contains("private-marker"))));
        f.frame(vec![key(egui::Key::ArrowDown)]);
        assert_eq!(f.panel.selected, "command:clipboard");
        f.frame(vec![key(egui::Key::ArrowUp)]);
        assert_eq!(f.panel.selected, missing);
        f.frame(vec![key(egui::Key::Enter)]);
        assert!(f.panel.editing_alias);
        assert!(f.panel.back() && !f.panel.editing_alias);
        f.click("aa   ·   Unavailable · Orbit");
        f.panel.alias = "zz".into();
        f.click("Save alias");
        assert_eq!(f.app.profile.aliases()[missing], "zz");
        f.frame(vec![key(egui::Key::Backspace)]);
        assert_eq!(f.panel.selected, "command:clipboard");
        assert!(!f.app.profile.aliases().contains_key(missing));
        let saved = settings::cli(&["show".into()], &f.path).unwrap();
        let data: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            data["aliases"],
            serde_json::json!({"command:clipboard":"cb"})
        );
    }

    #[test]
    fn assistive_click_opens_the_filtered_setting_without_writing() {
        use egui::accesskit::{Action, ActionRequest, Role, Toggled};
        let mut f = Fixture::new(true);
        f.ctx.enable_accesskit();
        f.frame(vec![]);
        f.type_text("accent");
        let tree = f.frame(vec![]).platform_output.accesskit_update.unwrap();
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Accent"))
            .expect("filtered preference");
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.description(), Some("sapphire"));
        assert_eq!(node.toggled(), Some(Toggled::True));
        assert!(node.supports_action(Action::Click));
        f.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target: *id,
            data: None,
        })]);
        assert!(f.panel.page == Page::Option);
        assert_eq!(f.path.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn assistive_focus_keeps_the_row_active_until_typing_resumes() {
        use egui::accesskit::{Action, ActionRequest, Toggled};
        let mut f = Fixture::new(true);
        f.ctx.enable_accesskit();
        f.type_text("clipboard.");
        let tree = f.frame(vec![]).platform_output.accesskit_update.unwrap();
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Retention"))
            .unwrap();
        assert!(node.supports_action(Action::Focus));
        f.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Focus,
            target: *id,
            data: None,
        })]);
        let settled = f.frame(vec![]).platform_output.accesskit_update.unwrap();
        assert_eq!(settled.focus, *id);
        assert!(
            settled
                .nodes
                .iter()
                .any(|(target, n)| target == id && n.toggled() == Some(Toggled::True))
        );
        assert!(f.panel.page == Page::Overview);
        let typed = f
            .frame(vec![Event::Text("ignored_apps".into())])
            .platform_output
            .accesskit_update
            .unwrap();
        assert_ne!(typed.focus, *id);
        assert!(
            typed
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Ignored Apps"))
        );
        assert!(
            !typed
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Retention"))
        );
    }

    #[test]
    fn stale_assistive_action_cannot_open_replacement_setting() {
        use egui::accesskit::{Action, ActionRequest};
        let mut f = Fixture::new(true);
        f.ctx.enable_accesskit();
        f.type_text("accent");
        let nodes = f
            .frame(vec![])
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes;
        let (id, _) = nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Accent"))
            .unwrap();
        assert!(f.panel.back());
        f.type_text("retention");
        let frame = f.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target: *id,
            data: None,
        })]);
        assert!(f.panel.page == Page::Overview);
        assert!(
            frame
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes
                .iter()
                .any(|(new, n)| new != id && n.label() == Some("Retention"))
        );
    }

    #[test]
    fn overview_filters_saved_shortcuts_and_opens_the_matching_item() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        fs::create_dir_all(&config).unwrap();
        let file = config.join("item-hotkeys.json");
        fs::write(
            &file,
            r#"{"command:clipboard":"Ctrl+Shift+V","command:emoji":"F13"}"#,
        )
        .unwrap();
        f.frame(Vec::new());
        f.type_text("clipboard keybind shift");
        f.click("Ctrl+Shift+V  ›");
        assert!(f.panel.page == Page::Bindings);
        assert!(f.panel.editing());
        f.click("Remove shortcut");
        let data = settings::bindings::load(&config).unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data["command:emoji"], "F13");
    }

    #[test]
    fn space_activates_empty_search_but_separates_terms_in_a_filter() {
        let mut f = Fixture::new(true);
        f.frame(Vec::new());
        f.panel.bindings.example("hotkeys");
        f.click("Hotkeys");
        f.type_text("clipboard");
        f.type_text(" ");
        f.type_text("keybind");
        assert!(f.panel.page == Page::Overview);
        f.frame(vec![Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        assert!(f.panel.page == Page::Bindings && f.panel.editing());
        let mut f = Fixture::new(true);
        f.click("Hotkeys");
        f.type_text(" ");
        assert!(f.panel.page == Page::Shortcut);
    }

    #[test]
    fn changing_history_limits_requires_enter_and_escape_cancels_the_proposal() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        f.frame(Vec::new());
        f.type_text("retention");
        let press = |key| {
            [true, false]
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .to_vec()
        };
        f.frame(press(egui::Key::ArrowLeft));
        assert!(f.panel.back());
        assert!(!config.join("control-settings.json").exists());
        f.frame(press(egui::Key::ArrowRight));
        assert!(!config.join("control-settings.json").exists());
        f.frame(press(egui::Key::Enter));
        assert_eq!(
            settings::registry::overrides(&config).unwrap()["clipboard.retention"],
            "1y"
        );
        assert!(f.panel.page == Page::Overview);
    }

    fn primary_backspace() -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            })
            .into()
    }

    #[test]
    fn summon_reset_uses_live_callback_and_rechecks_both_saved_sources() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        fs::create_dir_all(&config).unwrap();
        let file = config.join("hotkey.txt");
        let typed = config.join("control-settings.json");
        fs::write(&file, "Alt+Space\n").unwrap();
        fs::write(&typed, r#"{"summon_hotkey":"opt+k"}"#).unwrap();
        f.app.options.insert("summon_hotkey".into(), "opt+k".into());
        f.frame(vec![]);
        f.type_text("shortcut");
        f.frame(vec![]);
        let mut calls = Vec::new();
        let _ = f.ctx.run(
            RawInput {
                events: primary_backspace(),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    f.panel.show_with_summon(ui, &mut f.app, |_, spec| {
                        calls.push(spec.to_owned());
                        Err("Shortcut unavailable".into())
                    });
                });
            },
        );
        assert_eq!(calls, ["default"]);
        assert!(f.panel.failed);
        assert_eq!(f.app.options["summon_hotkey"], "opt+k");
        f.frame(vec![]);
        fs::write(&file, "Alt+J\n").unwrap();
        f.frame(primary_backspace());
        assert!(f.panel.failed);
        assert_eq!(fs::read_to_string(&file).unwrap(), "Alt+J\n");
        assert_eq!(
            settings::registry::hotkey(&config).as_deref(),
            Some("Alt+K")
        );
        f.frame(vec![]);
        f.frame(primary_backspace());
        assert!(!f.panel.failed);
        assert!(settings::registry::hotkey(&config).is_none());
        assert!(fs::read_to_string(file).unwrap().is_empty());
        assert!(!f.app.options.contains_key("summon_hotkey"));
        assert!(f.panel.back());
    }

    #[test]
    fn auto_demo_and_ime_do_not_reset_summon() {
        for (demo, composing, saved) in [
            (false, false, false),
            (true, false, true),
            (false, true, true),
        ] {
            let mut f = Fixture::new(demo);
            let config = f.path.join("config");
            fs::create_dir_all(&config).unwrap();
            let file = config.join("hotkey.txt");
            if saved {
                fs::write(&file, "Alt+Space\n").unwrap();
            }
            f.frame(vec![]);
            f.type_text("shortcut");
            f.frame(vec![]);
            f.ctx
                .data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), composing));
            let _ = f.ctx.run(
                RawInput {
                    events: primary_backspace(),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        f.panel
                            .show_with_summon(ui, &mut f.app, |_, _| panic!("unexpected reset"));
                    });
                },
            );
            assert_eq!(file.exists(), saved);
        }
    }

    #[test]
    fn duplicate_chords_are_reviewable_but_cannot_be_saved_or_registered() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        fs::create_dir_all(&config).unwrap();
        let file = config.join("item-hotkeys.json");
        let raw = r#"{"command:clipboard":"Ctrl+Shift+V","command:emoji":"shift+control+v"}"#;
        fs::write(&file, raw).unwrap();
        f.frame(Vec::new());
        let rows = f.panel.bindings.saved_rows(&f.app, &["clipboard"]);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].2.to_lowercase().contains("conflict with emoji"));
        assert!(settings::bindings::load(&config).is_err());
        assert!(
            f.panel
                .bindings
                .remove_saved(&f.app, "command:clipboard")
                .is_err()
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), raw);
        fs::write(file, r#"{"command:clipboard":"Ctrl+Ctrl+V"}"#).unwrap();
        assert!(settings::bindings::review(&config).is_err());
    }

    #[test]
    fn summon_alias_opens_actions_and_the_portable_editor_from_the_keyboard() {
        let mut f = Fixture::new(false);
        f.frame(vec![]);
        f.type_text("summon_hotkey");
        f.frame(vec![]);
        let key = |key, modifiers| {
            [true, false]
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .into()
        };
        f.frame(key(egui::Key::K, egui::Modifiers::COMMAND));
        if cfg!(any(windows, target_os = "macos")) {
            f.frame(key(egui::Key::ArrowUp, egui::Modifiers::NONE));
            f.frame(key(egui::Key::Enter, egui::Modifiers::NONE));
            assert!(f.panel.page == Page::Option);
            assert!(f.panel.back());
            f.frame(vec![]);
            f.frame(key(egui::Key::K, egui::Modifiers::COMMAND));
            assert!(f.panel.back());
        }
        f.frame(key(egui::Key::Enter, egui::Modifiers::NONE));
        assert!(f.panel.page == Page::Shortcut);
    }

    #[test]
    fn filtered_binding_removal_keeps_the_filter_and_checks_saved_state() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("hotkey.txt"), "Alt+Space\n").unwrap();
        let file = config.join("item-hotkeys.json");
        fs::write(
            &file,
            r#"{"command:clipboard":"Ctrl+Shift+V","command:emoji":"F13"}"#,
        )
        .unwrap();
        f.frame(vec![]);
        f.type_text("clipboard keybind shift");
        let changed = r#"{"command:clipboard":"Ctrl+Shift+V","command:emoji":"F14"}"#;
        fs::write(&file, changed).unwrap();
        f.frame(primary_backspace());
        assert_eq!(fs::read_to_string(&file).unwrap(), changed);
        assert!(f.panel.failed);
        f.panel.bindings.open(&f.app, "");
        f.frame(vec![]);
        f.frame(primary_backspace());
        let remaining = settings::bindings::load(&config).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining["command:emoji"], "F14");
        assert!(f.panel.page == Page::Overview);
        assert!(f.panel.back());
        assert!(!f.panel.back());
    }

    #[test]
    fn row_remove_mark_drops_only_the_filtered_demo_binding() {
        let mut f = Fixture::new(true);
        f.panel.bindings.example("hotkeys");
        f.frame(vec![]);
        f.type_text("clipboard keybind shift");
        f.click("×");
        let remain = f.panel.bindings.saved_rows(&f.app, &[]);
        assert_eq!(remain.len(), 1);
        assert_eq!(remain[0].0, "command:emoji");
        assert!(!f.path.join("config/item-hotkeys.json").exists());
    }

    #[test]
    fn space_presets_change_only_the_draft() {
        let mut f = Fixture::new(false);
        f.click("Hotkeys");
        f.click("Shortcut");
        if !cfg!(windows) {
            f.click("Use Super+Space");
            assert_eq!(f.panel.shortcut.as_deref(), Some("Super+Space"));
        }
        f.click("Use Alt+Space");
        assert_eq!(f.panel.shortcut.as_deref(), Some("Alt+Space"));
        f.click("Use Ctrl+Space");
        assert_eq!(f.panel.shortcut.as_deref(), Some("Ctrl+Space"));
        let path = f.path.join("config/hotkey.txt");
        assert!(!path.exists());
        f.click("Save shortcut");
        assert_eq!(fs::read_to_string(path).unwrap().trim(), "Ctrl+Space");
    }

    #[test]
    fn unreadable_shortcut_disarms_capture_without_suspending_items() {
        let mut f = Fixture::new(false);
        fs::create_dir_all(f.path.join("config/hotkey.txt")).unwrap();
        f.panel.open_shortcut(false);
        f.panel.recording = true;
        f.frame(Vec::new());
        assert!(f.panel.failed);
        assert!(!f.panel.recording);
        #[cfg(feature = "hotkeys")]
        assert_eq!(f.panel.recording_scope(true, false), (false, false));
    }

    #[test]
    fn recorder_backspace_stages_the_default_without_writing_it() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        fs::create_dir_all(&config).unwrap();
        let path = config.join("hotkey.txt");
        fs::write(&path, "Alt+K\n").unwrap();
        f.click("Hotkeys");
        f.click("Shortcut");
        f.click("Record");
        f.frame(vec![Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        assert!(!f.panel.recording);
        assert_eq!(f.panel.shortcut.as_deref(), Some("default"));
        assert_eq!(fs::read_to_string(path).unwrap(), "Alt+K\n");
    }

    #[test]
    fn recording_is_cancelable_and_only_saving_changes_the_shortcut() {
        let mut f = Fixture::new(false);
        f.click("Hotkeys");
        f.click("Shortcut");
        f.click("Record");
        assert!(f.panel.recording);
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        f.frame(vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
        assert!(f.panel.recording);
        assert!(f.panel.back());
        assert!(f.panel.page == Page::Shortcut && !f.panel.recording);
        f.click("Record");
        f.frame(vec![key(egui::Key::F13, egui::Modifiers::NONE)]);
        assert_eq!(f.panel.shortcut.as_deref(), Some("F13"));
        f.click("Record");
        f.frame(vec![key(
            egui::Key::Questionmark,
            egui::Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        )]);
        assert_eq!(f.panel.shortcut.as_deref(), Some("Ctrl+Shift+/"));
        let path = f.path.join("config/hotkey.txt");
        assert!(!path.exists());
        f.click("Save shortcut");
        assert_eq!(fs::read_to_string(path).unwrap().trim(), "Ctrl+Shift+/");
        assert!(f.panel.back());
        f.click("Item shortcuts");
        f.click("Record");
        assert!(f.panel.back());
        assert!(f.panel.page == Page::Bindings);
        assert!(f.panel.back());
        assert!(f.panel.page == Page::Overview);
    }
    #[test]
    fn item_shortcut_round_trip_and_explicit_transfer() {
        let mut f = Fixture::new(false);
        let config = f.path.join("config");
        f.click("Hotkeys");
        f.click("Item shortcuts");
        f.click("Filter by item or shortcut");
        f.type_text("Clipboard");
        f.click("Record");
        f.frame(vec![Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        }]);
        f.click("Assign shortcut");
        let saved = settings::bindings::load(&config).unwrap();
        assert_eq!(saved["command:clipboard"], "Ctrl+Shift+V");
        assert!(f.panel.back());
        f.click("Item shortcuts");
        f.click("Filter by item or shortcut");
        f.type_text("Emoji");
        f.click("Ctrl+Shift+V");
        f.type_text("Ctrl+Shift+V");
        f.click("Assign shortcut");
        assert_eq!(settings::bindings::load(&config).unwrap(), saved);
        f.click("Replace");
        let moved = settings::bindings::load(&config).unwrap();
        assert!(!moved.contains_key("command:clipboard"));
        assert_eq!(moved["command:emoji"], "Ctrl+Shift+V");
        assert!(settings::bindings::save(&config, &saved, "command:emoji", None, None).is_err());
        f.click("Remove shortcut");
        assert!(settings::bindings::load(&config).unwrap().is_empty());
    }

    #[test]
    fn settings_typed_option_persistence() {
        let mut f = Fixture::new(false);
        f.click("Default Currency");
        f.click("JPY");
        f.click("Save");
        let config = f.path.join("config");
        assert_eq!(
            settings::registry::overrides(&config).unwrap()["default_currency"],
            "JPY"
        );
        assert_eq!(f.app.options["default_currency"], "JPY");
        f.click("Restore default");
        assert!(
            !settings::registry::overrides(&config)
                .unwrap()
                .contains_key("default_currency")
        );
        assert!(!f.app.options.contains_key("default_currency"));
    }

    #[test]
    fn demo_preview_uses_only_synthetic_state() {
        let mut f = Fixture::new(true);
        f.click("Search");
        f.click("Applications");
        f.click("Filter by name or alias");
        f.type_text("safari");
        assert_eq!(f.panel.filter, "safari");
        let id = f.panel.selected.clone();
        f.click("Short name");
        f.type_text("sf");
        f.click("Save alias");
        assert_eq!(f.app.profile.aliases()[&id], "sf");
        f.click("Pin first");
        assert_eq!(
            f.app.profile.pins(),
            &[
                id.clone(),
                "app:Notes.app".into(),
                "app:Terminal.app".into()
            ]
        );
        f.click("Hide");
        assert!(f.app.profile.hidden().contains(&id));
        f.click("Unhide");
        assert!(!f.app.profile.hidden().contains(&id));
        f.app.profile.record(&id, "test", 100);
        f.click("Ranking");
        f.click("Reset all usage…");
        assert_eq!(f.app.profile.global_score(&id, 100), 1.);
        f.click("Confirm reset");
        assert_eq!(f.app.profile.global_score(&id, 100), 0.);
        f.click("Shortcut");
        f.click("Login");
        assert!(f.panel.page == Page::Login);
        assert_eq!(f.path.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn settings_clicks_persist_in_an_isolated_profile() {
        let mut f = Fixture::new(false);
        f.click("Search");
        f.click("Commands");
        f.click("Pin first");
        let id = f.panel.selected.clone();
        assert!(id.starts_with("command:"));
        let saved = settings::cli(&[], &f.path).unwrap();
        assert!(saved.contains(&id));
        f.click("Shortcut");
        f.click("Restore default");
        assert_eq!(
            settings::cli(&["hotkey".into()], &f.path).unwrap(),
            serde_json::json!({"hotkey":settings::default_shortcut()}).to_string()
        );
    }
}
