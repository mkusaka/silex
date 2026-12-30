mod actions;
pub mod bench;
mod bridge;
#[cfg(feature = "capture")]
pub mod capture;
pub(crate) mod demo_edit;
mod demo_io;
pub(crate) mod fonts;
mod inspect_keys;
mod layout;
mod mode_keys;
pub mod motion;
mod native_ui;
pub(crate) mod navigation;
mod pin_keys;
mod private_hits;
mod quicklink;
mod rescan;
pub(crate) mod results;
mod screen_share;
mod script_ui;
pub(crate) mod session;
mod shader;
mod studio;
mod tour;
use eframe::egui::{self, Color32, Key, RichText, ViewportCommand};
use silex::{Action, Launcher, Row};

pub fn show(app: Launcher, query: String) -> Result<(), String> {
    launch(app, query, false)
}
pub fn launch(app: Launcher, query: String, mcp: bool) -> Result<(), String> {
    run(app, query, mcp.then_some(bridge::Transport::Stdio), None)
}
#[cfg(any(unix, windows))]
pub fn serve(app: Launcher, query: String, path: &std::path::Path) -> Result<(), String> {
    let (_endpoint, server) = silex::control::socket::listen(path).map_err(|e| e.to_string())?;
    run(app, query, Some(bridge::Transport::Socket(server)), None)
}
pub fn dev(mut app: Launcher, session: silex::dev_session::Session) -> Result<(), String> {
    session.initial.enter(&mut app)?;
    run(app, String::new(), None, Some(session))
}
fn run(
    app: Launcher,
    query: String,
    transport: Option<bridge::Transport>,
    session: Option<silex::dev_session::Session>,
) -> Result<(), String> {
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(crate::shell_prefs::startup_icon(&app))
            .with_inner_size([750., 460.])
            .with_min_inner_size([400., 280.])
            .with_window_level(if app.mode == "tour" {
                egui::WindowLevel::Normal
            } else {
                egui::WindowLevel::AlwaysOnTop
            })
            .with_transparent(true)
            .with_decorations(false),
        centered: true,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        // Match the installed desktop entry for Wayland and the X11 window class.
        opts.viewport = opts.viewport.with_app_id("io.github.mkusaka.silex");
    }
    if let Some(session) = &session {
        let s = &session.initial;
        opts.viewport = opts
            .viewport
            .with_inner_size([750., s.height.max(280) as f32])
            .with_active(s.visible);
        if let Some((x, y)) = s.origin {
            opts.centered = false;
            opts.viewport = opts
                .viewport
                .with_position([x as f32 / 100., y as f32 / 100.]);
        }
    }
    eframe::run_native(
        "Silex",
        opts,
        Box::new(move |cc| {
            fonts::configure(&cc.egui_ctx);
            if app.options.contains_key("_reduced_motion") {
                reduce_motion(&cc.egui_ctx);
            }
            let scale = match app.options.get("ui_scale").and_then(|v| v.as_str()) {
                Some("small") => 0.9,
                Some("large") => 1.1,
                Some("xlarge") => 1.25,
                _ => 1.,
            };
            cc.egui_ctx.set_zoom_factor(scale);
            if app.options.get("appearance").is_some_and(|v| v == "light") {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
            }
            let mut p = Panel::new(app);
            if p.app.options.contains_key("_shader_dir") {
                p.app.options.insert("_shader_desktop".into(), true.into());
            }
            p.screen_share.sync(&cc.egui_ctx, &p.app);
            // A protocol launch is a one-shot window. Leave tray ownership
            // and global shortcuts with the user's existing resident process.
            let standalone = p.app.options.contains_key("_incoming_navigation")
                || p.app.options.contains_key("_celebrate_link");
            if !cfg!(test) && !standalone && !p.app.demo && transport.is_none() && session.is_none()
            {
                p.catalog_watch = Some(Default::default());
            }
            if !standalone {
                p.shell.start(&cc.egui_ctx, &mut p.app);
            }
            #[cfg(feature = "hotkeys")]
            if !standalone && !p.app.demo && std::env::var_os("SILEX_NO_HOTKEY").is_none() {
                match crate::hotkeys::Shortcut::register(
                    &cc.egui_ctx,
                    &p.app,
                    p.app.options.get("_hotkey").and_then(|v| v.as_str()),
                ) {
                    Ok(key) => p.shortcut = Some(key),
                    Err(_) => p.notice = "Hotkey unavailable".into(),
                }
            }
            #[cfg(feature = "hotkeys")]
            if p.app.options.get("_hidden").is_some()
                && let Some(key) = &p.shortcut
            {
                key.hide_after_launch(&cc.egui_ctx);
            }
            if let Some(transport) = transport {
                let visible = !p.app.options.contains_key("_hidden");
                if !visible {
                    crate::hotkeys::set_visible(&cc.egui_ctx, false);
                }
                p.bridge = Some(bridge::Bridge::start(&cc.egui_ctx, transport, visible));
            }
            if p.app.options.remove("_incoming_navigation").is_some() {
                p.apply_navigation_query(query);
            } else {
                p.query = query;
                p.refresh();
            }
            if p.app.options.remove("_celebrate_link").is_some() {
                p.studio.celebrate(&cc.egui_ctx, p.app.demo);
            }
            if let Some(session) = session {
                p.start_session(session);
            }
            Ok(Box::new(p))
        }),
    )
    .map_err(|e| e.to_string())
}
struct Panel {
    session: Option<silex::dev_session::Session>,
    search_view: session::SearchView,
    result_page: navigation::Page,
    rescan: Option<std::sync::mpsc::Receiver<silex::reindex::Update>>,
    catalog_watch: Option<silex::reindex::CatalogWatch>,
    quiet_rescan: bool,
    motion: motion::State,
    screen_share: screen_share::ScreenShare,
    app: Launcher,
    query: String,
    rows: Vec<Row>,
    title_masks: Vec<u64>,
    selected: usize,
    actions: bool,
    actions_query: String,
    menu_index: usize,
    notice: String,
    vision: crate::vision::Vision,
    studio: studio::Studio,
    script: Option<script_ui::ScriptUi>,
    bridge: Option<bridge::Bridge>,
    navigation_pending: bool,
    local_results_only: bool,
    navigation_device: Option<(&'static str, String)>,
    native: native_ui::NativeUi,
    browser: crate::browser_panel::BrowserPanel,
    inspection: Option<Vec<(String, String)>>,
    field_index: usize,
    shell: crate::shell_prefs::ShellPrefs,
    monitor: crate::clipboard_os::Monitor,
    plugin: crate::plugin_panel::PluginPanel,
    root_plugins: crate::plugin_panel::RootPlugins,
    quicklink_stage: Option<quicklink::Stage>,
    arguments: Option<quicklink::Prompt>,
    quotes: crate::quote_panel::Quotes,
    services: crate::services_panel::ServicesPanel,
    lesson: usize,
    tour_state: tour::Walk,
    calc_history: crate::calc_history::CalcHistory,
    imports: crate::import_panel::ImportPanel,
    processes: crate::processes::Processes,
    layout: Option<layout::Pending>,
    layout_job: Option<layout::Job>,
    #[cfg(all(target_os = "macos", feature = "hotkeys"))]
    dialog: actions::Dialog,
    open_with: Option<actions::Picker>,
    alias_editor: Option<actions::AliasEditor>,
    binding_open: bool,
    shader: shader::Watch,
    inspector: crate::inspector::Inspector,
    root_contacts: crate::people::RootContacts,
    clips: private_hits::Clips,
    people: crate::people::People,
    editor: crate::editor::Editor,
    deck: crate::deck::Deck,
    forecast: crate::forecast::Forecast,
    translator: crate::translate_panel::TranslatePanel,
    alarm: silex::timers::Alarm,
    countdown: crate::countdown::Countdown,
    preferences: crate::preferences::Preferences,
    #[cfg(feature = "hotkeys")]
    shortcut: Option<crate::hotkeys::Shortcut>,
}
fn reduce_motion(ctx: &egui::Context) {
    ctx.style_mut(|style| {
        style.animation_time = 0.;
        style.scroll_animation = egui::style::ScrollAnimation::none();
    });
}

impl Panel {
    fn show_preferences(&mut self, ui: &mut egui::Ui) {
        #[cfg(feature = "hotkeys")]
        if let Some(shortcut) = &mut self.shortcut {
            self.preferences.active_summon(shortcut.active_id());
            self.preferences.show_with_summon(
                ui,
                &mut self.app,
                Some(&mut self.shell),
                |app, spec| shortcut.set_summon(app, spec),
            );
            self.preferences.apply_item_edits(|saved| {
                ui.ctx().request_repaint();
                shortcut.sync_items(&self.app, saved)
            });
            return;
        }
        self.preferences
            .show(ui, &mut self.app, Some(&mut self.shell));
    }

