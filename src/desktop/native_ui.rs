mod camera;
mod devices;
mod discovery;
mod playback;
mod uninstall;
mod updates;
use super::{Panel, egui};
use silex::native;
use std::sync::mpsc::{self, Receiver};

struct OriginReview {
    action: &'static str,
    origin: (u64, u32),
    started: std::time::SystemTime,
}
impl OriginReview {
    fn matches(&self, key: &str, origin: (u64, u32)) -> bool {
        self.action == key && self.origin == origin
    }
}

#[derive(Default)]
pub(super) struct NativeUi {
    discovery: discovery::Discovery,
    camera: Option<camera::Camera>,
    landing: Option<&'static str>,
    devices: Option<devices::Devices>,
    demo_snapshots: devices::DemoSnapshots,
    review: Option<uninstall::Review>,
    lifecycle: Option<(native::application::Operation, String, String)>,
    pending: Option<&'static str>,
    exempt: Option<OriginReview>,
    task: Option<Receiver<Result<String, String>>>,
    copy: bool,
    download: Option<native::DownloadChoice>,
}
#[cfg(feature = "hotkeys")]
impl NativeUi {
    pub(super) fn reset_review_on_summon(&mut self) {
        self.lifecycle = None;
        self.pending = None;
        self.exempt = None;
        self.download = None;
        self.camera = None;
        self.landing = None;
        self.devices = None;
        if !matches!(self.review, Some(uninstall::Review::Working(_))) {
            self.review = None;
        }
    }
}
impl NativeUi {
    #[cfg(feature = "capture")]
    pub(super) fn device_actions_open(&self) -> bool {
        self.devices
            .as_ref()
            .is_some_and(devices::Devices::actions_open)
    }
    #[cfg(feature = "capture")]
    pub(super) fn camera_actions_open(&self) -> bool {
        self.camera.as_ref().is_some_and(camera::Camera::menu_open)
    }
    pub(super) fn overlay(&self) -> Option<&'static str> {
        if self.landing.is_some() {
            self.landing
        } else if self.camera.is_some() {
            Some("camera")
        } else {
            self.devices.as_ref().map(|d| d.key)
        }
    }
    pub(super) fn busy(&self) -> bool {
        self.guarded() || self.devices.is_some()
    }

    #[cfg(feature = "hotkeys")]
    pub(super) fn guards_blur(&self) -> bool {
        self.guarded()
            || self
                .devices
                .as_ref()
                .is_some_and(devices::Devices::guards_blur)
    }

    fn guarded(&self) -> bool {
        self.lifecycle.is_some()
            || self.landing.is_some()
            || self.pending.is_some()
            || self.camera.is_some()
            || self.review.is_some()
            || self.task.is_some()
    }
}
impl NativeUi {
    pub(super) fn clear_device_navigation(&mut self) {
        // A new link must not inherit pending commands, reviews, or a worker's reply.
        self.landing = None;
        self.camera = None;
        self.devices = None;
    }

    pub(super) fn close_device_actions(&mut self) -> bool {
        self.devices
            .as_mut()
            .is_some_and(devices::Devices::close_actions)
    }
}
impl Panel {
    // A native overlay can be opened from any underlying view. The visible
    // panel determines how long its state survives dismissal.
    #[cfg(feature = "hotkeys")]
    pub(super) fn summon_mode(&self) -> &str {
        if let Some(mode) = self.native.overlay() {
            return mode;
        }
        if self.native.guarded() {
            return "root";
        }
        match self.app.mode.as_str() {
            "shell" if self.shell.showing_icon_picker() => "app-icon",
            "plugin"
                if self.plugin.showing_speedtest()
                    || self.app.options.contains_key("_speed_demo") =>
            {
                "speedtest"
            }
            mode => mode,
        }
    }

    fn exempt_origin(&self) -> Option<(u64, u32)> {
        #[cfg(all(feature = "hotkeys", any(windows, target_os = "macos")))]
        {
            self.shortcut.as_ref()?.exempt_origin()
        }
        #[cfg(not(all(feature = "hotkeys", any(windows, target_os = "macos"))))]
        {
            None
        }
    }
    pub(super) fn open_device_navigation(
        &mut self,
        key: &'static str,
        filter: String,
        ctx: &egui::Context,
    ) {
        if self.native.busy() {
            return;
        }
        match key {
            "camera" | "speedtest" if filter.is_empty() => self.native.landing = Some(key),
            "audio" | "bluetooth" => {
                self.native.devices = Some(self.native.demo_snapshots.browse(
                    key,
                    filter,
                    ctx,
                    self.app.demo,
                ));
            }
            _ => return,
        }
        ctx.request_repaint();
    }

