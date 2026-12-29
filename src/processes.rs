//! Read-only process inspection over the same bounded snapshot as the monitor CLI.
use eframe::egui;
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Memory,
    Cpu,
    Pid,
}

struct Row {
    name: String,
    pid: u64,
    bytes: u64,
    cpu: Option<f64>,
}

impl Row {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            name: row["name"].as_str()?.to_owned(),
            pid: row["pid"].as_u64()?,
            bytes: row["rss_bytes"].as_u64()?,
            cpu: row["cpu_percent"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.),
        })
    }
    fn cpu_text(&self) -> String {
        self.cpu.map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
    }
    fn memory(&self) -> String {
        format!("{:.1} MiB", self.bytes as f64 / 1_048_576.)
    }
}

fn demo() -> Value {
    json!({"memory_total_bytes":8589934592u64,"processes":[
        {"pid":425,"name":"Browser","rss_bytes":710934528,"cpu_percent":2.3},
        {"pid":210,"name":"Studio","rss_bytes":566231040,"cpu_percent":28.6},
        {"pid":132,"name":"Notes","rss_bytes":24117248,"cpu_percent":0.1},
        {"pid":503,"name":"Calendar","rss_bytes":45875200}
    ]})
}

#[derive(Default)]
pub struct Processes {
    demo: Option<bool>,
    pending: Option<Receiver<Result<Value, String>>>,
    rows: Vec<Row>,
    total: Option<u64>,
    sort: Sort,
    ascending: bool,
    filter: String,
    selected: Option<u64>,
    error: Option<String>,
    updated: Option<Instant>,
}