    fn new(app: Launcher) -> Self {
        let lesson = app
            .options
            .get("_lesson")
            .and_then(|v| v.as_u64())
            .unwrap_or_default()
            .min(3) as usize;
        let studio = studio::Studio::load(&app);
        let rows = app.search("", 50);
        let preferences = crate::preferences::Preferences::root_shortcut_defaults(&app);
        Self {
            app,
            session: None,
            search_view: Default::default(),
            result_page: Default::default(),
            rescan: None,
            catalog_watch: None,
            quiet_rescan: false,
            motion: Default::default(),
            screen_share: Default::default(),
            query: String::new(),
            rows,
            title_masks: Vec::new(),
            selected: 0,
            actions: false,
            actions_query: String::new(),
            menu_index: 0,
            notice: String::new(),
            vision: Default::default(),
            studio,
            script: None,
            bridge: None,
            navigation_pending: false,
            local_results_only: false,
            navigation_device: None,
            native: Default::default(),
            browser: Default::default(),
            inspection: None,
            field_index: 0,
            shell: Default::default(),
            monitor: Default::default(),
            plugin: Default::default(),
            root_plugins: Default::default(),
            quicklink_stage: None,
            arguments: None,
            quotes: Default::default(),
            services: Default::default(),
            lesson,
            tour_state: Default::default(),
            calc_history: Default::default(),
            imports: Default::default(),
            processes: Default::default(),
            layout: None,
            layout_job: None,
            #[cfg(all(target_os = "macos", feature = "hotkeys"))]
            dialog: Default::default(),
            open_with: None,
            alias_editor: None,
            binding_open: false,
            shader: Default::default(),
            inspector: Default::default(),
            root_contacts: Default::default(),
            clips: Default::default(),
            people: Default::default(),
            editor: Default::default(),
            deck: Default::default(),
            forecast: Default::default(),
            translator: Default::default(),
            alarm: Default::default(),
            countdown: Default::default(),
            preferences,
            #[cfg(feature = "hotkeys")]
            shortcut: None,
        }
    }
    /// Populate the active editor without synthesizing keyboard or submit events.
    fn apply_navigation_query(&mut self, query: String) {
        self.native.clear_device_navigation();
        self.navigation_pending = true;
        // Dropping old inline providers cancels their pending queries and
        // selection. Never submit text supplied by a URL to a guest.
        self.root_plugins = Default::default();
        self.local_results_only = self.app.mode == "root" && !query.is_empty();
        self.navigation_device = None;
        self.query.clear();
        self.app.options.remove("_overlay");
        if let Some(link) = self.app.options.remove("_stage_link") {
            self.refresh();
            self.local_results_only = true;
            self.rows = link
                .as_str()
                .and_then(|url| self.app.staged_command(url))
                .into_iter()
                .collect();
            self.title_masks = vec![0; self.rows.len()];
            return;
        }
        if let Some(shortcut) = self.app.options.remove("_navigation_shortcut") {
            match (self.app.mode.as_str(), shortcut.as_str()) {
                ("snippets", Some("new-snippet")) => self.editor.navigation_create(&self.app),
                ("clipboard", Some("deck")) => {
                    self.editor.navigation_clipboard();
                    self.deck.open_queue(&self.app);
                }
                _ => {}
            }
            self.refresh();
            return;
        }
        if let Some(device) = self.app.options.remove("_device_navigation") {
            let name = match device.as_str() {
                Some("audio") => Some("audio"),
                Some("bluetooth") => Some("bluetooth"),
                Some("camera") => Some("camera"),
                Some("speedtest") => Some("speedtest"),
                _ => None,
            };
            if let Some(name) = name {
                self.navigation_device = Some((name, query));
                self.refresh();
                return;
            }
        }
        match self.app.mode.as_str() {
            "shell" => self.shell.select("app-icon"),
            "ai" | "dictionary" => self.services.navigation_query(&self.app, query),
            "translate" => self.translator.navigation_query(&self.app, query),
            "weather" => self.forecast.navigation_query(&self.app, query),
            "clipboard" => {
                self.editor.navigation_clipboard();
                self.deck.navigation_query(&self.app, query);
            }
            "snippets" | "quicklinks" => self.editor.navigation_filter(query),
            "tabs" | "windows" | "menus" => self.browser.navigation_filter(query),
            "processes" => self.processes.navigation_filter(query),
            "storage" | "monitor" => self.inspector.navigation(&self.app.mode, query),
            "history" => self.calc_history.navigation_filter(query),
            "contacts" | "schedule" => self.people.navigation_filter(query),
            _ => self.query = query,
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        self.inspector.retain_for_mode(&self.app.mode);
        if self.app.mode != "root" || self.query.is_empty() {
            self.local_results_only = false;
        }
        if self.app.mode != "settings" {
            self.preferences.leave_settings();
        }
        self.result_page = Default::default();
        self.quicklink_stage = None;
        self.arguments = None;
        self.root_plugins.reset_selection();
        #[cfg(all(target_os = "macos", feature = "hotkeys"))]
        {
            self.dialog = Default::default();
        }
        self.open_with = None;
        self.alias_editor = None;
        if std::mem::take(&mut self.binding_open) {
            self.preferences.close_root_shortcut();
        }
        self.inspection = None;
        self.selected = 0;
        self.actions = false;
        if self.app.mode == "root"
            && let Some(term) = self.query.strip_prefix("uninstall ")
        {
            let _ = self.app.set_mode("app");
            self.title_masks.clear();
            self.rows = self.app.search(term.trim(), 50);
            let _ = self.app.set_mode("root");
            for r in &mut self.rows {
                r.title = format!("Review uninstall · {}", r.title);
            }
        } else {
            (self.rows, self.title_masks) =
                self.app
                    .search_with_ranks(&self.query, 50, &mut self.clips.ranks);
        }
        self.private_search();
    }
    fn dismiss(&self, ctx: &egui::Context) {
        #[cfg(feature = "hotkeys")]
        if let Some(key) = &self.shortcut {
            key.hide(ctx);
            return;
        }
        if self.shell.resident() || self.bridge.is_some() {
            crate::hotkeys::set_visible(ctx, false);
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::Close)
    }
    fn ask_tab_prompt(&self) -> Option<&str> {
        if self.app.mode != "root"
            || self.actions
            || self.inspection.is_some()
            || self.app.profile.hidden().contains("command:ai")
        {
            return None;
        }
        self.query.strip_prefix('?').map(str::trim)
    }

    fn open_ask_draft(&mut self, ctx: &egui::Context, prompt: &str) {
        if self.app.set_mode("ai").is_ok() {
            self.services.prefill_prompt(&self.app, ctx, prompt);
            self.query.clear();
            self.refresh();
        }
    }

    fn dictionary_tab_target(&self) -> Option<usize> {
        if self.app.mode != "root"
            || self.actions
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.app.profile.hidden().contains("command:dictionary")
        {
            return None;
        }
        let selected = self.rows.get(self.selected);
        if selected.is_some_and(|row| {
            row.kind == "quicklink" && row.detail.eq_ignore_ascii_case(self.query.trim())
        }) {
            return None;
        }
        silex::services::dictionary::tab_keyword(&self.query).or_else(|| {
            selected
                .filter(|row| row.key == "command:dictionary")
                .map(|_| 0)
        })
    }
    fn enter_dictionary_tab(&mut self, ctx: &egui::Context, tab: usize) {
        if self.app.set_mode("dictionary").is_ok() {
            self.services.enter_dictionary_tab(&self.app, ctx, tab);
            self.query.clear();
            self.refresh();
        }
    }
    fn activate(&mut self, ctx: &egui::Context) {
        let Some(row) = self.rows.get(self.selected).cloned() else {
            return;
        };
        self.activate_row(ctx, row);
    }
    fn activate_row(&mut self, ctx: &egui::Context, row: Row) {
        self.actions = false;
        if self.open_private_hit(ctx, &row, false) {
            return;
        }
        if self.app.mode == "root" && self.query.starts_with("uninstall ") {
            if row.kind == "app" {
                self.native.review_uninstall(&row, self.app.demo);
            }
            return;
        }
        if self.app.mode == "root" && self.begin_arguments(&row) {
            return;
        }
        if row.kind == "dictionary" {
            let _ = self.app.set_mode("dictionary");
            self.services
                .prefill_dictionary(&self.app, ctx, &self.query);
            self.query.clear();
            self.refresh();
            return;
        }
        match &row.action {
            Action::Native(key) => {
                if row.key.starts_with("audio:") || row.key.starts_with("bt:") {
                    self.open_device_command(ctx, key, row.key);
                    return;
                }
                self.start_native(key, ctx, false);
                return;
            }
            Action::Calendar(text) => {
                let _ = self.app.set_mode("create-event");
                self.people.prefill(text, self.app.demo);
                self.query.clear();
                self.refresh();
                return;
            }
            Action::Celebrate => {
                self.studio.celebrate(ctx, self.app.demo);
                return;
            }
            Action::Shell(key) => {
                let _ = self.app.set_mode("shell");
                self.shell.select(key);
                self.query.clear();
                self.refresh();
                return;
            }
            Action::Plugin(id) => {
                let _ = self.app.set_mode("plugin");
                self.plugin.open(&self.app, id);
                self.query.clear();
                self.refresh();
                return;
            }
            Action::ScriptsDir => {
                if self.app.demo {
                    self.notice = "Demo · folder disabled".into();
                    return;
                }
                let path = self.app.home.join("config/scripts");
                self.notice = match silex::private_dir(&path).and_then(|_| path.canonicalize()) {
                    Ok(dir) => silex::platform::open(&dir.to_string_lossy())
                        .map_or_else(|e| e, |_| "Opened".into()),
                    Err(_) => "Could not create scripts directory".into(),
                };
                return;
            }
            Action::Unhide => {
                if !self.app.demo
                    && let Err(e) = silex::settings::cli(&["unhide-all".into()], &self.app.home)
                {
                    self.notice = e;
                    return;
                }
                let hidden = self.app.profile.hidden().clone();
                self.notice = format!("Restored {} items", hidden.len());
                for key in hidden {
                    self.app.profile.hide(&key, false);
                }
                self.refresh();
                return;
            }
            Action::Script(item) => {
                self.script = Some(script_ui::ScriptUi::review((**item).clone()));
                return;
            }
            Action::Media(key) => {
                self.start_media(ctx, key);
                return;
            }
            Action::Shortcut("shortcut") => {
                self.notice = if self.app.demo {
                    "Demo · shortcut changes disabled".into()
                } else if cfg!(target_os = "linux") {
                    "Summon presets unavailable on Linux · open Settings to choose a shortcut"
                        .into()
                } else {
                    #[cfg(feature = "hotkeys")]
                    {
                        if let Some(shortcut) = &mut self.shortcut {
                            shortcut.switch_preset(&mut self.app)
                        } else {
                            "No active summon shortcut".into()
                        }
                    }
                    #[cfg(not(feature = "hotkeys"))]
                    {
                        "Shortcut registration is disabled".into()
                    }
                };
                return;
            }
            Action::Shortcut(key) => {
                let mode = match *key {
                    "deck" => "clipboard",
                    "new-snippet" => "snippets",
                    _ => "settings",
                };
                if self.app.set_mode(mode).is_ok() {
                    match *key {
                        "deck" => self.deck.open_queue(&self.app),
                        "new-snippet" => self.editor.create(&self.app),
                        _ => self.preferences.open_shortcut(*key == "reset-ranking"),
                    }
                    self.query.clear();
                    self.refresh();
                }
                return;
            }
            Action::Quit => {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            Action::Reload => {
                self.reindex(ctx, row.key == "command:reload-scripts");
                return;
            }
            Action::Layout(cmd) => {
                if self.app.demo {
                    self.notice = "Demo · window changes disabled".into();
                } else {
                    self.layout = Some(layout::Pending {
                        command: (*cmd).into(),
                        deadline: std::time::Instant::now() + std::time::Duration::from_secs(3),
                    });
                    ctx.request_repaint();
                }
                return;
            }
            Action::Ask(prompt) => {
                self.open_ask_draft(ctx, prompt);
                return;
            }
            Action::Mode(mode) => {
                if self.app.set_mode(mode).is_ok() {
                    self.query.clear();
                    self.refresh();
                }
                return;
            }
            Action::Open(target) => {
                if self.app.demo {
                    self.notice = "Demo · launch disabled".into();
                    return;
                }
                let opened = if row.kind == "quicklink" {
                    let keyword = row.key.strip_prefix("ql:").unwrap_or(&row.detail);
                    silex::productivity::editor::browser::open(&self.app, keyword, target)
                } else {
                    silex::platform::open(target)
                };
                if let Err(e) = opened {
                    self.notice = e;
                    return;
                }
                self.notice = "Opened".into();
                #[cfg(feature = "hotkeys")]
                if let Some(key) = &self.shortcut {
                    key.hide_after_launch(ctx);
                } else {
                    self.dismiss(ctx);
                }
                #[cfg(not(feature = "hotkeys"))]
                self.dismiss(ctx);
            }
            Action::Timer(q) => {
                self.notice = self.countdown.start(&self.app, q);
                return;
            }
            Action::Copy(s) if s.is_empty() && row.key.starts_with("crypto:") => {
                self.notice = "Price unavailable".into();
                return;
            }
            Action::Copy(s) => {
                ctx.copy_text(s.clone());
                self.notice = "Copied".into();
                if !self.app.demo
                    && matches!(row.kind, "calculator" | "convert")
                    && crate::calc_history::record(&self.app, &self.query, &row).is_err()
                {
                    self.notice = "Copied, but history could not be saved".into();
                }
            }
        }
        if let Err(e) = self.app.remember(&row, &self.query) {
            self.notice = e;
        }
    }
    fn back_within_view(&mut self, ctx: &egui::Context) -> bool {
        match self.app.mode.as_str() {
            "plugin" => self.plugin.back(ctx),
            "dictionary" => self.services.dictionary_back(),
            "clipboard" if self.editor.clipboard_active() => self.editor.back(),
            "clipboard" => self.deck.back(),
            "history" => self.calc_history.back(),
            "save-tab" => self.editor.return_from_page(&mut self.app),
            "schedule" => self.people.dismiss_actions(),
            "create-event" if self.people.started_in_schedule() => {
                let _ = self.app.set_mode("schedule");
                self.refresh();
                true
            }
            "storage" => self.inspector.storage_back(),
            "processes" => self.processes.back_within_view(&mut self.app),
            "monitor" => self.inspector.monitor_back(),
            "weather" => self.forecast.dismiss_menu(),
            _ => false,
        }
    }
    fn open_inspection(&mut self, index: usize) {
        let mut fields = silex::devtools::fields(&self.query);
        if let Some(row) = self.rows.get(self.selected)
            && matches!(row.kind, "convert" | "transform" | "color" | "datetime")
            && let Action::Copy(text) = &row.action
        {
            if fields.is_empty() {
                fields.push(("Result".into(), text.clone()));
                if !row.detail.is_empty() {
                    fields.push(("Details".into(), row.detail.clone()));
                }
            } else if fields[0].0 != "Summary" || fields[0].1 != *text {
                fields.push(("Result".into(), text.clone()));
            }
        }
        self.field_index = index.min(fields.len().saturating_sub(1));
        self.inspection = (!fields.is_empty()).then_some(fields);
    }
    fn draw(&mut self, ctx: &egui::Context) {
        self.sync_tour(ctx);
        self.poll_clips(ctx);
        #[cfg(feature = "hotkeys")]
        if let Some(key) = &self.shortcut
            && key.observe(
                ctx,
                self.summon_mode(),
                self.layout.is_none()
                    && self.layout_job.is_none()
                    && self.open_with.is_none()
                    && self.script.is_none()
                    && self.bridge.is_none()
                    && !self.native.guards_blur()
                    && !self.app.options.contains_key("_resident")
                    && !self.app.options.contains_key("_pin_dev"),
                self.inspector.storage_busy(),
            )
        {
            self.native.reset_review_on_summon();
            let _ = self.app.set_mode("root");
            self.query.clear();
            self.refresh();
        }
        #[cfg(feature = "hotkeys")]
        if let Some(row) = self
            .shortcut
            .as_ref()
            .and_then(|key| key.take_item(&self.app))
            && self.layout.is_none()
            && self.layout_job.is_none()
            && self.open_with.is_none()
            && self.alias_editor.is_none()
            && !self.binding_open
            && self.script.is_none()
            && self.bridge.is_none()
            && !self.native.busy()
        {
            self.activate_bound_row(ctx, row);
        }
        crate::hotkeys::guard_ime(ctx);
        self.poll_rescan(ctx);
        if self.binding_tick(ctx) || self.alias_tick(ctx) || self.mode_keys(ctx) {
            return;
        }
        self.monitor.tick(ctx, &self.app);
        if self.app.mode != "root" {
            self.root_plugins = Default::default();
        }
        if self.app.mode != "plugin" {
            self.plugin = Default::default();
            self.app.options.remove("_speed_demo");
        }
        let accent = match self.app.options.get("accent").and_then(|v| v.as_str()) {
            Some("copper") => Color32::from_rgb(222, 147, 103),
            Some("monochrome") => Color32::from_gray(185),
            Some("teal") => Color32::from_rgb(106, 211, 192),
            _ => Color32::from_rgb(105, 161, 240),
        };
        let (up, down, enter, esc, menu) = ctx.input_mut(|i| {
            let key = |k| i.key_pressed(k);
            (
                key(Key::ArrowUp),
                key(Key::ArrowDown),
                key(Key::Enter),
                key(Key::Escape),
                i.modifiers.command && key(Key::K),
            )
        });
        if self.app.demo
            && self
                .app
                .options
                .get("_card")
                .and_then(|s| s.as_str())
                .is_some_and(|s| s.starts_with("uninstall"))
            && let Some(card) = self.app.options.remove("_card")
        {
            self.native
                .preview_uninstall(card.as_str().unwrap_or_default());
        }
        if let Some((device, filter)) = self.navigation_device.take()
            && self.app.mode == "root"
        {
            self.open_device_navigation(device, filter, ctx);
        }
        if let Some(mode) = self.app.options.remove("_overlay") {
            match mode.as_str() {
                Some("camera") => self.start_native("camera", ctx, false),
                Some("audio") => self.start_native("audio", ctx, false),
                Some("bluetooth") => self.start_native("bluetooth", ctx, false),
                Some("speedtest") => {
                    let _ = self.app.set_mode("plugin");
                    if self.app.demo {
                        self.app.options.insert("_speed_demo".into(), true.into());
                    } else {
                        self.plugin.open(&self.app, "ext:speedtest/run");
                    }
                }
                _ => {}
            }
        }
        if self.script_tick(ctx, esc) {
            return;
        }
        self.discover_devices(ctx);
        if self.poll_native(ctx, esc) {
            return;
        }
        if self.layout_tick(ctx, esc) {
            return;
        }
        #[cfg(all(target_os = "macos", feature = "hotkeys"))]
        self.poll_dialog(ctx, esc);
        if self.open_with_tick(ctx, up, down, enter, esc) {
            return;
        }
        if self.arguments_tick(ctx, enter, esc) || self.quicklink_tick(ctx, enter, esc) {
            return;
        }
        if esc && self.app.mode == "ai-model" && self.services.return_chat(&mut self.app) {
            return;
        }
        if esc && self.app.mode == "ai" && self.services.chat_back() {
            return;
        }
        if esc && self.app.mode == "gif" && self.services.gif_back() {
            return;
        }
        if esc && self.app.mode == "emoji" && self.emoji_back() {
            return;
        }
        if esc && matches!(self.app.mode.as_str(), "snippets" | "quicklinks") && self.editor.back()
        {
            return;
        }
        if esc
            && matches!(self.app.mode.as_str(), "tabs" | "windows" | "menus")
            && self.browser.back()
        {
            return;
        }
        if esc && self.back_within_view(ctx) {
            return;
        }
        if esc && self.app.mode == "widgets" && self.studio.widget_back() {
            return;
        }
        if esc && self.app.mode == "timers" && self.countdown.back() {
            return;
        }
        if esc && self.app.mode == "settings" && self.preferences.back() {
            return;
        }
        if esc && self.app.mode == "shell" && self.shell.dismiss_actions() {
            return;
        }
        if esc && self.root_plugins.focused() {
            self.root_plugins.reset_selection();
            return;
        }
        if esc && self.inspection.take().is_some() {
            return;
        }
        if self.app.mode == "root"
            && !self.quotes.range_key(
                ctx,
                &self.app,
                &self.query,
                self.actions || self.inspection.is_some(),
            )
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab))
        {
            if let Some(prompt) = self.ask_tab_prompt().map(str::to_owned) {
                self.open_ask_draft(ctx, &prompt);
            } else if self.root_plugins.focused() {
                self.root_plugins.complete();
            } else if self.inspection.is_some() {
                self.inspection = None;
            } else if let Some(row) = self.quicklink_target().cloned() {
                self.stage_quicklink(row);
                ctx.request_repaint();
                return;
            } else if let Some(tab) = self.dictionary_tab_target() {
                self.enter_dictionary_tab(ctx, tab);
            } else {
                self.open_inspection(0);
            }
        }
        if esc && self.app.mode == "tour" {
            self.finish_tour();
            return;
        }
        if esc {
            if self.actions {
                self.actions = false
            } else if !self.query.is_empty() || self.app.mode != "root" {
                let _ = self.app.set_mode("root");
                self.query.clear();
                self.refresh()
            } else {
                self.dismiss(ctx)
            }
        }
        self.editor
            .retain_for(&self.app, crate::hotkeys::visibility(ctx) != Some(false));
        if !matches!(
            self.app.mode.as_str(),
            "tabs" | "windows" | "save-tab" | "menus"
        ) {
            self.browser = Default::default();
        }
        if !matches!(
            self.app.mode.as_str(),
            "ai" | "ai-model" | "gif" | "dictionary"
        ) {
            self.release_or_park_chat(ctx);
        }
        if !matches!(self.app.mode.as_str(), "ocr" | "screenshots") {
            self.vision = Default::default();
        }
        self.sync_meeting(ctx);
        if !matches!(
            self.app.mode.as_str(),
            "contacts" | "schedule" | "create-event" | "join-meeting"
        ) {
            self.people = Default::default();
        }
        if self.app.mode != "history" {
            self.calc_history = Default::default();
        }
        if self.app.mode != "import" {
            self.imports = Default::default();
        }
        if self.app.mode != "processes" {
            self.processes = Default::default();
        }
        if self.app.mode != "translate" {
            self.translator = Default::default();
        }
        if self.collection_key(ctx) {
            return;
        }
        self.sync_latest_clip(ctx);
        self.glass_keys(ctx);
        if self.app.mode != "clipboard" {
            self.deck.leave(&self.app);
        }
        if matches!(
            self.app.mode.as_str(),
            "shell"
                | "plugin"
                | "snippets"
                | "quicklinks"
                | "clipboard"
                | "weather"
                | "ocr"
                | "screenshots"
                | "join-meeting"
                | "create-event"
                | "widgets"
                | "glass"
                | "tabs"
                | "windows"
                | "save-tab"
                | "menus"
                | "ai"
                | "ai-model"
                | "dictionary"
                | "gif"
                | "translate"
                | "timers"
                | "monitor"
                | "storage"
                | "tour"
                | "import"
                | "history"
                | "processes"
                | "settings"
                | "contacts"
                | "schedule"
        ) {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(self.studio.color())
                        .corner_radius(18)
                        .inner_margin(8),
                )
                .show(ctx, |ui| {
                    if !matches!(
                        self.app.mode.as_str(),
                        "ai" | "gif"
                            | "snippets"
                            | "quicklinks"
                            | "timers"
                            | "processes"
                            | "tabs"
                            | "windows"
                            | "menus"
                            | "tour"
                            | "widgets"
                            | "weather"
                            | "monitor"
                    ) && !self.editor.clipboard_active()
                        && !(self.app.demo
                            && matches!(
                                self.app.mode.as_str(),
                                "translate"
                                    | "dictionary"
                                    | "plugin"
                                    | "storage"
                                    | "schedule"
                                    | "create-event"
                            ))
                        && !self.app.options.contains_key("_speed_demo")
                        && (if self.app.mode == "history"
                            || (self.app.mode == "clipboard" && self.app.demo)
                        {
                            let rect = egui::Rect::from_min_size(
                                ui.ctx().content_rect().min + egui::vec2(8., 6.),
                                egui::vec2(36., 40.),
                            );
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "‹",
                                egui::FontId::proportional(23.),
                                ui.visuals().text_color(),
                            );
                            ui.interact(rect, ui.id().with("back"), egui::Sense::click())
                                .clicked()
                        } else {
                            ui.button("Back").clicked()
                        })
                    {
                        if self.back_within_view(ctx) {
                            return;
                        }
                        if self.app.mode == "ai-model" && self.services.return_chat(&mut self.app) {
                            return;
                        }
                        if self.app.mode == "settings" && self.preferences.back() {
                            return;
                        }
                        let _ = self.app.set_mode("root");
                        self.refresh();
                        return;
                    }
                    if matches!(self.app.mode.as_str(), "snippets" | "quicklinks") {
                        if self.app.demo && !self.query.is_empty() {
                            self.app.options.insert(
                                "_collection_query".into(),
                                std::mem::take(&mut self.query).into(),
                            );
                        }
                        self.editor.show(ui, &mut self.app);
                    } else if matches!(
                        self.app.mode.as_str(),
                        "tabs" | "windows" | "save-tab" | "menus"
                    ) {
                        if self.app.demo && !self.query.is_empty() {
                            self.app.options.insert(
                                "_browser_query".into(),
                                std::mem::take(&mut self.query).into(),
                            );
                        }
                        #[cfg(all(target_os = "macos", feature = "hotkeys"))]
                        if self.app.mode == "windows" && !self.app.demo {
                            let origin = self
                                .shortcut
                                .as_ref()
                                .and_then(|shortcut| shortcut.dialog_origin());
                            self.browser.set_window_origin(
                                origin.map(|owner| (owner.generation, owner.pid, owner.bundle)),
                            );
                        }
                        self.browser.show(ui, &mut self.app);
                    } else if matches!(
                        self.app.mode.as_str(),
                        "ai" | "ai-model" | "gif" | "dictionary"
                    ) {
                        if self.app.mode == "gif" && !self.query.is_empty() {
                            self.app.options.insert(
                                "_gif_query".into(),
                                std::mem::take(&mut self.query).into(),
                            );
                        }
                        self.services.show(ui, &mut self.app);
                    } else if matches!(self.app.mode.as_str(), "glass" | "widgets") {
                        self.studio_ui(ui);
                    } else if matches!(self.app.mode.as_str(), "ocr" | "screenshots") {
                        self.vision.show(ui, &self.app);
                    } else if self.app.mode == "tour" {
                        self.tour(ui);
                    } else if self.app.mode == "import" {
                        self.imports.show(ui, &mut self.app);
                    } else if self.app.mode == "processes" {
                        if self.app.demo && !self.query.is_empty() {
                            self.app.options.insert(
                                "_process_query".into(),
                                std::mem::take(&mut self.query).into(),
                            );
                        }
                        self.processes.show(ui, &mut self.app);
                    } else if self.app.mode == "history" {
                        self.calc_history.show(ui, &self.app);
                    } else if self.app.mode == "clipboard" && self.editor.clipboard_active() {
                        self.editor.show(ui, &mut self.app);
                    } else if self.app.mode == "clipboard" {
                        self.monitor.show(ui, &self.app);
                        self.deck.show(ui, &self.app);
                        self.clipboard_draft(ui.ctx());
                    } else if self.app.mode == "shell" {
                        self.shell.show(ui, &mut self.app);
                    } else if self.app.mode == "plugin" {
                        if self.app.demo && self.app.options.contains_key("_speed_demo") {
                            self.plugin.speed_demo(ui, &mut self.app);
                        } else {
                            self.plugin.show(ui, &mut self.app);
                        }
                    } else if self.app.mode == "translate" {
                        self.translator.show(ui, &mut self.app);
                    } else if self.app.mode == "weather" {
                        self.forecast.show(ui, &self.app);
                        if std::mem::take(&mut self.forecast.back) {
                            let _ = self.app.set_mode("root");
                            self.refresh();
                        }
                    } else if self.app.mode == "timers" {
                        self.countdown.show(ui, &mut self.app);
                    } else if matches!(
                        self.app.mode.as_str(),
                        "contacts" | "schedule" | "create-event" | "join-meeting"
                    ) {
                        self.people.show(ui, &self.app);
                        if self.app.mode == "contacts" && !self.app.demo {
                            self.root_contacts.capture(&self.people);
                        }
                        let create = std::mem::take(&mut self.people.create_event);
                        let schedule = std::mem::take(&mut self.people.return_schedule);
                        if std::mem::take(&mut self.people.back) || create || schedule {
                            let _ = self.app.set_mode(if schedule {
                                "schedule"
                            } else if create {
                                "create-event"
                            } else {
                                "root"
                            });
                            self.refresh();
                        }
                    } else if self.app.mode == "settings" {
                        self.show_preferences(ui);
                    } else {
                        self.inspector.show(
                            ui,
                            &self.app.mode,
                            self.app.demo,
                            self.app
                                .options
                                .get("_monitor")
                                .and_then(|s| s.as_str())
                                .unwrap_or_default(),
                        );
                        let processes = std::mem::take(&mut self.inspector.processes);
                        if processes && self.app.mode == "monitor" {
                            self.processes = crate::processes::Processes::from_monitor();
                        }
                        if std::mem::take(&mut self.inspector.back) || processes {
                            let _ = self
                                .app
                                .set_mode(if processes { "processes" } else { "root" });
                            self.refresh();
                        }
                    }
                });
            return;
        }
        if self.app.mode == "emoji" {
            self.emoji_ui(ctx);
            return;
        }
        if self.copy_retained_shortcut(ctx) || self.file_chord(ctx) || self.root_hotkey_chord(ctx) {
            return;
        }
        let pin_step = self.favorite_chord(ctx) || (up || down) && self.pin_keys(ctx);
        let menu_step = if self.actions {
            navigation::read(ctx, true)
        } else {
            None
        };
        if menu_step.is_some() {
            navigation::consume(ctx, true);
        }
        let step = if self.actions || pin_step {
            None
        } else {
            navigation::read(ctx, false)
        };
        let (up, down) = if self.actions {
            (up, down)
        } else {
            (
                matches!(step, Some(navigation::Step::Up | navigation::Step::First)),
                matches!(step, Some(navigation::Step::Down | navigation::Step::Last)),
            )
        };
        let inline_input = self.app.mode == "root"
            && !self.actions
            && self.inspection.is_none()
            && self.root_plugins.navigate(
                up,
                down,
                enter,
                self.selected == 0,
                self.rows.is_empty(),
            );
        let mut reveal_field = self.inspection_shortcut(ctx);
        if let Some(fields) = &self.inspection {
            let previous = self.field_index;
            let page = ctx
                .input(|i| i.content_rect().height() as usize / 64)
                .max(1);
            if let Some(step) = step {
                self.field_index = step.apply(previous, fields.len(), page);
            }
            reveal_field |= previous != self.field_index;
            if enter && let Some((_, value)) = fields.get(self.field_index) {
                ctx.copy_text(value.clone());
                self.notice = "Copied".into();
            }
        }
        let strip_input = self.inspection.is_some()
            || inline_input
            || (!self.actions && self.strip_input(ctx, up, down, enter));
        if menu && !inline_input && self.inspection.is_none() {
            // egui also binds physical Ctrl+K to deleting the rest of the line.
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K));
            self.menu_index = 0;
            self.actions_query.clear();
            self.actions = !self.actions;
            if self.actions && self.app.mode == "root" {
                self.preferences.load_item_menu(&self.app);
            }
        }
        if let Some(step) = step {
            navigation::consume(ctx, false);
            if !self.actions && !strip_input {
                self.selected = self
                    .result_page
                    .advance(step, self.selected, self.rows.len());
            }
        }
        let mut activate = enter && !self.actions && !strip_input && !self.reveal_chord(ctx);
        let held = ctx.input(|i| i.modifiers.command) && !self.actions && self.inspection.is_none();
        if held
            && let Some(n) = inspect_keys::DIGITS
                .iter()
                .take(self.rows.len())
                .position(|&k| ctx.input(|i| i.key_pressed(k)))
        {
            self.root_plugins.reset_selection();
            self.selected = n;
            activate = true;
        }
        let was_open = self.actions;
        let mut reorder = None;
        let mut tab_pick = None;
        let mut ask_draft = None;
        let mut stage_link = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.studio.color())
                    .corner_radius(18)
                    .inner_margin(egui::Margin {
                        bottom: 0,
                        ..egui::Margin::same(12)
                    }),
            )
            .show(ctx, |ui| {
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.add_space(4.);
                    if self.app.mode != "root" && results::lens(ui).drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if self.app.mode != "root" {
                        ui.label(RichText::new(&self.app.mode).color(accent));
                    }
                    let keep_row = !self.actions
                        && crate::preferences::contrast::keep_row_focus(
                            ctx,
                            ui.next_auto_id(),
                            step.is_some(),
                        );
                    let field = egui::TextEdit::singleline(&mut self.query)
                        .font(egui::FontId::proportional(19.))
                        .frame(false)
                        .hint_text(
                            RichText::new("Search apps, files, and commands...")
                                .color(Color32::from_rgb(147, 153, 165)),
                        )
                        .desired_width(f32::INFINITY)
                        .show(ui);
                    let response = field.response;
                    if !self.actions && !keep_row {
                        response.request_focus();
                    }
                    self.search_view.edit(&response, &self.query);
                    if self.app.mode == "root"
                        && !self.actions
                        && !response.changed()
                        && self
                            .app
                            .options
                            .get("search.inline_autocomplete")
                            .is_none_or(|v| v != false)
                        && !ctx
                            .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                            .unwrap_or(false)
                        && let Some(caret) = field.cursor_range
                        && caret.is_empty()
                        && caret.primary.index == self.query.chars().count()
                        && let Some(top) = self.rows.first()
                        && !matches!(
                            top.kind,
                            "calculator" | "datetime" | "color" | "transform" | "convert"
                        )
                        && let Some(suffix) = results::completion(&self.query, &top.title)
                    {
                        let pos = field.galley_pos + egui::vec2(field.galley.size().x, 0.);
                        ui.painter().with_clip_rect(response.rect).text(
                            pos,
                            egui::Align2::LEFT_TOP,
                            suffix,
                            egui::FontId::proportional(19.),
                            ui.visuals().weak_text_color(),
                        );
                    }
                    if response.changed() {
                        self.local_results_only = false;
                        self.notice.clear();
                        self.refresh();
                    }
                });
                ui.add_space(13.);
                if self.app.mode == "root" && self.quotes.show(ui, &self.app, &self.query, activate)
                {
                    if self.quotes.take_follow() {
                        self.follow_root_price();
                    }
                    activate = false;
                    return;
                }
                let current = self.rows.get(self.selected);
                let action = match current.map(|r| &r.action) {
                    Some(Action::Copy(_))
                        if current.is_some_and(|row| row.kind == "dictionary") =>
                    {
                        "Look Up"
                    }
                    Some(Action::Copy(_)) => "Copy",
                    Some(Action::Media(_) | Action::Layout(_) | Action::Reload | Action::Quit) => {
                        "Run"
                    }
                    Some(Action::Timer(_)) => "Start",
                    _ => "Open",
                };
                egui::TopBottomPanel::bottom("status")
                    .show_separator_line(false)
                    .exact_height(44.)
                    .frame(egui::Frame::new().fill(self.studio.color()))
                    .show_inside(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            if results::launcher_mark(ui).drag_started() {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                            if self.notice.is_empty() && !self.query.is_empty() {
                                let n = self.rows.len();
                                ui.weak(format!("{n} result{}", if n == 1 { "" } else { "s" }));
                            } else {
                                ui.label(&self.notice);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.root_plugins.focused()
                                        && self.ask_tab_prompt().is_none()
                                    {
                                        if results::shortcut(ui, "Run", &["Enter"]).clicked() {
                                            self.root_plugins.activate();
                                        }
                                        return;
                                    }
                                    let modifier = if cfg!(target_os = "macos") {
                                        "Cmd"
                                    } else {
                                        "Ctrl"
                                    };
                                    if results::shortcut(ui, "Actions", &[modifier, "K"]).clicked()
                                    {
                                        self.actions_query.clear();
                                        self.menu_index = 0;
                                        self.actions = !self.actions;
                                    }
                                    if results::shortcut(ui, action, &["Enter"]).clicked() {
                                        activate = true;
                                    }
                                    if let Some(prompt) = self.ask_tab_prompt() {
                                        if results::shortcut(ui, "Ask AI", &["Tab"]).clicked() {
                                            ask_draft = Some(prompt.to_owned());
                                        }
                                    } else if let Some(row) = self.quicklink_target() {
                                        if results::shortcut(ui, "Enter Argument", &["Tab"])
                                            .clicked()
                                        {
                                            stage_link = Some(row.clone());
                                        }
                                    } else if let Some(tab) = self.dictionary_tab_target()
                                        && results::shortcut(
                                            ui,
                                            ["Definitions", "Thesaurus", "Etymology"][tab],
                                            &["Tab"],
                                        )
                                        .clicked()
                                    {
                                        tab_pick = Some(tab);
                                    }
                                },
                            );
                        });
                    });
                if self.root_strip(ui) {
                    return;
                }
                let pinned = self
                    .rows
                    .iter()
                    .take_while(|r| {
                        self.query.is_empty() && self.app.profile.pins().contains(&r.key)
                    })
                    .count();
                ui.add_space(4.);
                let animate_list = self.app.mode == "root" && self.query.is_empty();
                if animate_list {
                    self.motion.header(ui, &self.rows, pinned);
                } else {
                    self.motion.reset_list();
                    ui.label(
                        RichText::new(
                            if self.rows.first().is_some_and(|row| {
                                matches!(
                                    row.kind,
                                    "calculator" | "convert" | "datetime" | "color" | "transform"
                                )
                            }) {
                                "  Answer"
                            } else if pinned > 0 {
                                "  Pinned"
                            } else if self.query.is_empty() {
                                "  Suggestions"
                            } else {
                                "Results"
                            },
                        )
                        .size(13.)
                        .color(Color32::from_rgb(154, 166, 188)),
                    );
                }
                ui.add_space(2.);
                if self.app.mode == "root"
                    && !self.local_results_only
                    && self.root_plugins.show(
                        ui,
                        &mut self.app,
                        &mut self.plugin,
                        &mut self.query,
                        self.rows.len(),
                    )
                {
                    self.refresh();
                    return;
                }
                if self.rows.is_empty() {
                    if !self.root_plugins.has_rows() {
                        ui.centered_and_justified(|ui| ui.weak("No results"));
                    }
                    return;
                }
                if let Some(fields) = &self.inspection {
                    egui::SidePanel::right("inspect-dev")
                        .default_width(385.)
                        .resizable(true)
                        .show_inside(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("fields")
                                .show(ui, |ui| {
                                    for (index, (label, value)) in fields.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let selected = index == self.field_index;
                                            let heading = ui.selectable_label(selected, label);
                                            if selected && reveal_field {
                                                heading.scroll_to_me(None);
                                            }
                                            if heading.clicked()
                                                || ui.button("Copy").clicked()
                                                || (index == 0
                                                    && ctx.input_mut(|i| {
                                                        i.consume_key(
                                                            egui::Modifiers::COMMAND,
                                                            Key::Num1,
                                                        )
                                                    }))
                                            {
                                                self.field_index = index;
                                                ctx.copy_text(value.clone());
                                                self.notice = "Copied".into();
                                            }
                                        });
                                        ui.add(
                                            egui::Label::new(RichText::new(value).monospace())
                                                .wrap()
                                                .selectable(true),
                                        );
                                        ui.separator();
                                    }
                                });
                        });
                }
                self.result_page.begin(ctx);
                let results = self
                    .search_view
                    .list()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        self.motion.list_start(ui);
                        for (i, row) in self.rows.iter().enumerate() {
                            if pinned > 0 && i == pinned {
                                ui.add_space(15.);
                                if animate_list {
                                    self.motion.suggestions(ui);
                                } else {
                                    ui.label(
                                        RichText::new("  Suggestions")
                                            .size(13.)
                                            .color(Color32::from_rgb(154, 166, 188)),
                                    );
                                }
                                ui.add_space(3.);
                            }
                            let selected = i == self.selected && !self.root_plugins.focused();
                            let types = self
                                .app
                                .options
                                .get("search.hide_row_types")
                                .is_some_and(|v| v == false);
                            let chord = actions::binding_owner(row).and_then(|key| {
                                #[cfg(feature = "hotkeys")]
                                if !self.app.demo
                                    && let Some(active) = &self.shortcut
                                {
                                    return active.label(key);
                                }
                                self.preferences.item_chord(key)
                            });
                            let row_view = results::row(
                                ui,
                                row,
                                selected,
                                results::Labels {
                                    highlight: self.title_masks.get(i).copied().unwrap_or(0),
                                    types,
                                    chord,
                                    slot: (held && i < 9).then_some(i + 1),
                                    alias: actions::row_alias(&self.app, row),
                                    pinned: pinned == 0
                                        && self.app.profile.pins().contains(&row.key),
                                },
                                self.app.demo,
                                &self.query,
                                animate_list.then_some((&mut self.motion, i < pinned)),
                            );
                            let response = &row_view.response;
                            if !self.actions
                                && crate::preferences::contrast::requested_focus(response)
                            {
                                self.root_plugins.reset_selection();
                                self.selected = i;
                            }
                            self.result_page.row(i, response.rect, ui.clip_rect());
                            if i < pinned && response.drag_started() {
                                self.selected = i;
                            }
                            if i < pinned
                                && response.drag_stopped()
                                && let Some(pointer) = response.interact_pointer_pos()
                            {
                                let delta = ((pointer.y - response.rect.center().y)
                                    / response.rect.height())
                                .round() as isize;
                                let target = i.saturating_add_signed(delta).min(pinned - 1);
                                if target != i {
                                    reorder = Some((i, target));
                                }
                            }
                            if selected && !self.actions && (pin_step || step.is_some()) {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() && !self.actions {
                                self.root_plugins.reset_selection();
                                self.selected = i;
                                activate = true
                            }
                        }
                    });
                if results.content_size.y
                    > results.state.offset.y + results.inner_rect.height() + 1.
                {
                    results::fade_list(ui, results.inner_rect, self.studio.color());
                }
                self.search_view.offset(results.state.offset.y);
            });
        let (picked, pin) = self.action_menu(ctx, menu_step, enter, was_open);
        activate = picked || (activate && !was_open);
        if let Some(prompt) = ask_draft {
            self.open_ask_draft(ctx, &prompt);
        } else if let Some(row) = stage_link {
            self.stage_quicklink(row);
        } else if let Some(tab) = tab_pick {
            self.enter_dictionary_tab(ctx, tab);
        } else if let Some((from, to)) = reorder {
            if let Err(e) = self.reorder(from, to) {
                self.notice = e;
            }
        } else if let Some(flag) = pin {
            self.save_favorite(flag);
        } else if activate {
            self.activate(ctx);
        }
    }
}
impl eframe::App for Panel {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        demo_io::input(self.app.demo, input);
        crate::hotkeys::guard_raw_ime(ctx, input);
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let trace = self
            .app
            .options
            .contains_key("_perf")
            .then(std::time::Instant::now);
        if let Some(mut bridge) = self.bridge.take() {
            bridge.poll(ctx, self);
            self.bridge = Some(bridge);
        }
        // A key or pointer event sent to the previous view must not activate
        // a draft that arrived in the same frame from a navigation link.
        if std::mem::take(&mut self.navigation_pending) {
            self.screen_share.sync(ctx, &self.app);
            ctx.request_repaint();
            return;
        }
        if let Some(mode) = self.shell.poll(ctx, &mut self.app)
            && self.app.set_mode(mode).is_ok()
        {
            self.query.clear();
            self.actions = false;
            self.refresh();
        }
        self.draw(ctx);
        self.screen_share.sync(ctx, &self.app);
        #[cfg(feature = "hotkeys")]
        if let Some(shortcut) = &mut self.shortcut {
            // This runs even if a mode handler returned early on Escape,
            // navigation, a summon toggle, or a native focus transition.
            let focused = (self.app.mode == "settings" || self.binding_open)
                && crate::hotkeys::visibility(ctx) != Some(false)
                && ctx.input(|input| input.focused);
            let key_down = focused
                && (ctx.input(|input| !input.keys_down.is_empty())
                    || crate::preferences::Preferences::recorded_keys_down(ctx));
            let (listening, wait_release) = self.preferences.recording_scope(focused, key_down);
            if let Err(error) = shortcut.record_items(&self.app, listening, wait_release) {
                self.notice.clone_from(&error);
                self.preferences.recording_error(error);
                ctx.request_repaint();
            }
        }
        if !self.app.demo {
            let tick = self.alarm.poll(&self.app.home.join("share"));
            self.shell.set_deadline(tick.deadline);
            if let Some(delay) = tick.after {
                ctx.request_repaint_after(delay);
            }
            if let Some(msg) = tick.notice {
                self.notice = msg;
                self.countdown.finished(&self.notice);
                ctx.request_repaint();
            }
        }
        if let Some(state) = frame.wgpu_render_state() {
            self.studio
                .present(ctx, state, self.app.options.contains_key("_reduced_motion"));
            self.shader
                .update(ctx, state, &mut self.app, &mut self.notice);
        }
        self.tick_session(ctx);
        if let Some(message) = demo_io::finish(self.app.demo, ctx) {
            self.notice = message.into();
            ctx.request_repaint();
        }
        if let Some(start) = trace {
            eprintln!("frame_cpu_us={}", start.elapsed().as_micros());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_back_and_escape_cancel_a_plugin_confirmation_before_leaving() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        panel.app.set_mode("plugin").unwrap();
        panel.plugin = crate::plugin_panel::PluginPanel::with_test_confirmation();
        assert!(panel.back_within_view(&ctx));
        assert_eq!(panel.app.mode, "plugin");
        assert!(!panel.back_within_view(&ctx));
    }

