//! Non-blocking local tools. Each view owns at most one in-flight request.
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

const MINT: Color32 = Color32::from_rgb(155, 220, 204);
const BLUE: Color32 = Color32::from_rgb(148, 185, 255);
const AMBER: Color32 = Color32::from_rgb(242, 195, 124);
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Job {
    pending: Option<Receiver<Result<Value, String>>>,
    data: Option<Value>,
    error: Option<String>,
}
impl Job {
    fn launch(&mut self, ctx: &egui::Context, args: Vec<String>) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        self.error = None;
        match std::thread::Builder::new()
            .name("silex-inspector".to_owned())
            .spawn(move || {
                let result = silex::system::snapshot(&args);
                let _ = tx.send(result);
                ctx.request_repaint()
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The background task stopped.".into()),
            Ok(v) => v,
        };
        self.pending = None;
        match result {
            Ok(data) => {
                self.data = Some(data);
                true
            }
            Err(message) => {
                self.error = Some(message);
                false
            }
        }
    }
}

fn bytes(n: u64) -> String {
    let mut value = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024. {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.;
    }
    format!("{n} B")
}
fn size(value: &Value) -> String {
    value.as_u64().map_or_else(|| "—".into(), bytes)
}
fn rate(value: &Value) -> String {
    value
        .as_u64()
        .map_or_else(|| "—".into(), |v| format!("{}/s", bytes(v)))
}

