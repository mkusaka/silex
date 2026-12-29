//! Native saves require a separate user gesture after reviewing the exact destination.
use eframe::egui;
use silex::{
    Launcher,
    agenda::{
        Draft,
        appointment::{Review, destination},
    },
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub(super) struct Save {
    calendar: String,
    review: Option<Review>,
    pending: Option<Receiver<Result<(), String>>>,
    outcome: Option<String>,
}

impl Save {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn edited(&mut self) {
        self.review = None;
        self.outcome = None;
    }

    pub(super) fn blocks_local(&self) -> bool {
        self.busy() || self.review.is_some() || self.outcome.is_some()
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        self.outcome = Some(match rx.try_recv() {
            Ok(Ok(())) => {
                "Appointment saved. Read the system calendar again to update Schedule.".into()
            }
            Ok(Err(error)) => error,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                "Save interrupted. Check your calendar before trying again.".into()
            }
        });
        self.pending = None;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &Launcher,
        event: &Draft,
        location: &str,
    ) {
        if app.demo || app.mode != "create-event" {
            return;
        }
        let Some(label) = destination() else { return };
        self.poll();
        ui.separator();
        if self.busy() {
            ui.spinner();
            ui.label("Saving one appointment… Closing this view will not cancel the request.");
            return;
        }
        if let Some(message) = &self.outcome {
            ui.label(message);
            return;
        }
        ui.label(format!("Save directly to {label}"));
        if cfg!(target_os = "macos")
            && ui
                .add(
                    egui::TextEdit::singleline(&mut self.calendar)
                        .char_limit(256)
                        .hint_text("Exact writable calendar name"),
                )
                .changed()
        {
            self.review = None;
        }
        let candidate = match Review::prepare(app, event, location, &self.calendar) {
            Ok(plan) => plan,
            Err(error) => {
                self.review = None;
                ui.weak(error);
                return;
            }
        };
        if let Some(plan) = self.review.as_ref() {
            if !plan.matches(&candidate) {
                self.review = None;
                ui.weak("Details changed. Review the appointment again.");
                return;
            }
            let target = if cfg!(target_os = "macos") {
                self.calendar.trim()
            } else {
                label
            };
            ui.strong(format!("Create one appointment in {target}?"));
            ui.label(&event.title);
            ui.label(format!("{} – {} · local time", event.start, event.end));
            if !location.is_empty() {
                ui.label(location);
            }
            ui.weak(
                "The account may sync this appointment. No attendees or invitations will be added.",
            );
            if ui.button("Cancel").clicked() {
                self.review = None;
                return;
            }
            let button = ui.button("Confirm calendar save");
            if button.clicked_by(egui::PointerButton::Primary)
                && button.interact_pointer_pos().is_some()
                && let Some(review) = self.review.take()
            {
                let (tx, rx) = mpsc::sync_channel(1);
                self.pending = Some(rx);
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(review.confirm());
                    ctx.request_repaint();
                });
            }
        } else if ui.button("Review calendar save…").clicked() {
            self.review = Some(candidate);
        }
    }
}

#[test]
fn pending_saves_disable_local_copy_and_interruption_disarms_retries() {
    let (tx, rx) = mpsc::channel();
    let mut save = Save {
        pending: Some(rx),
        ..Default::default()
    };
    save.poll();
    assert!(save.busy() && save.blocks_local());
    drop(tx);
    save.poll();
    assert!(!save.busy() && save.blocks_local());
    assert!(save.outcome.as_ref().unwrap().contains("interrupted"));
    save.edited();
    assert!(!save.blocks_local());
}
