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

fn cards(ui: &mut egui::Ui, metrics: Metrics) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 150.), egui::Sense::hover());
    let s = (rect.width() / 712.5).clamp(0.5, 1.);
    let p = ui.painter();
    for (i, (title, value)) in metrics.labels().iter().enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * rect.width() / 3.;
        metric_icon(p, egui::pos2(x, rect.top() + 15.), i, 9.4 * s);
        let (number, unit) = value
            .as_deref()
            .and_then(|v| v.split_once(' '))
            .unwrap_or(("—", if i == 2 { "ms" } else { "Mbps" }));
        for (text, y, size) in [(*title, 46., 15.), (number, 91., 46.), (unit, 132., 14.)] {
            p.text(
                egui::pos2(x, rect.top() + y),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(size * s),
                ui.visuals().strong_text_color(),
            );
        }
    }
}

fn metric_icon(p: &egui::Painter, center: egui::Pos2, i: usize, r: f32) {
    use egui::{Color32, Stroke, vec2};
    let color = [
        Color32::from_rgb(122, 172, 255),
        Color32::from_rgb(145, 228, 180),
        Color32::from_gray(183),
    ][i];
    let stroke = Stroke::new(2_f32, color);
    let line = |x: f32, y: f32, u: f32, v: f32| {
        p.line_segment([center + vec2(x, y) * r, center + vec2(u, v) * r], stroke);
    };
    match i {
        0 => {
            p.circle_stroke(center, r, stroke);
            line(0., -0.58, 0., 0.54);
            line(-0.44, 0.05, 0., 0.54);
            line(0.44, 0.05, 0., 0.54);
        }
        1 => {
            p.rect_stroke(
                egui::Rect::from_center_size(center, vec2(1.54, 1.54) * r),
                4,
                stroke,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(center, r * 0.23, color);
        }
        _ => {
            p.circle_stroke(center + vec2(0., r * 0.17), r * 0.86, stroke);
            line(-0.37, -0.95, 0.37, -0.95);
            line(0., -0.95, 0., -0.69);
            line(0., -0.48, 0., 0.21);
        }
    }
}

pub(super) fn demo(ui: &mut egui::Ui, scenario: &str, timer: &mut Option<Instant>) -> bool {
    let scenario = if let Some(at) = *timer {
        if at.elapsed().as_secs() < 3 {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        match at.elapsed().as_secs() {
            0 => "speedtest-start",
            1..=2 => "speedtest-running",
            _ => "speedtest-result",
        }
    } else {
        scenario
    };
    let running = matches!(scenario, "speedtest-start" | "speedtest-running");
    let show_metrics = !matches!(scenario, "speedtest-idle" | "speedtest-failed");
    let finished = !running && show_metrics;
    let ookla = scenario == "speedtest-ookla";
    let partial = scenario == "speedtest-partial";

    use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, pos2, vec2};
    let rect = ui.max_rect().expand(8.);
    let p = ui.painter();
    let w = rect.width();
    let h = rect.height();
    let s = (w / 750.).min(h / 460.).clamp(0.55, 1.6);
    let pt = |x: f32, y: f32| pos2(rect.left() + x * w / 750., rect.top() + y * h / 460.);
    let bright = Color32::from_rgb(228, 230, 233);
    let muted = Color32::from_rgb(173, 180, 188);
    let line = Stroke::new(1_f32, Color32::from_gray(36));
    p.rect_filled(rect, 18, Color32::from_gray(15));
    let label = |x, y, size: f32, text: &str, color| {
        p.text(
            pt(x, y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * s),
            color,
        );
    };
    p.line_segment([pt(30., 24.), pt(26., 28.)], Stroke::new(1.4_f32, muted));
    p.line_segment([pt(26., 28.), pt(30., 32.)], Stroke::new(1.4_f32, muted));
    label(90., 28., 16., "Speed Test", bright);
    if show_metrics {
        for x in [257., 494.] {
            p.line_segment([pt(x, 102.), pt(x, 214.)], line);
        }
        let sample = match scenario {
            "speedtest-start" => Metrics::default(),
            "speedtest-running" => Metrics {
                download: Some(438.62),
                latency: Some(12.3),
                ..Default::default()
            },
            "speedtest-partial" => Metrics {
                download: Some(87.2),
                ..Default::default()
            },
            _ => Metrics {
                download: Some(523.46),
                upload: Some(41.23),
                latency: Some(12.3),
            },
        };
        let captions = if ookla {
            ["ISP", "Test server", "Server location"]
        } else if running || partial {
            ["ISP", "Test provider", "Server location"]
        } else {
            ["Network (ASN)", "Test server", "Server location"]
        };
        let details = if ookla {
            ["Example Fiber", "Metro Exchange", "Barcelona"]
        } else if running {
            ["—", "Apple", "—"]
        } else if partial {
            ["Not reported", "Apple", "Not reported"]
        } else {
            ["Example Fiber", "edge.example.com", "Not reported"]
        };
        for (i, (title, value)) in sample.labels().iter().enumerate() {
            let x = [137.5, 375., 612.5][i];
            metric_icon(p, pt(x, 101.), i, 9.4 * s);
            label(x, 132., 15., title, bright);
            let (number, unit) = value
                .as_deref()
                .unwrap_or_default()
                .split_once(' ')
                .unwrap_or(("—", if running { "Pending" } else { "Unavailable" }));
            label(x, 177., 46., number, bright);
            label(x, 218., 14., unit, muted);
            label(x, 270., 14., captions[i], muted);
            label(
                x,
                294.,
                15.,
                details[i],
                if matches!(details[i], "—" | "Not reported") {
                    Color32::from_gray(139)
                } else {
                    bright
                },
            );
        }
    } else {
        metric_icon(p, pt(375., 201.), 2, 18. * s);
    }
    let warn = Color32::from_rgb(250, 180, 110);
    let blue = Color32::from_rgb(120, 177, 255);
    let (status, detail, tint) = match scenario {
        "speedtest-idle" => (
            "Ready to test",
            "Measure download speed, upload speed and idle latency.",
            bright,
        ),
        "speedtest-start" => (
            "Waiting for measurements",
            "0 s elapsed · This can take up to two minutes.",
            blue,
        ),
        "speedtest-running" => (
            "Measuring your connection",
            "8 s elapsed · 2 of 3 readings available",
            blue,
        ),
        "speedtest-partial" => (
            "Partial results",
            "Upload and idle latency were not reported.",
            warn,
        ),
        "speedtest-failed" => (
            "Test failed",
            "The Internet connection appears to be offline.",
            warn,
        ),
        _ => (
            "Test complete",
            "Finished in 17 s",
            Color32::from_rgb(145, 228, 180),
        ),
    };
    label(
        375.,
        if show_metrics { 355. } else { 249. },
        if show_metrics { 15. } else { 20. },
        status,
        tint,
    );
    label(
        375.,
        if show_metrics { 379. } else { 279. },
        14.,
        detail,
        muted,
    );
    let footer = |x, text: &str| label(x, 439., 12., text, muted);
    let key = |x, text: &str, width| {
        p.rect_filled(
            Rect::from_center_size(pt(x, 439.), vec2(width, 20.) * s),
            4,
            Color32::from_gray(39),
        );
        footer(x, text);
    };
    let center = pt(26., 439.);
    p.circle_stroke(center, 5. * s, Stroke::new(1_f32, muted));
    p.line_segment(
        [center - vec2(5., 0.) * s, center + vec2(5., 0.) * s],
        Stroke::new(1_f32, muted),
    );
    p.add(egui::Shape::ellipse_stroke(
        center,
        vec2(2.5, 5.) * s,
        Stroke::new(1_f32, muted),
    ));
    footer(60., "Network");
    if finished {
        footer(435., "Copy");
        key(
            474.,
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            },
            30.,
        );
        key(503., "C", 20.);
    }
    if !running {
        footer(
            556.,
            match scenario {
                "speedtest-idle" => "Run Test",
                "speedtest-failed" => "Retry",
                _ => "Run Again",
            },
        );
        key(601., "", 20.);
        let stroke = Stroke::new(1_f32, muted);
        p.line_segment([pt(597., 440.), pt(605., 440.)], stroke);
        p.line_segment([pt(605., 440.), pt(605., 435.)], stroke);
        for y in [437., 443.] {
            p.line_segment([pt(597., 440.), pt(600., y)], stroke);
        }
        if ui
            .interact(
                Rect::from_center_size(pt(566., 439.), vec2(97., 28.) * s),
                ui.id().with("speed-demo-run"),
                Sense::click(),
            )
            .on_hover_text("Replay simulated readings")
            .clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Enter))
        {
            *timer = Some(Instant::now());
            ui.ctx().request_repaint();
        }
    }
    footer(660., "Actions");
    key(
        706.,
        if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        },
        30.,
    );
    key(730., "K", 20.);
    ui.interact(
        Rect::from_center_size(pt(28., 28.), vec2(36., 36.)),
        ui.id().with("back-speed"),
        Sense::click(),
    )
    .on_hover_text("Back")
    .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_speed_states_do_not_dispatch_a_tool() {
        let ctx = egui::Context::default();
        for scenario in [
            "speedtest-idle",
            "speedtest-start",
            "speedtest-running",
            "speedtest-partial",
            "speedtest-ookla",
            "speedtest-failed",
            "speedtest-result",
        ] {
            let mut timer = None;
            let frame = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(!demo(ui, scenario, &mut timer));
                });
            });
            assert!(!frame.shapes.is_empty());
            assert!(timer.is_none());
        }
    }
}
