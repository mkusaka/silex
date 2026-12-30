//! Live desktop appearance, plus an opt-in Spotlight shortcut repair.
mod studio;
#[cfg(any(target_os = "macos", windows, test))]
mod tray;
use eframe::egui::{self, IconData, ViewportCommand};
use silex::Launcher;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Style {
    #[default]
    Vamp,
    Velvet,
}

impl Style {
    fn label(self) -> &'static str {
        match self {
            Self::Vamp => "Vamp",
            Self::Velvet => "Velvet",
        }
    }

    // A beveled flint with three faces on a rounded, shaded tile.
    fn icon(self, thread: bool) -> IconData {
        const EDGE: u32 = 128;
        let mut rgba = Vec::with_capacity((EDGE * EDGE * 4) as usize);
        let (base, light, mid, shadow) = match self {
            Self::Vamp => (
                [104., 9., 49.],
                [255, 229, 215],
                [255, 123, 105],
                [214, 45, 81],
            ),
            Self::Velvet => (
                [46., 22., 99.],
                [219, 246, 255],
                [134, 187, 255],
                [141, 84, 231],
            ),
        };
        for y in 0..EDGE {
            for x in 0..EDGE {
                let u = (x as f32 + 0.5) / EDGE as f32;
                let v = (y as f32 + 0.5) / EDGE as f32;
                let corner = ((u - 0.5).abs() - 0.275)
                    .max(0.)
                    .hypot(((v - 0.5).abs() - 0.275).max(0.));
                let alpha = ((0.21 - corner) * EDGE as f32 + 0.5).clamp(0., 1.);
                let left = 0.22 + (v - 0.56).abs() * 0.89;
                let right = 0.78 - (v - 0.44).abs() * 0.7;
                let thread_distance = (v - (0.80 - 0.61 * u)).abs();
                let rgb = if thread && (0.13..0.87).contains(&u) && thread_distance < 0.018 {
                    [255, 210, 113]
                } else if u < left || u > right {
                    base.map(|c| (c * (1.42 - 0.48 * v - 0.34 * u)) as u8)
                } else if u < 0.6 - 0.23 * v {
                    light
                } else if v < 0.66 - 0.29 * u {
                    mid
                } else {
                    shadow
                };
                rgba.extend_from_slice(&rgb);
                rgba.push((alpha * 255.) as u8);
            }
        }
        IconData {
            width: EDGE,
            height: EDGE,
            rgba,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Profile {
    dock: bool,
    menu: bool,
    style: Style,
    thread: bool,
}
impl Profile {
    fn load(app: &Launcher) -> Self {
        if app.demo {
            return Self {
                thread: app
                    .options
                    .get("app_icon_thread")
                    .is_some_and(|v| v == true),
                ..Self::default()
            };
        }
        let config = app.home.join("config");
        if !config.join("control-settings.json").exists()
            && let Ok(text) = fs::read_to_string(config.join("shell.tsv"))
            && let Some(legacy) = Self::parse(&text)
        {
            return legacy;
        }
        let enabled = |key: &str| app.options.get(key).is_some_and(|v| v == true);
        Self {
            dock: enabled("dock_icon"),
            menu: enabled("menu_bar_icon"),
            thread: enabled("app_icon_thread"),
            style: if app.options.get("app_icon").is_some_and(|v| v == "velvet") {
                Style::Velvet
            } else {
                Style::Vamp
            },
        }
    }
    fn parse(s: &str) -> Option<Self> {
        let [style, dock, menu]: [&str; 3] = s
            .trim_end_matches(['\r', '\n'])
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        Some(Self {
            style: match style {
                "Vamp" => Style::Vamp,
                "Velvet" => Style::Velvet,
                _ => return None,
            },
            dock: dock.parse().ok()?,
            menu: menu.parse().ok()?,
            thread: false,
        })
    }
    fn save(self, home: &Path, previous: Self) -> Result<(), String> {
        let dir = home.join("config");
        let old = if dir.join("control-settings.json").exists() {
            previous
        } else {
            Self::default()
        };
        for (key, value, changed) in [
            ("dock_icon", self.dock.to_string(), self.dock != old.dock),
            (
                "menu_bar_icon",
                self.menu.to_string(),
                self.menu != old.menu,
            ),
            (
                "app_icon",
                self.style.label().to_ascii_lowercase(),
                self.style != old.style,
            ),
            (
                "app_icon_thread",
                self.thread.to_string(),
                self.thread != old.thread,
            ),
        ] {
            if changed || previous != old {
                silex::settings::registry::command(&dir, false, "set", &[key.into(), value])?;
            }
        }
        Ok(())
    }
}

pub fn startup_icon(app: &Launcher) -> IconData {
    let profile = Profile::load(app);
    profile.style.icon(profile.thread)
}

#[derive(Default)]
pub struct ShellPrefs {
    profile: Profile,
    key: String,
    message: String,
    previews: Vec<(Style, egui::TextureHandle)>,
    actions: bool,
    #[cfg(any(target_os = "macos", windows))]
    menu: Option<platform::Menu>,
    #[cfg(any(target_os = "macos", windows))]
    meetings: tray::Meetings,
    #[cfg(any(target_os = "macos", windows))]
    deadline: Option<i64>,
}

impl ShellPrefs {
    pub fn resident(&self) -> bool {
        #[cfg(any(target_os = "macos", windows))]
        {
            self.menu.is_some()
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            false
        }
    }

    pub fn set_deadline(&mut self, end: Option<i64>) {
        #[cfg(any(target_os = "macos", windows))]
        {
            if self.deadline != end
                && let Some(menu) = self.menu.as_mut()
            {
                menu.status(end, &self.meetings.title);
            }
            self.deadline = end;
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = end;
    }

    pub fn poll(&mut self, ctx: &egui::Context, app: &Launcher) -> Option<&'static str> {
        #[cfg(any(target_os = "macos", windows))]
        {
            use std::sync::mpsc::TryRecvError;
            use tray::Action;
            if app.demo {
                return None;
            }
            let menu = self.menu.as_mut()?;
            let enabled = app
                .options
                .get("meeting_notifications")
                .is_some_and(|v| v == true);
            let meeting = self.meetings.poll(&app.home, enabled);
            menu.status(self.deadline, meeting);
            match menu.events.try_recv() {
                Ok(Action::Open) => return Some("root"),
                Ok(Action::Settings) => return Some("settings"),
                #[cfg(any(target_os = "macos", test))]
                Ok(Action::Join) if !meeting.is_empty() => return Some("join-meeting"),
                #[cfg(any(target_os = "macos", test))]
                Ok(Action::Join) => return Some("schedule"),
                Ok(Action::Quit) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Ok(Action::Hide) => {
                    if let Err(e) = self.apply(
                        ctx,
                        &app.home,
                        Profile {
                            menu: false,
                            ..self.profile
                        },
                    ) {
                        self.message = e;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.menu = None;
                    self.meetings = Default::default();
                    self.message = "Status icon stopped. Toggle it to retry.".into();
                    reveal(ctx);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = (ctx, app);
        None
    }

    pub fn start(&mut self, ctx: &egui::Context, app: &Launcher) {
        self.profile = Profile::load(app);
        if app.demo {
            return;
        }
        self.icon(ctx);
        if self.profile.menu
            && let Err(e) = self.set_menu(ctx, true)
        {
            self.message = e;
        }
        #[cfg(target_os = "macos")]
        if !self.profile.dock
            && let Err(e) = platform::dock(false)
        {
            self.message = e;
        }
    }

    pub fn select(&mut self, key: &str) {
        self.key = key.to_owned();
        self.actions = false;
        self.message.clear();
    }

    fn icon(&mut self, ctx: &egui::Context) {
        let icon = self.profile.style.icon(self.profile.thread);
        #[cfg(target_os = "macos")]
        if let Err(e) = platform::tile(&icon) {
            self.message = e
        }
        ctx.send_viewport_cmd(ViewportCommand::Icon(Some(icon.into())));
    }

    fn set_menu(&mut self, ctx: &egui::Context, enabled: bool) -> Result<(), String> {
        #[cfg(any(target_os = "macos", windows))]
        {
            if self.menu.is_some() == enabled {
                return Ok(());
            }
            if !enabled {
                self.meetings = Default::default();
            }
            self.menu = if enabled {
                Some(platform::Menu::new(ctx.clone())?)
            } else {
                None
            };
            Ok(())
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (ctx, enabled);
            Err("Menu bar icons require macOS or Windows.".into())
        }
    }

    fn apply(&mut self, ctx: &egui::Context, home: &Path, next: Profile) -> Result<(), String> {
        let old = self.profile;
        if next.menu != old.menu {
            self.set_menu(ctx, next.menu)?
        }
        #[cfg(target_os = "macos")]
        if next.dock != old.dock {
            platform::dock(next.dock)?
        }
        if let Err(e) = next.save(home, old) {
            if next.menu != old.menu {
                let _ = self.set_menu(ctx, old.menu);
            }
            #[cfg(target_os = "macos")]
            if next.dock != old.dock {
                let _ = platform::dock(old.dock);
            }
            return Err(e);
        }
        self.profile = next;
        self.message = "Saved.".into();
        if next.thread != old.thread {
            self.previews.clear();
        }
        if next.style != old.style || next.thread != old.thread || (next.dock && !old.dock) {
            self.icon(ctx)
        }
        Ok(())
    }

    pub(crate) fn showing_icon_picker(&self) -> bool {
        matches!(self.key.as_str(), "" | "app-icon")
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.showing_icon_picker() {
            self.picker(ui, app);
            return;
        }
        let mut next = self.profile;
        if app.demo {
            ui.label("Desktop changes are disabled in demo mode.");
        }
        ui.add_enabled_ui(!app.demo, |ui| match self.key.as_str() {
            "dock-icon" => {
                ui.heading("Toggle Dock Icon");
                if cfg!(target_os = "macos") {
                    ui.label("Hiding the Dock icon also removes Silex from the app switcher.");
                    ui.checkbox(&mut next.dock, "Show Silex in the Dock");
                } else {
                    ui.label("The Dock is available on macOS.");
                }
            }
            "menu-icon" => {
                ui.heading("Toggle Menu Bar Icon");
                if cfg!(any(target_os = "macos", windows)) {
                    ui.label("Click the icon to show Silex. Right-click for settings, hide and quit.");
                    ui.label("Meeting reminders also show the next local meeting title and time on the icon menu or tooltip.");
                    ui.checkbox(&mut next.menu, "Show Silex in the menu bar or system tray");
                } else {
                    ui.label("Menu bar icons require macOS or Windows.");
                }
            }
            "restore-spotlight" => {
                ui.heading("Restore Spotlight ⌘Space");
                #[cfg(target_os = "macos")]
                {
                    ui.label(concat!(
                        "Replace Spotlight’s search shortcut with ⌘Space. ",
                        "If Silex uses this shortcut, it will switch to ⌥Space ",
                        "after you restart Silex."
                    ));
                    if ui.button("Restore Spotlight and save shortcut").clicked() {
                        self.message = platform::restore(&app.home).unwrap_or_else(|e| e);
                    }
                }
                #[cfg(not(target_os = "macos"))]
                ui.label("Spotlight is available on macOS.");
            }
            _ => {}
        });
        if !app.demo
            && next != self.profile
            && let Err(e) = self.apply(ui.ctx(), &app.home, next)
        {
            self.message = e;
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
fn reveal(ctx: &egui::Context) {
    crate::hotkeys::set_visible(ctx, true);
}

#[cfg(any(target_os = "macos", test))]
fn move_conflict(home: &Path) -> Result<bool, String> {
    use silex::settings::{cli, registry};
    let config = home.join("config");
    if let Some(chord) = registry::hotkey(&config) {
        if chord != "Super+Space" {
            return Ok(false);
        }
        registry::command(
            &config,
            false,
            "set",
            &["summon_hotkey".into(), "Alt+Space".into()],
        )?;
        return Ok(true);
    }
    let prefs: serde_json::Value =
        serde_json::from_str(&cli(&["hotkey".into()], home)?).map_err(|e| e.to_string())?;
    if prefs["hotkey"] == "Super+Space" {
        cli(&["hotkey".into(), "Alt+Space".into()], home)?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{
        IconData, egui,
        tray::{self, Action},
    };
    use dispatch2::{DispatchQueue, DispatchTime};
    use objc2::{AnyThread, MainThreadMarker, rc::Retained};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSButtonType, NSEventMask,
        NSEventModifierFlags, NSEventType, NSImage, NSImageView, NSPopUpButtonCell, NSStatusBar,
        NSStatusItem,
    };
    use objc2_foundation::{NSData, NSString};
    use std::{
        cell::RefCell,
        path::Path,
        process::Command,
        sync::{Arc, Weak},
    };

    fn main_thread() -> Result<MainThreadMarker, String> {
        MainThreadMarker::new().ok_or_else(|| "This action requires the app's main thread.".into())
    }

    pub fn dock(visible: bool) -> Result<(), String> {
        let app = NSApplication::sharedApplication(main_thread()?);
        let policy = if visible {
            NSApplicationActivationPolicy::Regular
        } else {
            NSApplicationActivationPolicy::Accessory
        };
        if app.setActivationPolicy(policy) {
            Ok(())
        } else {
            Err("macOS declined the Dock icon change.".into())
        }
    }

    pub fn tile(icon: &IconData) -> Result<(), String> {
        let mtm = main_thread()?;
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, icon.width, icon.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        {
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer
                .write_image_data(&icon.rgba)
                .map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))
            .ok_or("Cannot decode Dock icon.")?;
        let tile = NSApplication::sharedApplication(mtm).dockTile();
        let view = NSImageView::imageViewWithImage(&image, mtm);
        tile.setContentView(Some(&view));
        tile.display();
        Ok(())
    }

    // Keep AppKit objects on the UI thread. A toggle button latches the click
    // even when the launcher window is hidden and eframe is not rendering.
    thread_local! {
        static MEETING:RefCell<String>=const{RefCell::new(String::new())};
        static DEADLINE:std::cell::Cell<Option<i64>>=const{std::cell::Cell::new(None)};
        static DISPLAY:std::cell::Cell<Option<i64>>=const{std::cell::Cell::new(None)};
        static ITEM:RefCell<Option<Retained<NSStatusItem>>>=const{RefCell::new(None)};
    }

    pub struct Menu {
        _lifetime: Arc<()>,
        pub(super) events: std::sync::mpsc::Receiver<Action>,
    }
    impl Menu {
        pub fn status(&mut self, end: Option<i64>, meeting: &str) {
            DEADLINE.set(end);
            MEETING.with_borrow_mut(|text| {
                if text != meeting {
                    meeting.clone_into(text);
                }
            });
        }
        pub fn new(ctx: egui::Context) -> Result<Self, String> {
            let mtm = main_thread()?;
            let bar = NSStatusBar::systemStatusBar();
            let item = bar.statusItemWithLength(-1.);
            let Some(button) = item.button(mtm) else {
                bar.removeStatusItem(&item);
                return Err("Cannot create menu bar button.".into());
            };
            button.setButtonType(NSButtonType::Toggle);
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
            button.setTitle(&NSString::from_str("◈"));
            button.setToolTip(Some(&NSString::from_str("Show Silex")));
            DISPLAY.set(None);
            ITEM.set(Some(item));
            let token = Arc::new(());
            let (tx, events) = std::sync::mpsc::channel();
            poll(ctx, Arc::downgrade(&token), tx);
            Ok(Self {
                _lifetime: token,
                events,
            })
        }
    }
    fn poll(ctx: egui::Context, token: Weak<()>, tx: std::sync::mpsc::Sender<Action>) {
        let _ = DispatchQueue::main().after(DispatchTime::NOW.time(125_000_000), move || {
            if token.upgrade().is_none() {
                return;
            }
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // Never hold a RefCell borrow during AppKit's nested menu tracking loop.
            if let Some(button) =
                ITEM.with_borrow(|item| item.as_ref().and_then(|item| item.button(mtm)))
            {
                let left = DEADLINE.get().and_then(|end| {
                    let remaining = end.saturating_sub(chrono::Utc::now().timestamp());
                    (remaining > 0).then_some(remaining)
                });
                if DISPLAY.replace(left) != left {
                    let title = left.map_or_else(
                        || "◈".to_owned(),
                        |n| format!("◈ {}", silex::timers::clock(n)),
                    );
                    button.setTitle(&NSString::from_str(&title));
                    if left.is_none() {
                        ctx.request_repaint();
                    }
                }
                if button.state() != 0 {
                    button.setState(0);
                    let context = NSApplication::sharedApplication(mtm)
                        .currentEvent()
                        .is_some_and(|e| {
                            matches!(
                                e.r#type(),
                                NSEventType::RightMouseDown | NSEventType::RightMouseUp
                            ) || e.modifierFlags().intersects(
                                NSEventModifierFlags::Option | NSEventModifierFlags::Control,
                            )
                        });
                    if context {
                        let choices = MEETING.with_borrow(|line| tray::mac_choices(line));
                        let cell = NSPopUpButtonCell::new(mtm);
                        cell.setAutoenablesItems(false);
                        cell.addItemWithTitle(&NSString::from_str("Silex"));
                        for (label, _) in &choices {
                            cell.addItemWithTitle(&NSString::from_str(label));
                        }
                        cell.selectItemAtIndex(0);
                        cell.performClickWithFrame_inView(button.bounds(), &button);
                        if let Some(action) = tray::selection(&choices, cell.indexOfSelectedItem())
                            && tx.send(action).is_ok()
                        {
                            super::reveal(&ctx);
                        }
                    } else {
                        super::reveal(&ctx);
                    }
                }
            }
            poll(ctx, token, tx);
        });
    }
    impl Drop for Menu {
        fn drop(&mut self) {
            DEADLINE.set(None);
            MEETING.set(String::new());
            if let Some(item) = ITEM.take() {
                NSStatusBar::systemStatusBar().removeStatusItem(&item);
            }
        }
    }

    pub fn restore(home: &Path) -> Result<String, String> {
        // defaults -dict-add merges an individual symbolic hotkey and leaves
        // every unrelated shortcut in the domain intact.
        let entry = "<dict><key>enabled</key><true/><key>value</key><dict><key>type</key><string>standard</string><key>parameters</key><array><integer>32</integer><integer>49</integer><integer>1048576</integer></array></dict></dict>";
        let status = Command::new("/usr/bin/defaults")
            .args([
                "write",
                "com.apple.symbolichotkeys",
                "AppleSymbolicHotKeys",
                "-dict-add",
                "64",
                entry,
            ])
            .output()
            .map_err(|e| e.to_string())?
            .status;
        if !status.success() {
            return Err("macOS declined the Spotlight shortcut change.".into());
        }
        let moved = super::move_conflict(home).map_err(|e| {
            format!("Spotlight was updated. Could not update the Silex shortcut. {e}")
        })?;
        let activate = "/System/Library/PrivateFrameworks/SystemAdministration.framework/Resources/activateSettings";
        let applied = Command::new(activate)
            .arg("-u")
            .output()
            .is_ok_and(|o| o.status.success());
        let mut message = String::from("Spotlight shortcut saved.");
        if moved {
            message.push_str(" Restart Silex to use ⌥Space.")
        }
        if !applied {
            message.push_str(" Sign out and back in to refresh macOS shortcuts.")
        }
        Ok(message)
    }
}

#[cfg(windows)]
#[path = "shell_prefs/windows.rs"]
mod platform;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_tiles_are_distinct_square_rgba() {
        let a = Style::Vamp.icon(false);
        let b = Style::Velvet.icon(false);
        assert_ne!(a.rgba, Style::Vamp.icon(true).rgba);
        assert_eq!(a.width, a.height);
        assert_eq!(a.rgba.len(), (a.width * a.height * 4) as usize);
        assert_eq!(a.rgba[3], 0);
        assert_eq!(a.rgba[4 * 64 * 129 + 3], 255);
        assert_ne!(a.rgba, b.rgba);
    }
    #[test]
    fn reject_malformed_profile() {
        for bad in [
            "Vamp\ttrue",
            "Vamp\tX\ttrue",
            "bad\tfalse\ttrue",
            "Velvet\tfalse\ttrue\textra",
        ] {
            assert_eq!(Profile::parse(bad), None);
        }
    }
    #[test]
    fn isolated_profile_and_conflicts() {
        let dir = std::env::temp_dir().join(format!(
            "silex-shell-{}-{}",
            std::process::id(),
            getrandom::u64().unwrap()
        ));
        let profile = Profile {
            style: Style::Velvet,
            dock: false,
            menu: true,
            thread: true,
        };
        profile.save(&dir, Profile::default()).unwrap();
        let config = dir.join("config");
        let values = silex::settings::registry::overrides(&config).unwrap();
        assert_eq!(values["app_icon"], "velvet");
        assert_eq!(values["app_icon_thread"], true);
        assert_eq!(values["menu_bar_icon"], true);
        Profile::default().save(&dir, profile).unwrap();
        assert!(
            silex::settings::registry::overrides(&config)
                .unwrap()
                .is_empty()
        );
        let app = Launcher::new(dir.clone(), true);
        assert_eq!(Profile::load(&app), Profile::default());
        assert!(!move_conflict(&dir).unwrap());
        for (input, changed) in [("Shift+Super+Space", false), ("Cmd+Space", true)] {
            silex::settings::cli(&["hotkey".into(), input.into()], &dir).unwrap();
            assert_eq!(move_conflict(&dir).unwrap(), changed);
            let stored = fs::read_to_string(dir.join("config/hotkey.txt")).unwrap();
            assert_eq!(stored.trim(), if changed { "Alt+Space" } else { input });
        }
        // Spotlight conflicts with native Super+Space. Portable profiles
        // swap Command and Control on Windows.
        let (command, control) = if cfg!(windows) {
            ("Ctrl+Space", "Super+Space")
        } else {
            ("Super+Space", "Ctrl+Space")
        };
        for (portable, native) in [("cmd+space", command), ("ctrl+space", control)] {
            silex::settings::registry::command(
                &config,
                false,
                "set",
                &["summon_hotkey".into(), portable.into()],
            )
            .unwrap();
            assert_eq!(
                silex::settings::registry::hotkey(&config).as_deref(),
                Some(native)
            );
            let conflict = native == "Super+Space";
            assert_eq!(move_conflict(&dir).unwrap(), conflict);
            let expected = if conflict { "Alt+Space" } else { native };
            assert_eq!(
                silex::settings::registry::hotkey(&config).as_deref(),
                Some(expected)
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
