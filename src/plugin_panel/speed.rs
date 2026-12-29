use eframe::egui;
use silex::{
    extensions::speedtest::{Metrics, Tool},
    services::Cancel,
};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

enum Report {
    Live(Metrics),
    Done(Result<Metrics, String>),
}
#[derive(Default)]
pub(super) struct Speed {
    pending: Option<Receiver<Report>>,
    readings: Metrics,
    stop: Cancel,
    start: Option<Instant>,
    elapsed: u64,
    note: String,
}
impl Drop for Speed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}
impl Speed {
    fn begin(&mut self, tool: Tool) {
        *self = Self::default();
        self.start = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let result = tool.run(&stop, |m| {
                let _ = tx.send(Report::Live(m));
            });
            let _ = tx.send(Report::Done(result));
        });
    }
    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        self.elapsed = self.start.map_or(0, |t| t.elapsed().as_secs());
        loop {
            match rx.try_recv() {
                Ok(Report::Live(v)) => self.readings = v,
                Ok(Report::Done(result)) => {
                    self.readings = match result {
                        Ok(v) => v,
                        Err(e) => {
                            self.note = e;
                            Metrics::default()
                        }
                    };
                    break;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.note = "Worker stopped.".into();
                    self.readings = Metrics::default();
                    break;
                }
            }
        }
        self.pending = None;
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, tool: &Tool) {
        self.poll();
        let active = self.pending.is_some();
        let ready = !active && self.readings != Metrics::default();
        ui.heading("Speedtest");
        ui.weak(format!(
            "{} · Uses internet bandwidth. Review the provider’s terms before running.",
            tool.label()
        ));
        if active {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Measuring · {} s", self.elapsed));
                if ui.button("Cancel").clicked() {
                    self.stop.store(true, Ordering::Relaxed)
                }
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else {
            let rerun = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R));
            if ui
                .button(if self.start.is_some() {
                    "Run again"
                } else {
                    "Run speed test"
                })
                .clicked()
                || rerun
            {
                self.begin(tool.clone());
                ui.ctx().request_repaint();
                return;
            }
        }
        if !self.note.is_empty() {
            ui.label(&self.note);
        }
        ui.add_space(10.);
        let labels = self.readings.labels();
        cards(ui, self.readings);
        if ready {
            let status = if labels.iter().all(|(_, v)| v.is_some()) {
                "Complete"
            } else {
                "Partial result"
            };
            ui.label(format!("{status} · {} s", self.elapsed));
            if ui.button("Copy results").clicked()
                || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C))
            {
                ui.ctx().copy_text(self.readings.summary());
                self.note = "Results copied".into()
            }
        }
    }
}

pub(super) fn cards(ui: &mut egui::Ui, metrics: Metrics) {
    let labels = metrics.labels();
    ui.columns(3, |cols| {
        for ((label, value), ui) in labels.iter().zip(cols) {
            ui.group(|ui| {
                ui.weak(*label);
                ui.heading(value.as_deref().unwrap_or("—"));
            });
        }
    });
}