    fn activate_landing(&mut self, ctx: &egui::Context) {
        match self.native.landing.take() {
            Some("camera") => self.start_native("camera", ctx, false),
            Some("speedtest") => {
                let _ = self.app.set_mode("plugin");
                if self.app.demo {
                    self.app.options.insert("_speed_demo".into(), true.into());
                } else {
                    self.plugin.open(&self.app, "ext:speedtest/run");
                }
            }
            _ => return,
        }
        ctx.request_repaint();
    }

    pub(super) fn start_native(&mut self, key: &'static str, ctx: &egui::Context, confirmed: bool) {
        if key == "camera" {
            self.native.camera = Some(camera::Camera::new(
                ctx,
                self.app.demo,
                self.app.options.get("_scan").and_then(|v| v.as_str()),
            ));
            ctx.request_repaint();
            return;
        }
        if self.native.task.is_some() {
            self.notice = "Another action is running".into();
            return;
        }
        if matches!(key, "audio" | "bluetooth") {
            self.native.devices = Some(self.native.demo_snapshots.open(key, ctx, self.app.demo));
            ctx.request_repaint();
            return;
        }
        if key == "check-updates" && !confirmed {
            self.native.pending = Some(key);
            ctx.request_repaint();
            return;
        }
        if self.app.demo {
            self.notice = "Demo · system actions disabled".into();
            return;
        }
        let mut exempt = None;
        let mut front_target = None;
        let restart = key == "restart-frontmost";
        let hide_others = key == "hide-others";
        if key == "quit-all-other-apps" || restart || hide_others {
            let reviewed = self.native.exempt.take();
            let Some(origin) = self.exempt_origin() else {
                self.notice = if restart {
                    "Summon from the app you want to restart."
                } else {
                    "Summon from the app you want to keep open."
                }
                .into();
                return;
            };
            if hide_others {
                front_target = Some((origin.1, std::time::SystemTime::now()));
            } else if confirmed {
                let Some(ticket) = reviewed.filter(|r| r.matches(key, origin)) else {
                    self.notice = "The foreground application changed. Summon again.".into();
                    return;
                };
                front_target = Some((origin.1, ticket.started));
            } else {
                self.native.exempt = Some(OriginReview {
                    action: key,
                    origin,
                    started: std::time::SystemTime::now(),
                });
            }
            exempt = Some(origin.1);
        }
        if !confirmed && native::requires_confirmation(key) {
            if key == "latest-open" {
                match native::DownloadChoice::resolve() {
                    Ok(choice) => self.native.download = Some(choice),
                    Err(e) => {
                        self.notice = e;
                        return;
                    }
                }
            }
            self.native.pending = Some(key);
            return;
        }
        self.native.copy = matches!(key, "pick-color" | "copy-now-playing");
        let (tx, rx) = mpsc::sync_channel(1);
        self.native.task = Some(rx);
        self.notice = "Waiting for system…".into();
        let ctx = ctx.clone();
        let choice = self.native.download.take();
        let prefix = match key {
            "audio-next-input" => Some("audio:in:"),
            "audio-next-output" => Some("audio:out:"),
            _ => None,
        };
        let pins: Vec<_> = self
            .app
            .profile
            .pins()
            .iter()
            .filter(|id| prefix.is_some_and(|p| id.starts_with(p)))
            .cloned()
            .collect();
        std::thread::spawn(move || {
            let result = if !pins.is_empty() {
                devices::favorites::cycle(key, &pins)
            } else if key == "latest-open" {
                choice
                    .ok_or_else(|| String::from("Select a download first"))
                    .and_then(|c| c.open())
            } else if cfg!(windows) && hide_others {
                native::visibility_windows::perform(key, front_target)
            } else if cfg!(target_os = "macos") && (hide_others || (confirmed && restart)) {
                native::front_mac::perform(key, front_target)
            } else if confirmed && restart {
                native::restart_windows::confirmed(front_target)
            } else if confirmed && native::quit::bulk(key) {
                native::quit::confirmed(key, exempt)
            } else if native::requires_confirmation(key) && confirmed {
                native::run_confirmed(key)
            } else {
                native::run(key)
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(super) fn review_app_action(&mut self, op: native::application::Operation) {
        if self.app.demo || self.native.task.is_some() {
            return;
        }
        if let Some(row) = self.rows.get(self.selected)
            && row.kind == "app"
            && let super::Action::Open(path) = &row.action
        {
            self.native.lifecycle = Some((op, row.title.clone(), path.clone()));
        }
    }
    pub(super) fn poll_native(&mut self, ctx: &egui::Context, escape: bool) -> bool {
        if let Some(key) = self.native.landing {
            let mut cancel = escape;
            let mut start = false;
            egui::CentralPanel::default().show(ctx, |ui| {
                // Separate focus and click identities from the previous screen.
                ui.push_id(("navigation-landing", key), |ui| {
                    if key == "camera" {
                        ui.heading("Camera");
                        ui.label("Open camera controls. Choose Find cameras to list devices, then Start preview to use the camera.");
                    } else {
                        ui.heading("Speed test");
                        ui.label("Check for a local speed test tool. Running a test requires a separate action and uses internet bandwidth.");
                    }
                    if self.app.demo {
                        ui.weak("Demo uses simulated data only.");
                    }
                    ui.horizontal(|ui| {
                        cancel |= ui.button("Cancel").clicked();
                        start = ui.button("Start").clicked();
                    });
                });
            });
            if cancel {
                self.native.landing = None;
                ctx.request_repaint();
            } else if start {
                self.activate_landing(ctx);
            }
            return true;
        }
        if let Some((op, title, path)) = self.native.lifecycle.take() {
            let mut cancel = escape || self.app.demo;
            let mut run = false;
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading(format!("{} {}?", op.title(), title));
                ui.label(&path);
                if op == native::application::Operation::ForceQuit {
                    ui.colored_label(egui::Color32::LIGHT_RED, "Unsaved work may be lost.");
                }
                ui.horizontal(|ui| {
                    cancel |= ui.button("Cancel").clicked();
                    run = ui
                        .button(op.title())
                        .clicked_by(egui::PointerButton::Primary);
                });
            });
            if !cancel {
                if run && self.native.task.is_none() {
                    let (tx, rx) = mpsc::sync_channel(1);
                    self.native.task = Some(rx);
                    self.native.copy = false;
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(native::application::apply(&path, op));
                        ctx.request_repaint();
                    });
                } else {
                    self.native.lifecycle = Some((op, title, path));
                }
            }
            return true;
        }
        if let Some(camera) = &mut self.native.camera {
            if camera.show(ctx, &self.app.home, escape) {
                self.native.camera = None;
                ctx.request_repaint();
            }
            return true;
        }
        if let Some(devices) = &mut self.native.devices {
            let before = devices.key;
            let close = devices.show(ctx, escape, self.app.profile.pins());
            if before != devices.key {
                // Bluetooth entered from the Audio panel.
                self.native.demo_snapshots.restore(devices);
            }
            self.native.demo_snapshots.remember(devices);
            if devices.sync_catalog(&mut self.app) {
                // Discard a pre-panel discovery that may still hold older defaults.
                self.native.discovery = discovery::Discovery::default();
                let previous = self.rows.get(self.selected).map(|row| row.key.clone());
                self.refresh();
                if let Some(index) = self
                    .rows
                    .iter()
                    .position(|r| Some(&r.key) == previous.as_ref())
                {
                    self.selected = index;
                }
                ctx.request_repaint();
            }
            if close {
                self.native.devices = None;
            }
            return true;
        }
        if let Some(review) = &mut self.native.review {
            match review.show(ctx, escape) {
                uninstall::Event::Waiting => {}
                uninstall::Event::Back => {
                    self.native.review = None;
                    self.actions = false;
                }
                uninstall::Event::Done(report) => {
                    self.native.review = None;
                    self.actions = false;
                    self.notice = report.message;
                    if report.app_removed {
                        self.app = silex::Launcher::new(self.app.home.clone(), self.app.demo);
                        self.query.clear();
                        self.refresh();
                    }
                }
            }
            return true;
        }
        if let Some(rx) = &self.native.task {
            let result = match rx.try_recv() {
                Ok(v) => Some(v),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("System action interrupted".into()))
                }
                _ => None,
            };
            if let Some(outcome) = result {
                self.notice = match outcome {
                    Ok(text) if self.native.copy => {
                        ctx.copy_text(text);
                        "Copied".into()
                    }
                    Ok(text) | Err(text) => text,
                };
                self.native.task = None;
            }
        }
        let Some(key) = self.native.pending else {
            return false;
        };
        if key == "check-updates" {
            match updates::show(ctx, &self.app, escape) {
                updates::Event::Wait => return true,
                updates::Event::Back => self.native.pending = None,
                updates::Event::OpenReleases => {
                    self.native.pending = None;
                    self.start_native(key, ctx, true);
                }
            }
            ctx.request_repaint();
            return true;
        }
        let title = native::COMMANDS.iter().find(|(k, _)| *k == key).unwrap().1;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(80.);
                ui.heading(format!("{title}?"));
                if let Some(c) = &self.native.download {
                    ui.strong(c.name());
                }
                ui.label(match key {
                    "dismiss-notifications" => "Dismiss visible notifications and notification groups in Notification Center.",
                    "restart-frontmost" => "Restart the app you summoned from. Save your work first. Documents and launch arguments will not be restored.",
                    "quit-all-apps" => "Request that open apps quit. Save all work first. Apps may prompt or refuse.",
                    "quit-all-other-apps" => "Keep the app you summoned from open. Other apps may prompt or refuse. Save all work first.",
                    "empty-trash" => "All items in the trash will be permanently removed.",
                    "latest-open" => "Open the most recent download using its default application.",
                    "eject-all" => {
                        "Eligible external volumes will be ejected. Finish any file transfers first."
                    }
                    _ => "This may interrupt your session. Save all open work first.",
                });
                ui.add_space(22.);
                if ui.button("Cancel").clicked() || escape {
                    self.native.pending = None;
                    self.native.exempt=None;
                    self.native.download = None;
                } else if ui.button(format!("Confirm {title}")).clicked() {
                    self.native.pending = None;
                    self.start_native(key, ctx, true);
                }
            });
        });
        true
    }
}
#[test]
fn confirmation_never_runs_on_enter_or_in_demo() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.start_native("empty-trash", &ctx, true);
    assert!(panel.native.task.is_none());
    panel.app.demo = false;
    panel.start_native("empty-trash", &ctx, false);
    assert_eq!(panel.native.pending, Some("empty-trash"));
    let _ = ctx.run(Default::default(), |ctx| {
        panel.poll_native(ctx, true);
    });
    assert!(panel.native.pending.is_none() && panel.native.task.is_none());
}

