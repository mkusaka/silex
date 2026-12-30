//! Bounded sample history, normalized against a common scale for both transfer directions.
mod readings;
use super::{AMBER, BLUE, Color32, Inspector, MINT, Sample, Value, egui};
use egui::{Align2, FontId, Key, Pos2, Rect, Stroke, pos2, vec2};
use std::collections::VecDeque;

fn scaled(value: &Value, base: u64, suffix: &str) -> String {
    let Some(v) = value.as_u64() else {
        return "—".into();
    };
    if v < base {
        return format!("{v} B{suffix}");
    }
    let mut div = base;
    let mut unit = "KB";
    for next in ["MB", "GB", "TB", "PB"] {
        if v / div < base {
            break;
        }
        div *= base;
        unit = next;
    }
    let tenths = (v / div) * 10 + ((v % div) * 10 + div / 2) / div;
    if tenths >= 1000 {
        format!("{} {unit}{suffix}", tenths / 10)
    } else {
        format!("{}.{} {unit}{suffix}", tenths / 10, tenths % 10)
    }
}

fn scale(history: &VecDeque<Sample>, channel: usize) -> f32 {
    let peak = |i: usize| {
        history
            .iter()
            .rev()
            .map_while(|v| v[i])
            .fold(0_f32, f32::max)
    };
    match channel {
        0 => (peak(0) * 1.25).clamp(0.25, 1.),
        1 => 1.,
        _ => (peak(2).max(peak(3)) * 1.125).max(1.),
    }
}

fn plot(
    p: &egui::Painter,
    rect: Rect,
    history: &VecDeque<Sample>,
    channel: usize,
    color: Color32,
    fill: f32,
) {
    let start = history
        .iter()
        .rposition(|p| p[channel].is_none())
        .map_or(0, |i| i + 1);
    if history.len() - start < 2 || rect.height() <= 0. {
        return;
    }
    let scale = scale(history, channel);
    let step = rect.width() / (history.len() - 1) as f32;
    let mut line = Vec::new();
    let mut mesh = egui::Mesh::default();
    let mut emit = |point: Pos2| {
        if channel != 3 && fill > 0. {
            let n = mesh.vertices.len() as u32;
            let h = (rect.bottom() - point.y) / rect.height();
            mesh.colored_vertex(point, color.gamma_multiply(fill * h));
            mesh.colored_vertex(pos2(point.x, rect.bottom()), Color32::TRANSPARENT);
            if n >= 2 {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n + 1, n)
            }
        }
        line.push(point);
    };
    let sample = |i: usize| {
        pos2(
            rect.left() + step * i as f32,
            rect.bottom()
                - rect.height() * (history[i][channel].unwrap_or_default() / scale).clamp(0., 1.),
        )
    };
    let mut a = sample(start);
    emit(a);
    for i in start..history.len() {
        let point = sample(i);
        let b = if i + 1 == history.len() {
            point
        } else {
            point.lerp(sample(i + 1), 0.5)
        };
        let bend = if i == start || i + 1 == history.len() {
            0.
        } else {
            point.y - (a.y + b.y) * 0.5
        };
        let parts = (bend.abs() / 0.6).sqrt().ceil().clamp(1., 11.) as usize;
        for j in 1..=parts {
            let t = j as f32 / parts as f32;
            emit(a.lerp(b, t) + vec2(0., 2. * t * (1. - t) * bend));
        }
        a = b;
    }
    if !mesh.vertices.is_empty() {
        p.add(mesh);
    }
    let width = if channel == 3 { 1.8_f32 } else { 2.2 };
    p.add(egui::Shape::line(line, Stroke::new(width, color)));
}