    #[test]
    fn every_reference_command_activates_and_draws_in_an_isolated_demo() {
        let reference: serde_json::Value =
            serde_json::from_str(include_str!("../docs/reference.json")).unwrap();
        let catalog = Launcher::new(Default::default(), true);
        let mut seen = std::collections::HashSet::new();
        for entry in reference["commands"].as_array().unwrap() {
            let title = entry["title"].as_str().unwrap();
            let row = catalog
                .preference_rows()
                .iter()
                .find(|r| {
                    r.kind == "command"
                        && match entry["action"].as_str().unwrap() {
                            "QuitSwitchblade" => r.key == "command:quit",
                            "OpenSettings" => r.key == "command:settings",
                            "OpenTimers" => r.key == "command:timers",
                            _ => r.title == title,
                        }
                })
                .unwrap_or_else(|| panic!("missing {title}"));
            assert!(seen.insert(&row.key), "duplicate {title}");
            let ctx = egui::Context::default();
            let mut panel = Panel::new(Launcher::new(Default::default(), true));
            panel.rows = vec![row.clone()];
            panel.selected = 0;
            panel.activate(&ctx);
            if let Action::Mode(mode) = &row.action {
                assert_eq!(&panel.app.mode, mode, "{title}");
            }
            if matches!(row.action, Action::Shell(_)) {
                assert_eq!(panel.app.mode, "shell", "{title}");
            }
            let frame = ctx.run(Default::default(), |c| panel.draw(c));
            assert!(!frame.shapes.is_empty(), "{title}");
            assert!(panel.app.demo);
        }
        assert_eq!(seen.len(), 111);
    }
    #[test]
    fn desktop_actions_are_isolated_in_demo() {
        let ctx = egui::Context::default();
        for (query, mode, message) in [
            ("Left Half", "root", "window changes disabled"),
            ("Volume Up", "root", "media disabled"),
            ("Create Snippet", "snippets", ""),
            ("Paste Deck", "clipboard", ""),
            ("Switch Summon Hotkey", "root", "shortcut changes disabled"),
            ("Reset All Ranking", "settings", ""),
        ] {
            let mut panel = Panel::new(Launcher::new(Default::default(), true));
            panel.query = query.into();
            panel.refresh();
            assert_eq!(panel.rows[0].title, query);
            panel.activate(&ctx);
            assert_eq!(panel.app.mode, mode);
            assert!(panel.notice.contains(message));
            assert!(panel.layout.is_none());
            let _ = ctx.run(Default::default(), |c| panel.draw(c));
        }
    }
    #[test]
    fn leading_question_mark_stages_an_ai_draft_even_for_other_keywords() {
        for (query, prompt) in [
            ("?  ", ""),
            ("? def", "def"),
            ("? gh why ", "gh why"),
            ("?x", "x"),
        ] {
            let ctx = egui::Context::default();
            let mut panel = Panel::new(Launcher::new(Default::default(), true));
            panel.query = "x?".into();
            assert!(panel.ask_tab_prompt().is_none());
            panel.query = query.into();
            panel.refresh();
            assert_eq!(panel.ask_tab_prompt(), Some(prompt));
            panel.actions = true;
            assert!(panel.ask_tab_prompt().is_none());
            panel.actions = false;
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |c| panel.draw(c));
            assert_eq!(panel.app.mode, "ai");
            assert!(panel.query.is_empty() && panel.inspection.is_none());
        }
    }

    #[test]
    fn dictionary_keyword_tab_opens_the_requested_view_and_preserves_other_tab_actions() {
        for (keyword, tab) in [("DEF", 0), ("syn", 1), ("origin", 2)] {
            let ctx = egui::Context::default();
            let mut panel = Panel::new(Launcher::new(Default::default(), true));
            panel.query = keyword.into();
            panel.refresh();
            assert_eq!(panel.dictionary_tab_target(), Some(tab));
            panel.actions = true;
            assert!(panel.dictionary_tab_target().is_none());
            panel.actions = false;
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |c| panel.draw(c));
            assert_eq!(panel.app.mode, "dictionary");
            assert!(panel.query.is_empty() && panel.inspection.is_none());
        }
    }

    #[test]
    fn tab_inspects_and_escape_keeps_original_expression() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        panel.query = "0 9 * * 1-5".into();
        panel.refresh();
        let input = |key| egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(Default::default(), |c| panel.draw(c));
        let _ = ctx.run(input(Key::Tab), |c| panel.draw(c));
        let fields = panel.inspection.as_ref().unwrap();
        assert_eq!(fields.len(), 11);
        assert_eq!(fields[5], ("Weekday".into(), "1-5".into()));
        assert_eq!(fields[6].0, "Next run 1");
        let _ = ctx.run(input(Key::Escape), |c| panel.draw(c));
        assert!(panel.inspection.is_none());
        assert_eq!(panel.query, "0 9 * * 1-5");
    }
    #[test]
    fn storage_navigation_keeps_the_filter_out_of_root_and_clears_it_on_leave() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        panel.app.set_mode("storage").unwrap();
        panel.apply_navigation_query("zip".into());
        assert!(panel.query.is_empty());
        let _ = ctx.run(Default::default(), |ctx| panel.draw(ctx));
        assert!(panel.back_within_view(&ctx));
        assert!(!panel.back_within_view(&ctx));
        panel.apply_navigation_query("library".into());
        let _ = ctx.run(Default::default(), |ctx| panel.draw(ctx));
        panel.app.set_mode("root").unwrap();
        panel.refresh();
        panel.app.set_mode("storage").unwrap();
        panel.refresh();
        let _ = ctx.run(Default::default(), |ctx| panel.draw(ctx));
        assert!(!panel.back_within_view(&ctx));
    }

    #[test]
    fn stage_selects_one_builtin_without_activation() {
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        for (id, key) in [("restart", "restart"), ("quit", "quit")] {
            panel.app.options.insert(
                "_stage_link".into(),
                format!("switchblade://command/{id}").into(),
            );
            panel.apply_navigation_query(String::new());
            assert!(panel.navigation_pending);
            assert!(panel.query.is_empty());
            assert_eq!(panel.rows.len(), 1);
            assert_eq!(panel.rows[panel.selected].key, format!("command:{key}"));
            assert!(!panel.app.options.contains_key("_stage_link"));
        }
        panel.apply_navigation_query("abc".into());
        assert_eq!(panel.query, "abc");
    }

    #[test]
    fn inspector_navigation_copies_the_field_without_running_a_result() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        panel.query = r#"["zero","one"]"#.into();
        panel.refresh();
        let _ = ctx.run(Default::default(), |c| panel.draw(c));
        let row = panel.selected;
        let mut press = |key| {
            ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                    ..Default::default()
                },
                |c| panel.draw(c),
            )
        };
        let _ = press(Key::Tab);
        let _ = press(Key::ArrowDown);
        let frame = press(Key::Enter);
        assert!(
            frame
                .platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd,egui::OutputCommand::CopyText(value) if value=="one"))
        );
        assert_eq!(panel.selected, row);
        assert_eq!(panel.field_index, 1);
        assert!(panel.inspection.is_some());
    }
    #[test]
    fn render_and_type_without_display() {
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        let ctx = egui::Context::default();
        let frame = ctx.run(Default::default(), |c| panel.draw(c));
        assert!(!frame.shapes.is_empty());
        let input = egui::RawInput {
            events: vec![egui::Event::Text("20% off 150".into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |c| panel.draw(c));
        assert_eq!(panel.rows[0].title, "120");
        panel.activate(&ctx);
        assert_eq!(panel.notice, "Copied");
    }
}
