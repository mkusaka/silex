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
    port: Option<u16>,
    example: Option<String>,
}

impl Row {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            name: row["name"].as_str()?.to_owned(),
            pid: row["pid"].as_u64()?,
            bytes: row["rss_bytes"].as_u64()?,
            port: row["fixture_port"]
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .filter(|&n| n > 0),
            example: row["fixture_label"].as_str().map(str::to_owned),
            cpu: row["cpu_percent"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.),
        })
    }
    fn cpu_text(&self) -> String {
        self.cpu.map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
    }
    fn memory(&self) -> String {
        format!("{} MB", self.bytes / 1_048_576)
    }
}

fn demo() -> Value {
    let rows = [
        (4821, "node", 14.2, 218, 3000, "node next dev -p 3000"),
        (5104, "vite", 8.6, 312, 5173, "bun run dev"),
        (2910, "server", 4.4, 480, 4096, "dev-server --port 4096"),
        (
            6211,
            "python3",
            1.8,
            96,
            8080,
            "python3 -m http.server 8080",
        ),
        (7402, "Browser", 1.2, 640, 0, "Browser"),
        (8120, "Terminal", 0.5, 128, 0, "Terminal"),
    ];
    let processes=rows.map(|(pid,name,cpu,mb,port,cmd)| json!({"pid":pid,"name":name,"rss_bytes":mb*1_048_576,"cpu_percent":cpu,"fixture_port":port,"fixture_label":cmd}));
    json!({"memory_total_bytes":8589934592u64,"processes":processes})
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
    menu: bool,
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
        if self.updated.is_none() && self.has_cpu() {
            self.sort = Sort::Cpu;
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
                if let Some(port) = q.strip_prefix(':').or_else(|| q.strip_prefix("port ")) {
                    return r.port.is_some_and(|n| port.trim().parse() == Ok(n));
                }
                q.is_empty()
                    || r.name.to_lowercase().contains(&q)
                    || r.pid.to_string().contains(&q)
                    || r.example
                        .as_ref()
                        .is_some_and(|s| s.to_lowercase().contains(&q))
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
            order
                .then_with(|| {
                    if self.sort == Sort::Cpu {
                        b.bytes.cmp(&a.bytes)
                    } else {
                        Ordering::Equal
                    }
                })
                .then_with(|| a.pid.cmp(&b.pid))
        });
        ids
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut silex::Launcher) {
        use egui::{Align2, Color32, FontId, Key, Sense, Stroke, vec2};
        let first = self.demo != Some(app.demo);
        if first {
            *self = Self {
                demo: Some(app.demo),
                ..Default::default()
            };
            self.refresh(ui.ctx());
        }
        if app.demo
            && let Some(Value::String(q)) = app.options.remove("_process_query")
        {
            self.filter = q;
        }
        self.poll();
        let ctx = ui.ctx().clone();
        let frame = ui.max_rect().expand(8.);
        let scale = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let point =
            |x: f32, y: f32| frame.min + vec2(x * frame.width() / 750., y * frame.height() / 460.);
        let rect =
            |x, y, w: f32, h: f32| egui::Rect::from_min_max(point(x, y), point(x + w, y + h));
        let font = |n: f32| FontId::proportional(n * scale);
        let ink = if ui.visuals().dark_mode {
            Color32::from_gray(225)
        } else {
            Color32::from_gray(32)
        };
        let dim = if ui.visuals().dark_mode {
            Color32::from_rgb(152, 157, 166)
        } else {
            Color32::from_gray(82)
        };
        let painter = ui.painter().clone();
        if ui
            .interact(
                rect(8., 6., 36., 40.),
                ui.id().with("process.back"),
                Sense::click(),
            )
            .clicked()
        {
            let _ = app.set_mode("root");
            return;
        }
        painter.line(
            vec![point(30., 24.), point(26., 28.), point(30., 32.)],
            Stroke::new(1.5 * scale, ink),
        );
        let filter = ui.put(
            rect(48., 14., 676., 31.),
            egui::TextEdit::singleline(&mut self.filter)
                .frame(false)
                .font(font(19.))
                .hint_text(if app.demo {
                    "Filter processes or :port..."
                } else {
                    "Filter processes by name or PID..."
                }),
        );
        if !self.menu {
            filter.request_focus();
        }
        let (up, down, refresh, sort, actions, copy) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.modifiers.command && i.key_pressed(Key::R),
                i.key_pressed(Key::Tab),
                i.modifiers.command && i.key_pressed(Key::K),
                i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::C),
            )
        });
        if refresh {
            self.refresh(&ctx);
        }
        if actions {
            self.menu = !self.menu;
        }
        if filter.changed() {
            self.selected = None;
        }
        let cpu = self.has_cpu();
        let next = match self.sort {
            Sort::Cpu => Sort::Memory,
            Sort::Memory if cpu => Sort::Cpu,
            _ => Sort::Memory,
        };
        let sort_label = if next == Sort::Memory {
            "Sort by Memory"
        } else {
            "Sort by CPU"
        };
        let action = |x, label: &str, key: &str, w: f32| {
            let r = rect(x, 424., w, 28.);
            let response = ui.interact(r, ui.id().with(label), Sense::click());
            let chip = egui::Rect::from_center_size(
                r.right_center() - vec2(12. * scale, 0.),
                vec2(20., 19.) * scale,
            );
            painter.rect_filled(chip, 4., ink.gamma_multiply(0.12));
            painter.text(chip.center(), Align2::CENTER_CENTER, key, font(11.), ink);
            painter.text(
                chip.left_center() - vec2(6. * scale, 0.),
                Align2::RIGHT_CENTER,
                label,
                font(12.),
                if response.hovered() { ink } else { dim },
            );
            response.clicked()
        };
        if (sort || action(416., sort_label, "Tab", 128.)) && (cpu || self.sort == Sort::Pid) {
            self.sort = next;
            self.ascending = false;
            self.selected = None;
        }
        if action(614., "Actions   Ctrl", "K", 123.) {
            self.menu = !self.menu;
        }
        let copy = copy || action(548., "PID", "C", 62.);
        painter.text(
            point(20., 438.),
            Align2::LEFT_CENTER,
            "▧  Processes",
            font(12.),
            dim,
        );
        if self.pending.is_some() {
            painter.text(
                point(130., 438.),
                Align2::LEFT_CENTER,
                "Sampling…",
                font(12.),
                dim,
            );
            ctx.request_repaint_after(Duration::from_millis(150));
        } else if let Some(e) = &self.error {
            painter.with_clip_rect(rect(127., 424., 280., 28.)).text(
                point(130., 438.),
                Align2::LEFT_CENTER,
                e,
                font(12.),
                dim,
            );
        } else if let Some(t) = self.updated
            && !app.demo
        {
            painter.text(
                point(130., 438.),
                Align2::LEFT_CENTER,
                format!("Sampled {}s ago", t.elapsed().as_secs()),
                font(12.),
                dim,
            );
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let ids = self.visible();
        let mut cursor = ids
            .iter()
            .position(|&i| Some(self.rows[i].pid) == self.selected)
            .unwrap_or_default();
        if up {
            cursor = cursor.saturating_sub(1);
        }
        if down {
            cursor = (cursor + 1).min(ids.len().saturating_sub(1));
        }
        self.selected = ids.get(cursor).map(|&i| self.rows[i].pid);
        if copy && let Some(pid) = self.selected {
            ctx.copy_text(pid.to_string());
        }
        if ids.is_empty() && self.pending.is_none() {
            painter.text(
                point(375., 210.),
                Align2::CENTER_CENTER,
                "No matching processes in this sample.",
                font(14.),
                dim,
            );
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect(12., 56., 726., 356.)),
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for &i in &ids {
                            let row = &self.rows[i];
                            let (r, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36. * scale),
                                Sense::click(),
                            );
                            if response.clicked() {
                                self.selected = Some(row.pid);
                            }
                            let active = Some(row.pid) == self.selected;
                            if active && (up || down || filter.changed()) {
                                response.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let p = ui.painter();
                            if active || response.hovered() {
                                p.rect_filled(
                                    r,
                                    8.,
                                    if ui.visuals().dark_mode {
                                        Color32::from_gray(37)
                                    } else {
                                        Color32::from_gray(218)
                                    },
                                );
                            }
                            let origin = r.left_center();
                            let icon = origin + vec2(18. * scale, 0.);
                            if row.port.is_some() {
                                p.circle_filled(icon, 11. * scale, Color32::from_rgb(24, 50, 108));
                                let line = Stroke::new(1.0 * scale, Color32::WHITE);
                                p.circle_stroke(icon, 5.5 * scale, line);
                                for dir in [vec2(5., 0.), vec2(0., 5.)] {
                                    p.line_segment([icon - dir * scale, icon + dir * scale], line);
                                }
                            } else {
                                p.rect_filled(
                                    egui::Rect::from_center_size(icon, vec2(20., 20.) * scale),
                                    4.,
                                    if row.name == "Terminal" {
                                        Color32::from_gray(37)
                                    } else {
                                        Color32::from_rgb(111, 65, 202)
                                    },
                                );
                                let glyph = if row.name == "Terminal" {
                                    ">"
                                } else {
                                    row.name.get(..1).unwrap_or("•")
                                };
                                p.text(
                                    icon,
                                    Align2::CENTER_CENTER,
                                    glyph,
                                    font(12.),
                                    Color32::WHITE,
                                );
                            }
                            let info =
                                format!("PID {} · {} · {}", row.pid, row.cpu_text(), row.memory());
                            let details = p.text(
                                r.right_center() - vec2(8. * scale, 0.),
                                Align2::RIGHT_CENTER,
                                &info,
                                font(12.),
                                if active {
                                    dim.gamma_multiply(1.14)
                                } else {
                                    dim
                                },
                            );
                            let mut clip = r;
                            clip.max.x = (details.left() - 6. * scale).max(clip.left());
                            let text = p.with_clip_rect(clip.intersect(ui.clip_rect()));
                            let name = text.text(
                                origin + vec2(39. * scale, 0.),
                                Align2::LEFT_CENTER,
                                &row.name,
                                font(14.),
                                ink,
                            );
                            let mut end = name.right_center();
                            if let Some(port) = row.port {
                                end = text
                                    .text(
                                        end + vec2(6. * scale, 0.),
                                        Align2::LEFT_CENTER,
                                        format!(":{port}"),
                                        font(14.),
                                        ink,
                                    )
                                    .right_center();
                            }
                            if let Some(command) = &row.example {
                                text.text(
                                    end + vec2(12. * scale, 0.),
                                    Align2::LEFT_CENTER,
                                    command,
                                    font(12.),
                                    dim,
                                );
                            }
                            response.on_hover_ui(|ui| {
                                ui.strong(&row.name);
                                ui.monospace(info);
                                if let Some(total) = self.total {
                                    ui.label(format!(
                                        "{:.2}% of system memory",
                                        100. * row.bytes as f64 / total as f64
                                    ));
                                }
                            });
                        }
                    });
            },
        );
        if self.menu {
            let mut close = false;
            let menu = egui::Area::new("process-menu".into())
                .anchor(Align2::RIGHT_BOTTOM, vec2(-10., -35.))
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        if ui.button("Refresh     Ctrl R").clicked() {
                            self.refresh(&ctx);
                            close = true;
                        }
                        if let Some(pid) = self.selected
                            && ui.button("Copy PID     Ctrl Shift C").clicked()
                        {
                            ctx.copy_text(pid.to_string());
                            close = true;
                        }
                        if ui.button("Copy process name").clicked()
                            && let Some(row) = ids.get(cursor).map(|&i| &self.rows[i])
                        {
                            ctx.copy_text(row.name.clone());
                            close = true;
                        }
                        for (label, mode) in [
                            ("Sort by CPU", Sort::Cpu),
                            ("Sort by Memory", Sort::Memory),
                            ("Sort by PID", Sort::Pid),
                        ] {
                            if (mode != Sort::Cpu || cpu) && ui.button(label).clicked() {
                                self.sort = mode;
                                self.ascending = mode == Sort::Pid;
                                self.selected = None;
                                close = true;
                            }
                        }
                        if ui.button("Reverse order").clicked() {
                            self.ascending = !self.ascending;
                            self.selected = None;
                            close = true;
                        }
                    });
                });
            if close
                || (menu.response.clicked_elsewhere()
                    && !rect(614., 424., 123., 28.)
                        .contains(ctx.pointer_latest_pos().unwrap_or_default()))
            {
                self.menu = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorting_keeps_missing_cpu_last_and_filters_before_selection() {
        let mut state = Processes::default();
        state.replace(json!({"processes":[
        {"pid":425,"name":"Browser","rss_bytes":710934528,"cpu_percent":2.3},
        {"pid":210,"name":"Studio","rss_bytes":566231040,"cpu_percent":28.6},
        {"pid":132,"name":"Notes","rss_bytes":24117248,"cpu_percent":0.1},
        {"pid":503,"name":"Calendar","rss_bytes":45875200}
        ]}));
        state.sort = Sort::Memory;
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
    fn demo_filter_and_cpu_order() {
        let mut state = Processes::default();
        state.replace(demo());
        assert_eq!(state.visible(), [0, 1, 2, 3, 4, 5]);
        for (filter, want) in [
            (":3000", 0),
            ("port 5173", 1),
            ("SERVER --", 2),
            ("HTTP.", 3),
            ("7402", 4),
        ] {
            state.filter = filter.into();
            assert_eq!(state.visible(), [want]);
        }
        state.filter = ":65536".into();
        assert!(state.visible().is_empty());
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
        assert_eq!(state.rows.len(), 6);
        let (tx, rx) = mpsc::sync_channel(1);
        state.pending = Some(rx);
        drop(tx);
        state.poll();
        assert!(state.pending.is_none());
        assert!(state.error.is_some());
        assert_eq!(state.rows.len(), 6);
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
        let mut app = silex::Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| state.show(ui, &mut app));
        });
        assert_eq!(state.selected, Some(4821));
        assert_eq!(state.rows.len(), 6);
        assert!(state.error.is_none() && state.pending.is_none());
    }
}