#[cfg(all(test, feature = "hotkeys"))]
#[test]
fn summon_uses_visible_panel_and_keeps_device_reviews_guarded() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.app.set_mode("shell").unwrap();
    panel.shell.select("app-icon");
    assert_eq!(panel.summon_mode(), "app-icon");
    panel.shell.select("dock-icon");
    assert_eq!(panel.summon_mode(), "shell");
    panel.app.set_mode("plugin").unwrap();
    assert_eq!(panel.summon_mode(), "plugin");
    panel.app.options.insert("_speed_demo".into(), true.into());
    assert_eq!(panel.summon_mode(), "speedtest");
    for key in ["audio", "bluetooth", "camera"] {
        panel.start_native(key, &ctx, false);
        assert_eq!(panel.summon_mode(), key);
        assert!(panel.native.busy());
        assert_eq!(panel.native.guards_blur(), key == "camera");
        panel.native.reset_review_on_summon();
        assert_eq!(panel.summon_mode(), "speedtest");
    }
    panel.native.pending = Some("empty-trash");
    assert!(panel.native.guards_blur());
    assert_eq!(panel.summon_mode(), "root");
}

#[test]
fn link_opens_only_the_requested_device_list_and_back_clears_the_filter_first() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    for key in ["audio", "bluetooth"] {
        panel.open_device_navigation(key, "AirPods".into(), &ctx);
        assert_eq!(panel.native.overlay(), Some(key));
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.poll_native(ctx, true));
            assert_eq!(panel.native.overlay(), Some(key));
            assert!(panel.poll_native(ctx, true));
        });
        assert_eq!(panel.native.overlay(), None);
    }
    panel.open_device_navigation("bluetooth", String::new(), &ctx);
    panel.native.clear_device_navigation();
    panel.open_device_navigation("camera", "start".into(), &ctx);
    assert!(!panel.native.busy());
}

