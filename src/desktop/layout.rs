//! Wait for a deliberate focus transfer before acting on the front window.
use super::{Panel, egui};
use std::time::{Duration, Instant};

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
impl Panel {
    pub(super) fn layout_tick(&mut self, ctx: &egui::Context, esc: bool) -> bool {
        let Some(pending) = self.layout.as_ref() else {
            return false;
        };
        let now = Instant::now();
        let focused = ctx.input(|i| i.focused);
        match pending.decision(now, focused, esc) {
            Some(apply) => {
                let pending = self.layout.take().unwrap();
                if apply && pending.command == "hide-others" {
                    self.start_native("hide-others", ctx, true);
                    return true;
                }
                if apply && pending.command == "restart-frontmost" {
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
                    match silex::windows::cli(&[pending.command, "--gap".into(), gap.to_string()]) {
                        Ok(_) => "Layout requested".into(),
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
