//! A single event-loop owner serializes control messages and keyboard input.
use super::{Panel, ViewportCommand, egui};
use serde_json::Value;
use silex::{automation::Session, control};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};
type Reply = Result<Value, String>;
struct Request(Vec<String>, SyncSender<Reply>);
pub(super) enum Transport {
    Stdio,
    #[cfg(any(unix, windows))]
    Socket(control::socket::Server),
}
pub(super) struct Bridge {
    queue: Receiver<Request>,
    session: Session,
    expires: Option<Instant>,
}
impl Bridge {
    pub(super) fn start(ctx: &egui::Context, transport: Transport, visible: bool) -> Self {
        let socket_policy = (!matches!(transport, Transport::Stdio)).then_some(false);
        let (tx, queue) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let submit = |args: &[String]| -> Reply {
                let Some(cmd) = args.first() else {
                    return Err("missing command".into());
                };
                if cmd == "show" {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                }
                let (reply, rx) = mpsc::sync_channel(1);
                tx.send(Request(args.to_owned(), reply))
                    .map_err(|_| "launcher closed")?;
                ctx.request_repaint();
                rx.recv().map_err(|_| "launcher closed")?
            };
            match transport {
                Transport::Stdio => {
                    let _ = control::stdio(submit);
                }
                #[cfg(any(unix, windows))]
                Transport::Socket(server) => {
                    let _ = server.run(submit);
                }
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            ctx.request_repaint();
        });
        Self {
            queue,
            session: Session {
                visible,
                socket_policy,
                ..crate::control_session()
            },
            expires: None,
        }
    }
    pub(super) fn poll(&mut self, ctx: &egui::Context, panel: &mut Panel) {
        if self.expires.is_some_and(|t| t <= Instant::now()) {
            self.expires = None;
            panel.notice.clear()
        }
        if let Ok(Request(args, reply)) = self.queue.try_recv() {
            if let Some(visible) = crate::hotkeys::visibility(ctx) {
                self.session.visible = visible;
            }
            let before = panel.app.mode.clone();
            let result = self.session.execute_with_navigation(&mut panel.app, &args);
            let result = result.map(|(value, navigation)| {
                if navigation.is_some() || before != panel.app.mode {
                    panel.clear_script_preview();
                    panel.query.clear();
                }
                let opened = navigation.is_some();
                if let Some(query) = navigation {
                    // Two links can reuse the same search field ID. Discard
                    // a late IME commit belonging to the previous draft.
                    crate::hotkeys::cancel_composition(ctx);
                    panel.apply_navigation_query(query);
                    if panel.app.mode == "settings" {
                        panel.preferences.redirect_settings(&mut panel.app);
                    }
                } else if before != panel.app.mode
                    || matches!(
                        args[0].as_str(),
                        "run"
                            | "config.set-json"
                            | "config.reset"
                            | "import"
                            | "quicklinks.save_tab"
                            | "quicklinks.add"
                            | "quicklinks.remove"
                            | "snippets.add"
                            | "snippets.remove"
                    )
                {
                    panel.refresh();
                }
                if args[0] == "dev.set"
                    && let Some(scene) = silex::dev_session::Scene::current(&panel.app)
                {
                    panel.restore_view(&scene.view);
                    panel.preview_script(&scene);
                    panel.actions = scene.actions;
                    if let Some(index) = scene.inspect {
                        panel.open_inspection(index);
                    }
                    if let Some((x, y)) = scene.view.origin {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
                            x as f32 / 100.,
                            y as f32 / 100.,
                        )));
                    }
                    let width = ctx.input(|i| i.content_rect().width());
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(
                        width,
                        scene.view.height as f32,
                    )));
                }
                if opened
                    || matches!(args[0].as_str(), "show" | "hide" | "toggle")
                    || args.last().is_some_and(|v| v == "true")
                        && matches!(args[0].as_str(), "mode" | "run" | "toast")
                {
                    crate::hotkeys::set_visible(ctx, self.session.visible);
                }
                if let Some(text) = self.session.toast.take() {
                    panel.notice = text;
                    let ttl = Duration::from_secs(3);
                    self.expires = Some(Instant::now() + ttl);
                    ctx.request_repaint_after(ttl);
                }
                value
            });
            let _ = reply.send(result);
        }
    }
}
#[test]
fn ui_queue_mutates_the_rendered_panel() {
    let (tx, queue) = mpsc::sync_channel(1);
    let mut b = Bridge {
        queue,
        session: Default::default(),
        expires: None,
    };
    let mut p = Panel::new(silex::Launcher::new(Default::default(), true));
    let ctx = egui::Context::default();
    for args in [
        vec!["show"],
        vec!["mode", "emoji"],
        vec!["toast", "Hi"],
        vec!["hide"],
    ] {
        let (sender, rx) = mpsc::sync_channel(1);
        tx.send(Request(
            args.into_iter().map(String::from).collect(),
            sender,
        ))
        .unwrap();
        b.poll(&ctx, &mut p);
        assert!(rx.recv().unwrap().is_ok());
    }
    assert_eq!(p.app.mode, "emoji");
    assert_eq!(p.notice, "Hi");
    assert!(!b.session.visible);
    crate::hotkeys::set_visible(&ctx, true);
    let (sender, rx) = mpsc::sync_channel(1);
    tx.send(Request(vec!["status".into()], sender)).unwrap();
    b.poll(&ctx, &mut p);
    assert_eq!(rx.recv().unwrap().unwrap()["visible"], true);
}