impl Inspector {
    pub fn monitor_back(&mut self) -> bool {
        std::mem::take(&mut self.actions)
    }
    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui) {
        let area = ui.ctx().content_rect();
        let at = |x, y| area.min + vec2(x, y);
        let p = ui.painter().clone();
        let dark = ui.visuals().dark_mode;
        let quiet = Color32::from_gray(if dark { 175 } else { 82 });
        let ink = Color32::from_gray(if dark { 235 } else { 23 });
        // The reference software demo draws bare lines. Interactive
        // monitoring uses theme-dependent fill beneath each primary series.
        let fill = if self.demo {
            0.
        } else if dark {
            0.24
        } else {
            0.18
        };
        let red = Color32::from_rgb(248, 119, 101);
        let text = |pos, align, s: &str, size, color| {
            p.text(pos, align, s, FontId::proportional(size), color);
        };
        text(at(27., 28.), Align2::CENTER_CENTER, "‹", 23., quiet);
        if ui
            .interact(
                Rect::from_center_size(at(27., 28.), vec2(36., 40.)),
                ui.id().with("monitor-back"),
                egui::Sense::click(),
            )
            .clicked()
        {
            self.back = true;
        }
        text(
            at(51., 28.),
            Align2::LEFT_CENTER,
            "System Monitor",
            18.,
            ink,
        );
        let shortcut = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let footer = area.height() - 22.;
        let w = area.width();
        let actions = Rect::from_center_size(at(w - 69., footer), vec2(109., 26.));
        let processes = actions.translate(vec2(-119., 0.)).expand2(vec2(6., 0.));
        let clicked = |r: Rect, name| {
            ui.interact(r, ui.id().with(name), egui::Sense::click())
                .clicked()
        };
        text(
            at(20., footer),
            Align2::LEFT_CENTER,
            "System Monitor",
            13.,
            quiet,
        );
        text(
            actions.center(),
            Align2::CENTER_CENTER,
            &format!("Actions   {shortcut}  K"),
            13.,
            quiet,
        );
        text(
            processes.center(),
            Align2::CENTER_CENTER,
            &format!("Processes   {shortcut}  O"),
            13.,
            ink,
        );
        let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
        if clicked(actions, "monitor-menu") || key(Key::K) {
            self.actions = !self.actions;
        }
        if clicked(processes, "monitor-processes") || key(Key::O) {
            self.actions = false;
            self.processes = true;
        }
        let ready = self.monitor.data.as_ref().is_some_and(|v| {
            v.get("cpu_percent").is_some() || v.get("memory_total_bytes").is_some()
        });
        let mut copy =
            ready && (key(Key::C) || ui.input(|i| i.events.contains(&egui::Event::Copy)));
        let mut refresh = key(Key::R);
        if self.actions {
            let popup = egui::Area::new("monitor-actions".into())
                .anchor(Align2::RIGHT_BOTTOM, vec2(-10., -40.))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(194.);
                        if ui.button("Open Processes").clicked() {
                            self.processes = true;
                            self.actions = false;
                        }
                        if ready && ui.button(format!("Copy Summary  {shortcut}+C")).clicked() {
                            copy = true;
                        }
                        if ui.button(format!("Refresh  {shortcut}+R")).clicked() {
                            refresh = true;
                        }
                        if !self.demo
                            && ui
                                .button(if self.paused {
                                    "Resume sampling"
                                } else {
                                    "Pause sampling"
                                })
                                .clicked()
                        {
                            self.paused = !self.paused;
                            if !self.paused {
                                self.history.clear();
                                self.last_sample = None;
                            }
                            self.actions = false;
                        }
                    });
                });
            if popup.response.clicked_elsewhere()
                && !ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .is_some_and(|pos| actions.contains(pos))
                })
            {
                self.actions = false;
            }
        }
        if copy && let Some(data) = &self.monitor.data {
            self.actions = false;
            let message = if self.demo {
                "Demo · clipboard disabled"
            } else {
                ui.ctx().copy_text(readings::summary(data));
                "Copied system summary"
            };
            self.monitor_notice = Some((message, std::time::Instant::now()));
        }
        if refresh {
            self.actions = false;
            if !self.demo && self.monitor.pending.is_none() {
                self.last_sample = Some(std::time::Instant::now());
                self.monitor.launch(ui.ctx(), vec!["monitor".into()]);
            }
        }
        if let Some((message, at_time)) = self.monitor_notice
            && self.monitor.error.is_none()
        {
            let remaining = std::time::Duration::from_secs(2).saturating_sub(at_time.elapsed());
            if remaining.is_zero() {
                self.monitor_notice = None;
            } else {
                text(at(w - 20., 28.), Align2::RIGHT_CENTER, message, 12., quiet);
                ui.ctx().request_repaint_after(remaining);
            }
        }
        if let Some(e) = &self.monitor.error {
            text(at(w - 20., 28.), Align2::RIGHT_CENTER, e, 12., AMBER);
        }
        let Some(data) =
            self.monitor.data.as_ref().filter(|v| {
                v.get("cpu_percent").is_some() || v.get("memory_total_bytes").is_some()
            })
        else {
            text(
                area.center(),
                Align2::CENTER_CENTER,
                "Reading system activity…",
                18.,
                ink,
            );
            text(
                area.center() + vec2(0., 28.),
                Align2::CENTER_CENTER,
                "CPU, memory, disk, battery and network",
                14.,
                quiet,
            );
            return;
        };
        let describe = |id: &str, r: Rect, description: String| {
            let response = ui.interact(r, ui.id().with(id), egui::Sense::hover());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &description)
            });
            response.on_hover_text(description);
        };
        let pressure = data["pressure"].as_str().unwrap_or("");
        let (warn, mem) = match pressure {
            "Critical" => ("Critical pressure", red),
            "Warn" | "Warning" => ("Elevated pressure", AMBER),
            _ => ("", BLUE),
        };
        let width = (w - 38. - 56.) / 3.;
        let cpu = data["cpu_percent"]
            .as_f64()
            .map_or_else(|| "—".into(), |v| format!("{v:.1}%"));
        let download = if data["rx_bytes_per_sec"].is_u64() {
            format!("↓ {}", scaled(&data["rx_bytes_per_sec"], 1000, "/s"))
        } else {
            "—".into()
        };
        let upload = if data["tx_bytes_per_sec"].is_u64() {
            format!("↑ {}", scaled(&data["tx_bytes_per_sec"], 1000, "/s"))
        } else {
            String::new()
        };
        let lower = area.height() - 148.;
        let chart_top = 68_f32.min((lower - 88.).max(44.));
        for (i, (label, value, note, color)) in [
            ("CPU", cpu, "", BLUE),
            (
                "Memory",
                scaled(&data["memory_used_bytes"], 1024, ""),
                warn,
                mem,
            ),
            ("Network", download, upload.as_str(), BLUE),
        ]
        .into_iter()
        .enumerate()
        {
            let left = 19. + i as f32 * (width + 28.);
            text(
                at(left, chart_top + 10.),
                Align2::LEFT_CENTER,
                label,
                14.,
                quiet,
            );
            text(
                at(left + width, chart_top + 10.),
                Align2::RIGHT_CENTER,
                note,
                13.,
                if i == 1 { mem } else { quiet },
            );
            text(
                at(left, chart_top + 42.),
                Align2::LEFT_CENTER,
                &value,
                (width / 6.).clamp(15., 28.),
                ink,
            );
            let r = Rect::from_min_max(at(left, chart_top + 72.), at(left + width, lower - 36.));
            if r.is_positive() {
                if i == 1 {
                    describe(
                        "monitor-memory",
                        Rect::from_min_max(at(left, chart_top), r.max),
                        format!("Memory · {}", readings::memory(data)),
                    );
                }
                p.line_segment(
                    [r.left_bottom(), r.right_bottom()],
                    Stroke::new(1_f32, Color32::from_gray(45)),
                );
                plot(&p, r, &self.history, i, color, fill);
                if i == 2 {
                    plot(&p, r, &self.history, 3, quiet, 0.);
                }
            }
        }
        let battery = data["battery_percent"].as_u64().filter(|n| *n <= 100);
        let width = if battery.is_some() {
            (w - 66.) / 2.
        } else {
            w - 38.
        };
        let level = |x, label: &str, value: &str, ratio: f32, color| {
            text(at(x, lower + 10.), Align2::LEFT_CENTER, label, 14., quiet);
            text(at(x, lower + 42.), Align2::LEFT_CENTER, value, 28., ink);
            let mut r = Rect::from_min_size(at(x, lower + 72.), vec2(width, 4.));
            p.rect_filled(r, 2., Color32::from_gray(45));
            if ratio > 0. {
                r.set_width(width * ratio.min(1.));
                p.rect_filled(r, 2., color);
            }
        };
        let free = &data["disk_free_bytes"];
        let ratio = free
            .as_f64()
            .zip(data["disk_total_bytes"].as_f64())
            .filter(|(_, total)| *total > 0.)
            .map_or(0., |(n, t)| (n / t) as f32);
        level(19., "Disk Available", &scaled(free, 1000, ""), ratio, BLUE);
        describe(
            "monitor-disk",
            Rect::from_min_size(at(19., lower), vec2(width, 76.)),
            format!("Disk · {}", readings::disk(data)),
        );
        if let Some(pct) = battery {
            let x = 47. + width;
            describe(
                "monitor-battery",
                Rect::from_min_size(at(x, lower), vec2(width, 76.)),
                format!("Battery · {pct}% · {}", readings::battery_note(data)),
            );
            level(
                x,
                "Battery",
                &format!("{pct}%"),
                pct as f32 / 100.,
                if pct < 20 && data["battery_status"] == "Discharging" {
                    red
                } else {
                    MINT
                },
            );
            if data["battery_status"] == "Charging" {
                let pts = [(0., -6.), (-4., 1.), (2., 1.), (-2., 7.)]
                    .map(|(a, b)| at(x + 63. + a, lower + 10. + b));
                p.add(egui::Shape::line(pts.to_vec(), Stroke::new(1.7_f32, MINT)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn scale_and_reporting_units() {
        assert_eq!(scaled(&json!(21_260_088_115_u64), 1024, ""), "19.8 GB");
        assert_eq!(scaled(&json!(412_400_000_000_u64), 1000, ""), "412 GB");
        assert_eq!(scaled(&json!(1_258_291), 1000, "/s"), "1.3 MB/s");
        assert_eq!(scaled(&Value::Null, 1000, "/s"), "—");
        let hist = VecDeque::from([[Some(0.01), None, Some(600.), Some(800.)]]);
        assert_eq!(scale(&hist, 0), 0.25);
        assert_eq!(scale(&hist, 2), 900.);
        assert_eq!(scale(&hist, 3), 900.);
    }
    #[test]
    fn clipboard_command_contains_only_aggregate_text_and_demo_is_offline() {
        for demo in [true, false] {
            let ctx = egui::Context::default();
            let mut panel = Inspector {
                paused: true,
                ..Default::default()
            };
            panel.monitor.data = Some(super::super::demo_monitor());
            let input = egui::RawInput {
                events: vec![egui::Event::Copy],
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, "monitor", demo, ""));
            });
            let copies = output
                .platform_output
                .commands
                .iter()
                .filter_map(|cmd| match cmd {
                    egui::OutputCommand::CopyText(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(copies.len(), usize::from(!demo));
            if !demo {
                assert_eq!(
                    copies[0],
                    readings::summary(panel.monitor.data.as_ref().unwrap())
                );
                assert!(!copies[0].contains("Browser"));
            }
            assert!(panel.monitor.pending.is_none());
        }
    }
    #[test]
    fn missing_channels_reset_their_scale_without_disturbing_others() {
        let history = VecDeque::from([
            [Some(1.), None, Some(5000.), None],
            [None, None, None, Some(25.)],
            [Some(0.1), None, Some(10.), Some(20.)],
        ]);
        assert_eq!(scale(&history, 0), 0.25);
        assert_eq!(scale(&history, 2), 25. * 1.125);
    }
    #[test]
    fn shortcuts_are_consumed_in_demo() {
        let ctx = egui::Context::default();
        let mut panel = Inspector::default();
        for key in [Key::K, Key::C, Key::R, Key::O] {
            let modifiers = egui::Modifiers::COMMAND;
            let input = egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    modifiers,
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, "monitor", true, ""));
            });
            assert_eq!(panel.actions, key == Key::K);
            assert_eq!(panel.processes, key == Key::O);
            assert!(panel.monitor.pending.is_none());
        }
    }
}
