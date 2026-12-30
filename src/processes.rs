//! Bounded process inspection with explicit single-target review.
pub(crate) mod layout;
#[cfg(target_os = "linux")]
mod linux;
mod menu;
mod review;
mod search;
use crate::desktop::navigation::{Page, Step};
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
    main_app: bool,
    #[cfg(target_os = "linux")]
    start: Option<u64>,
    name: String,
    pid: u64,
    bytes: u64,
    cpu: Option<f64>,
    port: Option<u16>,
    example: Option<String>,
}

impl Row {
    fn parse(row: &Value) -> Option<Self> {
        let name = row["name"].as_str()?;
        let pid = row["pid"].as_u64()?;
        if !(2..=i32::MAX as u64).contains(&pid)
            || name.trim().is_empty()
            || name.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self {
            main_app: row["main_app"].as_bool().unwrap_or(false),
            #[cfg(target_os = "linux")]
            start: row["start_ticks"].as_u64(),
            name: name.to_owned(),
            pid,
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
    fn title(&self) -> String {
        match self.port {
            Some(port) => format!("{}  :{port}", self.name),
            None => self.name.clone(),
        }
    }
    fn cpu_text(&self) -> String {
        self.cpu.map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
    }
    fn memory(&self) -> String {
        format!("{} MB", self.bytes / 1_048_576)
    }
}

fn demo() -> Value {
    // Fixed public v0.1.3 fixture strings. Never resolve them on the host.
    let rows = [
        (
            4821,
            "node",
            14.2,
            218,
            3000,
            "/usr/local/bin/node next dev -p 3000",
        ),
        (
            5104,
            "vite",
            8.6,
            312,
            5173,
            "/opt/homebrew/bin/bun run dev",
        ),
        (
            2910,
            "server",
            4.4,
            480,
            4096,
            "/usr/local/bin/dev-server --port 4096",
        ),
        (
            6211,
            "python3",
            1.8,
            96,
            8080,
            "/usr/bin/python3 -m http.server 8080",
        ),
        (
            7402,
            "Browser",
            1.2,
            640,
            0,
            "/Applications/Browser.app/Contents/MacOS/Browser",
        ),
        (
            8120,
            "Terminal",
            0.5,
            128,
            0,
            "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal",
        ),
    ];
    let processes=rows.map(|(pid,name,cpu,mb,port,cmd)| json!({"pid":pid,"name":name,"rss_bytes":mb*1_048_576,"cpu_percent":cpu,"fixture_port":port,"fixture_label":cmd}));
    json!({"memory_total_bytes":8589934592u64,"processes":processes})
}

#[derive(Default)]
pub struct Processes {
    navigation_filter: Option<String>,
    from_monitor: bool,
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
    menu_row: usize,
    menu_filter: String,
    reveal_selection: bool,
    review: Option<review::Review>,
    notice: Option<String>,
}

impl Processes {
    pub(crate) fn from_monitor() -> Self {
        Self {
            from_monitor: true,
            ..Self::default()
        }
    }

    pub(crate) fn navigation_filter(&mut self, text: String) {
        self.from_monitor = false;
        self.navigation_filter = Some(text);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        self.error = None;
        self.notice = None;
        if self.demo == Some(true) {
            self.replace(demo());
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("silex-processes".into())
            .spawn(move || {
                let _ = tx.send(silex::system::process_snapshot());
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
        self.rows = rows.iter().filter_map(Row::parse).take(256).collect();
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
        if !q.is_empty() {
            return search::ranked(&self.rows, &q);
        }
        let mut ids: Vec<_> = (0..self.rows.len()).collect();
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
        let navigation = self.navigation_filter.take();
        use egui::{Align2, Color32, FontId, Key, Sense, Stroke, vec2};
        let first = self.demo != Some(app.demo);
        if first {
            *self = Self {
                demo: Some(app.demo),
                from_monitor: self.demo.is_none() && self.from_monitor,
                ..Default::default()
            };
            self.refresh(ui.ctx());
        }
        let fixture = if app.demo {
            app.options.remove("_process_query")
        } else {
            None
        };
        if let Some(filter) = navigation {
            self.filter = filter;
            self.selected = None;
            self.set_menu(false);
            self.review = None;
            self.reveal_selection = true;
            self.notice = None;
        } else if let Some(Value::String(q)) = fixture {
            self.filter = q;
        }
        self.poll();
        if self.review.is_some() {
            self.confirm_panel(ui);
            return;
        }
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
            if !self.back_within_view(app) {
                let _ = app.set_mode("root");
            }
            return;
        }
        painter.line(
            vec![point(30., 24.), point(26., 28.), point(30., 32.)],
            Stroke::new(1.5 * scale, ink),
        );
        let enter = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !modifiers.alt && !modifiers.shift => Some(modifiers.command),
                _ => None,
            })
        });
        let copy = menu::take_copy_pid(&ctx);
        let (refresh, actions, sort) = ctx.input_mut(|i| {
            let cmd = egui::Modifiers::COMMAND;
            (
                i.consume_key(cmd, Key::R),
                i.consume_key(cmd, Key::K),
                i.modifiers.is_none() && i.consume_key(egui::Modifiers::NONE, Key::Tab),
            )
        });
        let refresh = refresh && self.refresh_visible();
        if refresh || copy {
            self.set_menu(false);
        } else if actions {
            self.set_menu(!self.menu);
        }
        if refresh {
            self.refresh(&ctx);
        }
        let step = if self.menu {
            None
        } else {
            Step::filtered_list(&ctx, !self.filter.is_empty())
        };
        let filter = ui.put(
            rect(48., 14., 676., 31.),
            egui::TextEdit::singleline(&mut self.filter)
                .interactive(!self.menu)
                .frame(false)
                .font(font(18.5))
                .hint_text(
                    egui::RichText::new(if app.demo {
                        "Filter processes or :port..."
                    } else {
                        "Filter processes by name or PID..."
                    })
                    .size(18.5 * scale)
                    .color(dim),
                ),
        );
        if !self.menu {
            filter.request_focus();
        }
        let enter = enter.filter(|_| !(refresh || actions || copy || sort || filter.changed()));
        if filter.changed() {
            self.notice = None;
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
        let mut ids = self.visible();
        let can_review = !ids.is_empty()
            && (app.demo || cfg!(target_os = "linux"))
            && self.pending.is_none()
            && self.error.is_none();
        let action = |x, label: &str, keys: &[&str], w: f32| {
            let r = rect(x, 424., w, 28.);
            let response = ui.interact(r, ui.id().with(label), Sense::click());
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
            let mut edge = r.right() - 3. * scale;
            for &key in keys.iter().rev() {
                let width = if key == "Ctrl" || key == "Cmd" {
                    30.
                } else {
                    20.
                };
                let chip = egui::Rect::from_center_size(
                    egui::pos2(edge - width * scale * 0.5, r.center().y),
                    vec2(width, 20.) * scale,
                );
                layout::key(&painter, chip, scale, key, ink);
                edge = chip.left() - 3. * scale;
            }
            painter.text(
                egui::pos2(edge - 4. * scale, r.center().y),
                Align2::RIGHT_CENTER,
                label,
                font(12.),
                if response.hovered() || label == "Quit" {
                    ink
                } else {
                    dim
                },
            );
            response.clicked()
        };
        let can_sort = self.filter.is_empty() && ids.len() > 1 && (cpu || self.sort == Sort::Pid);
        if can_sort
            && (action(
                if can_review { 413. } else { 480. },
                sort_label,
                &["Tab"],
                135.,
            ) || sort)
            && !self.menu
        {
            self.sort = next;
            self.ascending = false;
            self.selected = None;
            ids = self.visible();
            self.reveal_selection = true;
        }
        let quit = can_review && action(554., "Quit", &["Enter"], 61.) && !self.menu;
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        if action(619., "Actions", &[modifier, "K"], 115.) {
            self.set_menu(!self.menu);
        }
        layout::cpu(&painter, point(26., 438.), 0.8 * scale, dim);
        painter.text(
            point(39., 438.),
            Align2::LEFT_CENTER,
            "Processes",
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
        } else if let Some(e) = self.error.as_ref().or(self.notice.as_ref()) {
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
        let mut cursor = ids
            .iter()
            .position(|&i| Some(self.rows[i].pid) == self.selected)
            .unwrap_or_default();
        if let Some(step) = step {
            cursor = Page::fixed(cursor.saturating_sub(9), 10).advance(step, cursor, ids.len());
        }
        self.selected = ids.get(cursor).map(|&i| self.rows[i].pid);
        let reveal = std::mem::take(&mut self.reveal_selection);
        if copy && let Some(pid) = self.selected {
            self.copy(&ctx, pid.to_string());
        }
        if ids.is_empty() && self.pending.is_none() {
            let center = point(375., 195.5);
            painter.rect_filled(
                egui::Rect::from_center_size(center, vec2(42., 42.) * scale),
                10. * scale,
                ink.gamma_multiply(0.10),
            );
            layout::cpu(&painter, center, 1.5 * scale, dim);
            painter.text(
                point(375., 240.5),
                Align2::CENTER_CENTER,
                "No matching processes",
                font(14.),
                ink,
            );
            painter.text(
                point(375., 265.5),
                Align2::CENTER_CENTER,
                "Try a different app name or PID",
                font(13.),
                dim,
            );
        }
        let mut double_click = None;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect(12., 56., 726., 360.)),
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
                            if !self.menu && response.clicked() {
                                if response.double_clicked() {
                                    double_click = Some(ctx.input(|i| i.modifiers.command));
                                }
                                self.selected = Some(row.pid);
                            }
                            let active = Some(row.pid) == self.selected;
                            if active && (step.is_some() || filter.changed() || reveal) {
                                response.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let p = ui.painter();
                            if active || (!self.menu && response.hovered()) {
                                p.rect_filled(
                                    r,
                                    12. * scale,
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
                            } else if row.example.is_none() {
                                p.circle_filled(
                                    icon,
                                    11. * scale,
                                    ink.gamma_multiply(if active { 0.16 } else { 0.10 }),
                                );
                                layout::cpu(p, icon, scale, if active { ink } else { dim });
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
                            let title = row.title();
                            let galley = p.layout_no_wrap(title.clone(), font(13.), ink);
                            let cols = layout::columns(r, scale, galley.size().x);
                            let clipped =
                                |rect: egui::Rect| p.with_clip_rect(rect.intersect(ui.clip_rect()));
                            clipped(cols.title).galley(
                                cols.title.left_center() - vec2(0., galley.size().y / 2.),
                                galley,
                                ink,
                            );
                            let quiet = if active {
                                dim.gamma_multiply(1.14)
                            } else {
                                dim
                            };
                            clipped(cols.meta).text(
                                cols.meta.right_center(),
                                Align2::RIGHT_CENTER,
                                &info,
                                font(11.5),
                                quiet,
                            );
                            if let (Some(command), Some(bounds)) = (&row.example, cols.command) {
                                clipped(bounds).text(
                                    bounds.left_center(),
                                    Align2::LEFT_CENTER,
                                    command,
                                    font(12.),
                                    quiet,
                                );
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    !self.menu,
                                    active,
                                    format!("{title}, {info}"),
                                )
                            });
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
            self.actions(&ctx, rect(614., 424., 123., 28.), enter);
        } else if let Some(force) = double_click.or(enter).or(quit.then_some(false)) {
            self.request(force);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitor_parent_survives_first_frame_and_returns_before_clearing_filter() {
        let ctx = egui::Context::default();
        let mut app = silex::Launcher::new(Default::default(), true);
        app.set_mode("processes").unwrap();
        let mut pane = Processes::from_monitor();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, &mut app));
        });
        pane.filter = ":5173x".into();
        pane.set_menu(true);
        assert!(pane.back_within_view(&mut app));
        assert_eq!(app.mode, "processes");
        assert_eq!(pane.filter, ":5173x");
        assert!(pane.back_within_view(&mut app));
        assert_eq!(app.mode, "monitor");
        assert!(pane.filter.is_empty());