#[test]
fn demo_scene_drives_the_panel_and_clears_when_leaving() {
    let (tx, queue) = mpsc::sync_channel(1);
    let mut bridge = Bridge {
        queue,
        session: Session {
            socket_policy: Some(false),
            ..Default::default()
        },
        expires: None,
    };
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    let ctx = egui::Context::default();
    let mut send = |args: Vec<String>, panel: &mut Panel| {
        let (reply, rx) = mpsc::sync_channel(1);
        tx.send(Request(args, reply)).unwrap();
        bridge.poll(&ctx, panel);
        rx.recv().unwrap().unwrap()
    };
    let data = send(
        vec![
            "dev.set".into(),
            r#"{"mode":"emoji","query":"rocket","actions_open":true}"#.into(),
        ],
        &mut panel,
    );
    assert_eq!(data["query"], "rocket");
    assert_eq!(panel.query, "rocket");
    assert!(panel.actions);
    assert!(panel.rows.iter().any(|row| row.title.contains("Rocket")));
    send(vec!["mode".into(), "root".into()], &mut panel);
    assert!(silex::dev_session::Scene::current(&panel.app).is_none());
    assert!(panel.query.is_empty());
}

#[test]
fn navigation_reveals_and_refilters_the_live_panel_without_dispatching_a_result() {
    let (tx, queue) = mpsc::sync_channel(1);
    let mut bridge = Bridge {
        queue,
        session: Session::default(),
        expires: None,
    };
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    let ctx = egui::Context::default();
    let mut send = |url: &str, panel: &mut Panel| {
        let (reply, rx) = mpsc::sync_channel(1);
        tx.send(Request(vec!["open_url".into(), url.into()], reply))
            .unwrap();
        bridge.poll(&ctx, panel);
        rx.recv().unwrap()
    };
    crate::hotkeys::set_visible(&ctx, false);
    panel.shell.select("dock-icon");
    assert!(!panel.shell.showing_icon_picker());
    send("silex://command/app_icon", &mut panel).unwrap();
    assert!(panel.shell.showing_icon_picker());
    crate::hotkeys::set_visible(&ctx, false);
    assert!(send("silex://command/restart", &mut panel).is_err());
    assert_eq!(crate::hotkeys::visibility(&ctx), Some(false));
    panel.actions = true;
    let receipt = send("silex://search?q=2+2", &mut panel).unwrap();
    assert_eq!(
        receipt,
        serde_json::json!({"outcome":"opened","mode":"root","visible":true})
    );
    assert_eq!(crate::hotkeys::visibility(&ctx), Some(true));
    assert_eq!(panel.query, "2+2");
    assert!(panel.local_results_only);
    panel.refresh();
    assert!(panel.local_results_only);
    assert!(!panel.actions);
    send("silex://search?q=Calculator", &mut panel).unwrap();
    assert_eq!(panel.app.mode, "root");
    assert_eq!(panel.query, "Calculator");
    assert!(panel.local_results_only);
    for _ in 0..2 {
        let _ = ctx.run(Default::default(), |c| panel.draw(c));
        assert!(panel.local_results_only);
    }
    let input = egui::RawInput {
        events: vec![egui::Event::Text("s".into())],
        ..Default::default()
    };
    let _ = ctx.run(input, |c| panel.draw(c));
    assert_ne!(panel.query, "Calculator");
    assert!(!panel.local_results_only);
    send("silex://mode/settings?tab=appearance", &mut panel).unwrap();
    assert_eq!(panel.app.mode, "settings");
    assert!(!panel.local_results_only);
    assert!(panel.query.is_empty());
    assert!(!panel.app.options.contains_key("_settings_tab"));
}