#[test]
fn landing_needs_explicit_start_and_cancel_discards_the_request() {
    let ctx = egui::Context::default();
    for key in ["camera", "speedtest"] {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.open_device_navigation(key, String::new(), &ctx);
        for escape in [false, true] {
            let _ = ctx.run(Default::default(), |ctx| {
                assert!(panel.poll_native(ctx, escape));
            });
            assert!(panel.native.camera.is_none() && panel.native.task.is_none());
            assert_eq!(panel.app.mode, "root");
            assert!(!panel.app.options.contains_key("_speed_demo"));
            assert_eq!(panel.native.landing, (!escape).then_some(key));
        }
        panel.activate_landing(&ctx);
        assert!(!panel.native.busy());
        assert_eq!(panel.app.mode, "root");
        panel.open_device_navigation(key, String::new(), &ctx);
        panel.activate_landing(&ctx);
        assert!(panel.native.landing.is_none());
        assert_eq!(panel.native.camera.is_some(), key == "camera");
        assert_eq!(panel.app.mode == "plugin", key == "speedtest");
        assert_eq!(
            panel.app.options.contains_key("_speed_demo"),
            key == "speedtest"
        );
        assert!(panel.native.task.is_none());
    }
}

#[test]
fn demo_never_queries_devices_or_scans_an_application() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    for key in ["audio", "bluetooth"] {
        panel.start_native(key, &ctx, false);
        assert!(panel.native.devices.is_some());
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.poll_native(ctx, false));
            assert!(panel.poll_native(ctx, true));
        });
        assert!(panel.native.devices.is_none());
        assert!(panel.native.task.is_none());
    }
    let row = silex::Row {
        kind: "app",
        title: "Example".into(),
        key: "app:example".into(),
        detail: String::new(),
        action: silex::Action::Open("/Applications/Example.app".into()),
    };
    panel.native.review_uninstall(&row, true);
    assert!(matches!(
        panel.native.review,
        Some(uninstall::Review::Failed(_))
    ));
    let _ = ctx.run(Default::default(), |ctx| {
        assert!(panel.poll_native(ctx, true));
    });
    assert!(panel.native.review.is_none());
}