#[derive(Default)]
pub struct Inspector {
    monitor: Job,
    storage: Job,
    last_sample: Option<Instant>,
    paused: bool,
    filter: String,
    history: VecDeque<[Option<f32>; 2]>,
    path: String,
    scanned: String,
}
impl Inspector {
    pub fn show(&mut self, ui: &mut egui::Ui, mode: &str) {
        match mode {
            "monitor" => self.monitor(ui),
            "storage" => self.storage(ui),
            _ => {}
        }
    }
    fn remember(&mut self) {
        if let Some(data) = &self.monitor.data {
            let cpu = data["cpu_percent"].as_f64().map(|n| (n / 100.) as f32);
            let mem = data["memory_used_bytes"]
                .as_f64()
                .zip(data["memory_total_bytes"].as_f64())
                .filter(|(_, total)| *total > 0.)
                .map(|(used, total)| (used / total) as f32);
            if self.history.len() == 60 {
                self.history.pop_front();
            }
            self.history.push_back([cpu, mem])
        }
    }
    fn monitor(&mut self, ui: &mut egui::Ui) {
        if !self.paused
            && self
                .last_sample
                .is_some_and(|t| t.elapsed() > Duration::from_secs(5))
        {
            self.history.clear();
            self.last_sample = None;
        }
        if self.monitor.poll() {
            self.remember()
        }
        ui.horizontal(|ui| {
            ui.heading("System Monitor");
            if ui
                .small_button(if self.paused { "Resume" } else { "Pause" })
                .clicked()
            {
                self.paused = !self.paused;
                if !self.paused {
                    self.last_sample = None
                }
            }
            if self.monitor.pending.is_some() {
                ui.spinner();
            }
        });
        if !self.paused {
            let delay = self
                .last_sample
                .map_or(Duration::ZERO, |t| INTERVAL.saturating_sub(t.elapsed()));
            if delay.is_zero() && self.monitor.pending.is_none() {
                self.last_sample = Some(Instant::now());
                self.monitor.launch(ui.ctx(), vec!["monitor".into()]);
            }
            ui.ctx()
                .request_repaint_after(if delay.is_zero() { INTERVAL } else { delay });
        }
        if let Some(e) = &self.monitor.error {
            ui.colored_label(AMBER, e);
        }
        let Some(data) = &self.monitor.data else {
            return;
        };
        let cpu = data["cpu_percent"]
            .as_f64()
            .map_or_else(|| "—".into(), |v| format!("{v:.1}%"));
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MINT, format!("CPU  {cpu}"));
            ui.colored_label(
                BLUE,
                format!(
                    "Memory  {} / {}",
                    size(&data["memory_used_bytes"]),
                    size(&data["memory_total_bytes"])
                ),
            );
            if data.get("rx_bytes_per_sec").is_some() {
                ui.weak(format!(
                    "↓ {}   ↑ {}",
                    rate(&data["rx_bytes_per_sec"]),
                    rate(&data["tx_bytes_per_sec"])
                ));
            }
        });
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 72.), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 5., Color32::from_rgb(16, 20, 26));
        let bounds = rect.shrink(5.);
        for (j, color) in [MINT, BLUE].into_iter().enumerate() {
            let mut prev = None;
            for (n, point) in self.history.iter().enumerate() {
                let Some(v) = point[j] else {
                    prev = None;
                    continue;
                };
                let x = bounds.right() - (self.history.len() - 1 - n) as f32 * bounds.width() / 59.;
                let pos = egui::pos2(x, bounds.bottom() - v.clamp(0., 1.) * bounds.height());
                if let Some(last) = prev {
                    painter.line_segment([last, pos], egui::Stroke::new(1.6_f32, color));
                }
                prev = Some(pos);
            }
            if let Some(pos) = prev {
                painter.circle_filled(pos, 2.5, color);
            }
        }
        ui.add_space(4.);
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter processes by name or PID")
                .desired_width(f32::INFINITY),
        );
        let needle = self.filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("processes")
            .show(ui, |ui| {
                egui::Grid::new("process-table")
                    .striped(true)
                    .spacing([18., 6.])
                    .show(ui, |ui| {
                        for label in ["PID", "Resident memory", "Process"] {
                            ui.weak(label);
                        }
                        ui.end_row();
                        for process in data["processes"].as_array().into_iter().flatten() {
                            let pid = process["pid"].as_u64().unwrap_or_default().to_string();
                            let name = process["name"].as_str().unwrap_or("Unknown");
                            if !needle.is_empty()
                                && !pid.contains(&needle)
                                && !name.to_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            ui.monospace(pid);
                            ui.monospace(size(&process["rss_bytes"]));
                            ui.add(egui::Label::new(name).truncate())
                                .on_hover_text(name);
                            ui.end_row()
                        }
                    });
            });
    }
    fn storage(&mut self, ui: &mut egui::Ui) {
        self.storage.poll();
        ui.heading("Storage");
        let busy = self.storage.pending.is_some();
        let mut start = false;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 100.).max(100.);
            let input = ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.path)
                    .hint_text("Directory to inspect")
                    .desired_width(width),
            );
            let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can_scan = !busy && !self.path.trim().is_empty();
            if ui
                .add_enabled(can_scan, egui::Button::new("Scan"))
                .clicked()
                || (can_scan && enter)
            {
                start = true
            }
            if busy {
                ui.spinner();
            }
        });
        if start {
            self.scanned = self.path.clone();
            self.storage.data = None;
            self.storage
                .launch(ui.ctx(), vec!["storage".into(), self.scanned.clone()]);
            ui.ctx().request_repaint();
        }
        if let Some(e) = &self.storage.error {
            ui.colored_label(AMBER, e);
        }
        let Some(report) = &self.storage.data else {
            if !busy && !start && self.storage.error.is_none() {
                ui.weak("Read-only scan. Results stay in this window.");
            }
            return;
        };
        ui.add(egui::Label::new(RichText::new(&self.scanned).small()).truncate())
            .on_hover_text(&self.scanned);
        let total = report["bytes"].as_u64().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                MINT,
                format!(
                    "{} {}",
                    bytes(total),
                    report["accounting"].as_str().unwrap_or("")
                ),
            );
            ui.weak(format!(
                "{} entries  ·  {} links skipped",
                report["visited"], report["links"]
            ));
            if report["partial"] == true {
                ui.colored_label(
                    AMBER,
                    format!("Partial scan  ·  {} skipped", report["skipped"]),
                );
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("storage-results")
            .show(ui, |ui| {
                let mut rows = report["rows"].as_array().into_iter().flatten().peekable();
                if rows.peek().is_none() {
                    ui.weak("No files found.");
                }
                for (i, item) in rows.enumerate() {
                    let n = item["bytes"].as_u64().unwrap_or_default();
                    let name = item["name"].as_str().unwrap_or("Unknown");
                    let width = ui.available_width();
                    ui.horizontal(|ui| {
                        ui.add_sized([width * 0.48, 22.], egui::Label::new(name).truncate())
                            .on_hover_text(name);
                        let share = (n as f64 / total.max(1) as f64).min(1.) as f32;
                        ui.add(
                            egui::ProgressBar::new(share)
                                .desired_width(width * 0.22)
                                .fill(if item["folder"] == true { MINT } else { BLUE }),
                        );
                        ui.monospace(bytes(n));
                    });
                    if let Some(children) = item["children"].as_array().filter(|v| !v.is_empty()) {
                        egui::CollapsingHeader::new(format!("Largest entries in {name}"))
                            .id_salt((&self.scanned, i))
                            .show(ui, |ui| {
                                for child in children {
                                    ui.horizontal(|ui| {
                                        ui.monospace(size(&child["bytes"]));
                                        ui.add(
                                            egui::Label::new(
                                                child["name"].as_str().unwrap_or("Unknown"),
                                            )
                                            .truncate(),
                                        );
                                    });
                                }
                            });
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_samples_and_disabled_collection() {
        let mut panel = Inspector {
            paused: true,
            ..Inspector::default()
        };
        panel.monitor.data = Some(
            serde_json::json!({"cpu_percent":35,"memory_total_bytes":100,"memory_used_bytes":20,"processes":[]}),
        );
        for _ in 0..80 {
            panel.remember()
        }
        assert_eq!(panel.history.len(), 60);
        assert_eq!(panel.history[0], [Some(0.35), Some(0.2)]);
        let ctx = egui::Context::default();
        for mode in ["monitor", "storage"] {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, mode));
            });
            assert!(!output.shapes.is_empty());
        }
        assert!(panel.monitor.pending.is_none() && panel.storage.pending.is_none())
    }
    #[test]
    fn worker_poll_is_nonblocking_and_consumes_once() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut job = Job {
            pending: Some(rx),
            ..Job::default()
        };
        assert!(!job.poll());
        tx.send(Ok(serde_json::json!({"visited":3}))).unwrap();
        assert!(job.poll());
        assert_eq!(job.data.as_ref().unwrap()["visited"], 3);
        assert!(!job.poll());
        let (tx, rx) = mpsc::sync_channel(1);
        job.pending = Some(rx);
        drop(tx);
        assert!(!job.poll());
        assert!(job.error.is_some());
    }
    #[test]
    fn sizes() {
        assert_eq!(bytes(1024), "1.0 KiB");
        assert_eq!(bytes(3), "3 B")
    }
}
