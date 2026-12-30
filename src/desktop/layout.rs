//! Wait for a deliberate focus transfer before acting on the front window.
use super::{Panel, egui};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

pub(super) struct Pending {
    pub command: String,
    pub deadline: Instant,
}
impl Pending {
    fn decision(&self, now: Instant, focused: bool, cancel: bool) -> Option<bool> {
        if cancel || now > self.deadline + Duration::from_secs(1) {
            Some(false)
        } else if now >= self.deadline {
            Some(!focused)
        } else {
            None
        }
    }
}
/// Only one placement worker can own the handoff. Once a native request
/// has begun, a second click or Escape cannot retract or replace it.
pub(super) struct Job(Receiver<String>);

impl Job {
    fn start(
        ctx: &egui::Context,
        pending: Pending,
        gap: u64,
        run: impl FnOnce(&[String]) -> Result<String, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("silex-window-placement".into())
            .spawn(move || {
                let focused = ctx.input(|i| i.focused);
                let message = if pending.decision(Instant::now(), focused, false) == Some(true) {
                    run(&[pending.command, "--gap".into(), gap.to_string()])
                        .map_or_else(|e| e, |_| "Layout requested".into())
                } else {
                    "Layout cancelled".into()
                };
                let _ = tx.send(message);
                ctx.request_repaint();
            })
            .map_err(|_| "Could not start window worker.")?;
        Ok(Self(rx))
    }
    fn poll(&self) -> Option<String> {
        match self.0.try_recv() {
            Ok(text) => Some(text),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some("Window request interrupted.".into()),
        }
    }
}

impl Panel {
    pub(super) fn layout_tick(&mut self, ctx: &egui::Context, esc: bool) -> bool {
        if let Some(job) = &self.layout_job {
            if let Some(message) = job.poll() {
                self.notice = message;
                self.layout_job = None;
                return false;
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(96.);
                    ui.spinner();
                    ui.label("Waiting for the window manager…");
                });
            });
            ctx.request_repaint_after(Duration::from_millis(100));
            return true;
        }
        let Some(pending) = self.layout.as_ref() else {
            return false;
        };
        let now = Instant::now();
        let focused = ctx.input(|i| i.focused);
        match pending.decision(now, focused, esc) {
            Some(apply) => {
                let pending = self.layout.take().unwrap();
                if apply && !self.app.demo && pending.command == "hide-others" {
                    self.start_native("hide-others", ctx, true);
                    return true;
                }
                if apply && !self.app.demo && pending.command == "restart-frontmost" {
                    self.start_native("restart-frontmost", ctx, true);
                    return true;
                }
                self.notice = if apply && !self.app.demo {
                    let gap = self
                        .app
                        .options
                        .get("window_gaps")
                        .and_then(|v| v.as_u64())
                        .unwrap_or_default();
                    match Job::start(ctx, pending, gap, silex::windows::cli) {
                        Ok(job) => {
                            self.layout_job = Some(job);
                            "Requesting layout…".into()
                        }
                        Err(e) => e,
                    }
                } else {
                    "Layout cancelled".into()
                };
                ctx.request_repaint();
            }
            None => {
                let mut cancel = false;
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(88.);
                        ui.heading("Switch to the window to arrange");
                        ui.add_space(12.);
                        ui.label(format!(
                            "Apply {} to the foreground window in {:.1} s",
                            pending.command,
                            (pending.deadline - now).as_secs_f32()
                        ));
                        ui.label("Keep Silex focused to cancel.");
                        ui.add_space(16.);
                        cancel = ui.button("Cancel (Esc)").clicked();
                    });
                });
                if cancel {
                    self.layout = None;
                }
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        true
    }
}

#[test]
fn never_move_launcher_or_apply_stale_request() {
    let now = Instant::now();
    let p = Pending {
        command: "left-half".into(),
        deadline: now + Duration::from_secs(3),
    };
    assert_eq!(p.decision(now, false, false), None);
    assert_eq!(p.decision(p.deadline, true, false), Some(false));
    assert_eq!(p.decision(p.deadline, false, true), Some(false));
    assert_eq!(p.decision(p.deadline, false, false), Some(true));
    assert_eq!(
        p.decision(p.deadline + Duration::from_secs(3), false, false),
        Some(false)
    );
}

#[test]
fn worker_rechecks_focus_and_deadline_before_one_dispatch() {
    let ctx = egui::Context::default();
    let pending = |deadline| Pending {
        deadline,
        command: "left-half".into(),
    };
    let fail = |_: &[String]| -> Result<String, String> { panic!("unexpected dispatch") };
    let frame = |focused| {
        let _ = ctx.run(
            egui::RawInput {
                focused,
                ..Default::default()
            },
            |_| {},
        );
    };
    let wait = |job: Job| job.0.recv_timeout(Duration::from_secs(5)).unwrap();
    frame(true);
    assert_eq!(
        wait(Job::start(&ctx, pending(Instant::now()), 8, fail).unwrap()),
        "Layout cancelled"
    );
    frame(false);
    assert_eq!(
        wait(
            Job::start(
                &ctx,
                pending(Instant::now() - Duration::from_secs(3)),
                8,
                fail
            )
            .unwrap()
        ),
        "Layout cancelled"
    );
    let (tx, rx) = mpsc::channel();
    let job = Job::start(&ctx, pending(Instant::now()), 8, move |args| {
        assert_eq!(args, ["left-half", "--gap", "8"]);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        Err("Mock placement declined".into())
    })
    .unwrap();
    assert!(job.poll().is_none());
    tx.send(()).unwrap();
    assert_eq!(wait(job), "Mock placement declined");
    let (tx, rx) = mpsc::channel();
    drop(tx);
    assert_eq!(
        Job(rx).poll().as_deref(),
        Some("Window request interrupted.")
    );
}