        app.set_mode("processes").unwrap();
        let mut pane = Processes::from_monitor();
        pane.navigation_filter("vite".into());
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, &mut app));
        });
        assert!(pane.back_within_view(&mut app));
        assert!(pane.filter.is_empty());
        assert_eq!(app.mode, "processes");
        assert!(!pane.back_within_view(&mut app));
    }

    #[test]
    fn navigation_cancels_a_demo_quit_review_and_selects_the_new_match() {
        let mut app = silex::Launcher::new(Default::default(), true);
        app.options
            .insert("_process_query".into(), "fixture".into());
        let ctx = egui::Context::default();
        let mut panel = Processes::default();
        let mut draw = |panel: &mut Processes| {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
        };
        panel.navigation_filter(":5173".into());
        draw(&mut panel);
        draw(&mut panel);
        assert_eq!(panel.selected, Some(5104));
        panel.request(true);
        assert!(panel.review.is_some());
        panel.navigation_filter(":3000".into());
        draw(&mut panel);
        assert_eq!(panel.selected, Some(4821));
        assert!(panel.review.is_none() && panel.pending.is_none() && !panel.menu);
        assert_eq!(panel.rows.len(), 6);
    }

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
        assert_eq!(state.rows[0].title(), "node  :3000");
        assert_eq!(state.rows[5].title(), "Terminal");
        for (filter, want) in [
            (":3000", 0),
            ("port 5173", 1),
            ("SERVER --", 2),
            ("HTTP.", 3),
            ("7402", 4),
            ("homebrew", 1),
            ("utilities/terminal.app", 5),
        ] {
            state.filter = filter.into();
            assert_eq!(state.visible(), [want]);
        }
        state.filter = ":65536".into();
        assert!(state.visible().is_empty());
    }
    #[test]
    fn footer_quit_requests_review_and_is_unavailable_without_matches() {
        let mut app = silex::Launcher::new(Default::default(), true);
        let mut state = Processes::default();
        let ctx = egui::Context::default();
        let pos = egui::pos2(581., 438.);
        let mut click = |state: &mut Processes| {
            for button in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(750., 460.),
                    )),
                    ..Default::default()
                };
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = button {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| state.show(ui, &mut app));
                });
                assert!(output.platform_output.commands.is_empty());
            }
        };
        click(&mut state);
        assert!(state.review.is_some());
        assert_eq!(state.rows.len(), 6);
        assert!(state.back());
        state.filter = "no-match".into();
        click(&mut state);
        assert!(state.review.is_none());
        assert_eq!(state.selected, None);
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