#[cfg(feature = "hotkeys")]
#[test]
fn resummon_disarms_pending_confirmation() {
    let mut state = NativeUi {
        pending: Some("empty-trash"),
        ..Default::default()
    };
    assert!(state.busy());
    state.reset_review_on_summon();
    assert!(!state.busy());
    let (_tx, rx) = mpsc::channel();
    state.review = Some(uninstall::Review::Working(rx));
    state.reset_review_on_summon();
    assert!(state.busy());
}

#[test]
fn selected_application_review_cannot_run_in_demo_or_via_enter() {
    use native::application::Operation;
    let ctx = egui::Context::default();
    let mut p = Panel::new(silex::Launcher::new(Default::default(), true));
    p.selected = p.rows.iter().position(|r| r.kind == "app").unwrap();
    for op in [
        Operation::Hide,
        Operation::Quit,
        Operation::Restart,
        Operation::ForceQuit,
    ] {
        p.review_app_action(op);
        assert!(p.native.lifecycle.is_none());
    }
    p.app.demo = false;
    p.review_app_action(Operation::ForceQuit);
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| assert!(p.poll_native(ctx, false)));
    assert!(p.native.task.is_none());
    assert!(p.native.lifecycle.is_some());
    let _ = ctx.run(Default::default(), |ctx| assert!(p.poll_native(ctx, true)));
    assert!(p.native.lifecycle.is_none());
    assert!(p.native.task.is_none());
}

#[test]
fn demo_blocks_bulk_quit_and_restart_even_after_confirmation() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    for key in ["quit-all-apps", "quit-all-other-apps", "restart-frontmost"] {
        for confirmed in [false, true] {
            panel.start_native(key, &ctx, confirmed);
            assert!(panel.native.pending.is_none());
            assert!(panel.native.task.is_none());
        }
    }
}

#[test]
fn origin_review_requires_the_same_action_pid_and_generation() {
    let review = OriginReview {
        action: "restart-frontmost",
        origin: (12, 37),
        started: std::time::UNIX_EPOCH,
    };
    assert!(review.matches("restart-frontmost", (12, 37)));
    assert!(!review.matches("quit-all-other-apps", (12, 37)));
    assert!(!review.matches("restart-frontmost", (13, 37)));
    assert!(!review.matches("restart-frontmost", (12, 38)));
}

#[cfg(all(test, not(feature = "hotkeys")))]
#[test]
fn missing_summon_never_falls_back_to_quitting_every_app() {
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.app.demo = false;
    for confirmed in [false, true] {
        panel.start_native("quit-all-other-apps", &egui::Context::default(), confirmed);
        assert!(
            panel.native.exempt.is_none()
                && panel.native.task.is_none()
                && panel.native.pending.is_none()
        );
    }
}