impl Processes {
    fn refresh(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        self.error = None;
        if self.demo == Some(true) {
            self.replace(demo());
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("silex-processes".into())
            .spawn(move || {
                let _ = tx.send(silex::system::snapshot(&["monitor".into()]));
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.error = Some("Could not start process sampling.".into()),
        }
    }
    fn replace(&mut self, snapshot: Value) {
        let Some(rows) = snapshot["processes"].as_array() else {
            self.error = Some("Process data unavailable.".into());
            return;
        };
        self.rows = rows.iter().take(64).filter_map(Row::parse).collect();
        self.total = snapshot["memory_total_bytes"].as_u64().filter(|n| *n != 0);
        if self.sort == Sort::Cpu && !self.has_cpu() {
            self.sort = Sort::Memory;
            self.ascending = false;
        }
        self.updated = Some(Instant::now());
        self.error = None;
    }
    fn poll(&mut self) {
        let Some(rx) = &self.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Process sampling stopped.".into()),
            Ok(v) => v,
        };
        self.pending = None;
        match result {
            Ok(v) => self.replace(v),
            Err(e) => self.error = Some(e),
        }
    }
    fn has_cpu(&self) -> bool {
        self.rows.iter().any(|row| row.cpu.is_some())
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.filter.trim().to_lowercase();
        let mut ids: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                q.is_empty() || r.name.to_lowercase().contains(&q) || r.pid.to_string().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        ids.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self.rows[a], &self.rows[b]);
            let order = match self.sort {
                Sort::Memory => a.bytes.cmp(&b.bytes),
                Sort::Pid => a.pid.cmp(&b.pid),
                Sort::Cpu => match (a.cpu, b.cpu) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (None, None) => Ordering::Equal,
                    (None, _) => return Ordering::Greater,
                    (_, None) => return Ordering::Less,
                },
            };
            let order = if self.ascending {
                order
            } else {
                order.reverse()
            };
            order.then_with(|| a.pid.cmp(&b.pid))
        });
        ids
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &silex::Launcher) {
        let first = self.demo != Some(app.demo);
        if first {
            *self = Self {
                demo: Some(app.demo),
                ..Self::default()
            };
            self.refresh(ui.ctx());
        }
        self.poll();
        ui.horizontal_wrapped(|ui| {
            ui.heading("Processes");
            if ui
                .add_enabled(self.pending.is_none(), egui::Button::new("Refresh"))
                .clicked()
            {
                self.refresh(ui.ctx());
            }
            if self.pending.is_some() {
                ui.spinner();
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
            if app.demo {
                ui.weak("Synthetic snapshot");
            } else if let Some(last) = self.updated {
                ui.weak(format!("Sampled {}s ago", last.elapsed().as_secs()));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
        });
        if let Some(e) = &self.error {
            ui.weak(e);
        }
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .desired_width(f32::INFINITY)
                .hint_text("Filter by name or PID"),
        );
        if first {
            filter.request_focus();
        }
        let cpu = self.has_cpu();
        ui.horizontal_wrapped(|ui| {
            let prev = self.sort;
            ui.selectable_value(&mut self.sort, Sort::Memory, "Resident memory");
            ui.selectable_value(&mut self.sort, Sort::Pid, "PID");
            if cpu {
                ui.selectable_value(&mut self.sort, Sort::Cpu, "CPU");
            }
            if self.sort != prev {
                self.ascending = self.sort == Sort::Pid;
            }
            if ui
                .button(if self.ascending {
                    "Ascending"
                } else {
                    "Descending"
                })
                .clicked()
            {
                self.ascending = !self.ascending;
            }
        });
        let ids = self.visible();
        if ids.is_empty() {
            self.selected = None;
            if self.pending.is_none() {
                ui.weak("No matching processes in this sample.");
            }
            return;
        }
        let selected = ids
            .iter()
            .find(|&&i| Some(self.rows[i].pid) == self.selected)
            .copied()
            .unwrap_or(ids[0]);
        let row = &self.rows[selected];
        self.selected = Some(row.pid);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(&row.name);
            ui.monospace(format!("PID {}", row.pid));
            ui.label(row.memory());
            if cpu {
                ui.label(format!("CPU {}", row.cpu_text()));
            }
        });
        if let Some(total) = self.total {
            let ratio = row.bytes as f64 / total as f64;
            ui.add(
                egui::ProgressBar::new(ratio.min(1.) as f32)
                    .text(format!("{:.2}% of system memory", 100. * ratio)),
            );
        }
        ui.weak(format!(
            "{} of {} sampled processes · read only",
            ids.len(),
            self.rows.len()
        ));
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("sampled_processes")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Process");
                    ui.strong("PID");
                    ui.strong("Memory");
                    if cpu {
                        ui.strong("CPU");
                    }
                    ui.end_row();
                    for i in ids {
                        let item = &self.rows[i];
                        let text = item.name.chars().take(28).collect::<String>();
                        if ui
                            .selectable_label(i == selected, text)
                            .on_hover_text(&item.name)
                            .clicked()
                        {
                            self.selected = Some(item.pid);
                            ui.ctx().request_repaint();
                        }
                        ui.monospace(item.pid.to_string());
                        ui.monospace(item.memory());
                        if cpu {
                            ui.monospace(item.cpu_text());
                        }
                        ui.end_row();
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorting_keeps_missing_cpu_last_and_filters_before_selection() {
        let mut state = Processes::default();
        state.replace(demo());
        assert_eq!(state.visible(), [0, 1, 3, 2]);
        state.sort = Sort::Cpu;
        assert_eq!(state.visible(), [1, 0, 2, 3]);
        state.ascending = true;
        assert_eq!(state.visible(), [2, 0, 1, 3]);
        state.sort = Sort::Pid;
        assert_eq!(state.visible(), [2, 1, 0, 3]);
        state.filter = "  NOTE ".into();
        assert_eq!(state.visible(), [2]);
        state.filter = "42".into();
        assert_eq!(state.visible(), [0]);
        state.sort = Sort::Cpu;
        state.replace(json!({"processes":[{"name":"Example","pid":42,"rss_bytes":0}]}));
        assert!(!state.has_cpu());
        assert!(state.sort == Sort::Memory);
    }
    #[test]
    fn pending_refresh_is_nonblocking_and_errors_preserve_snapshot() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut state = Processes {
            pending: Some(rx),
            ..Default::default()
        };
        state.poll();
        assert!(state.pending.is_some());
        tx.send(Ok(demo())).unwrap();
        state.poll();
        assert_eq!(state.rows.len(), 4);
        let (tx, rx) = mpsc::sync_channel(1);
        state.pending = Some(rx);
        drop(tx);
        state.poll();
        assert!(state.pending.is_none());
        assert!(state.error.is_some());
        assert_eq!(state.rows.len(), 4);
    }
    #[test]
    fn demo_discards_pending_live_data_without_starting_a_worker() {
        let mut state = Processes {
            demo: Some(false),
            ..Default::default()
        };
        let (tx, rx) = mpsc::sync_channel(1);
        state.pending = Some(rx);
        tx.send(Err("live".into())).unwrap();
        let app = silex::Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| state.show(ui, &app));
        });
        assert_eq!(state.selected, Some(425));
        assert_eq!(state.rows.len(), 4);
        assert!(state.error.is_none() && state.pending.is_none());
    }
}
