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
            let result = self.session.execute(&mut panel.app, &args);
            if result.is_ok() {
                if before != panel.app.mode {
                    panel.query.clear();
                }
                if before != panel.app.mode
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
                if matches!(args[0].as_str(), "show" | "hide" | "toggle")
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
            }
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
