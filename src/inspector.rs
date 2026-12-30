//! Non-blocking local tools. Each view owns at most one in-flight request.
mod browser;
mod cleanup;
mod dashboard;
mod drill;
mod navigation;
mod scan;
mod storage;
use eframe::egui::{self, Color32, RichText};
use serde_json::{Value, json};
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
                let result = match args.as_slice() {
                    [verb, path] if verb == "storage" => silex::system::inspect_storage(path),
                    _ => silex::system::snapshot(&args),
                };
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
fn demo_monitor() -> Value {
    json!({
        "cpu_percent":24.6,"memory_total_bytes":34_359_738_368_u64,"memory_used_bytes":21_260_088_115_u64,
        "rx_bytes_per_sec":1_258_291,"tx_bytes_per_sec":188_416,
        "disk_total_bytes":994_662_584_320_u64,"disk_free_bytes":412_400_000_000_u64,
        "battery_percent":84,"battery_status":"Charging","pressure":"Normal",
        "battery_minutes":52,"battery_cycles":212,"battery_health_percent":94,
        "processes":[
            {"name":"Studio","pid":201,"rss_bytes":921_600_000},
            {"name":"Browser","pid":452,"rss_bytes":725_010_432},
            {"name":"Notes","pid":916,"rss_bytes":50_331_648}]
    })
}

fn demo_storage() -> Value {
    // Values are tenths of a decimal GB in the upstream Home fixture.
    let row = |name: &str, units: u64, folder: bool| json!({"name":name,"bytes":units*100_000_000,"folder":folder});
    let folder = |name: &str, units: u64, children: &[(&str, u64, bool)]| {
        let mut value = row(name, units, true);
        value["children"] = Value::Array(children.iter().map(|&(n, b, d)| row(n, b, d)).collect());
        value
    };
    json!({"bytes":274_000_000_000_u64,"visited":612942,"links":0,"partial":false,"rows":[
       folder("Library",960,&[("Application Support",420,true),("Developer",230,true),("Caches",180,true),("Containers",92,true),("Logs",38,true)]),
       folder("Movies",580,&[("Footage",300,true),("Studio.mov",186,false),("Exports",94,true)]),
       folder("Projects",430,&[("Builds",240,true),("Sources",150,true),("Packages",40,true)]),
       folder("Pictures",320,&[("Photo Library",268,true),("Edits",52,true)]),
       folder("Downloads",180,&[("Installer.dmg",112,false),("Assets",68,true)]),
       folder("Music",120,&[("Albums",120,true)]),
       folder("Documents",86,&[("Work",86,true)]),
       folder("Desktop",48,&[("Capture.mov",48,false)]),
       row("Archive.zip",16,false)
    ]})
}

type Sample = [Option<f32>; 4];
fn storage_size(n: u64) -> String {
    if n >= 100_000_000 {
        format!("{:.1} GB", n as f64 / 1e9)
    } else {
        bytes(n)
    }
}
fn palette(index: usize) -> Color32 {
    let [r, g, b] = [
        [140, 177, 249],
        [84, 183, 187],
        [113, 186, 120],
        [197, 156, 53],
        [221, 135, 105],
        [218, 127, 166],
        [191, 135, 216],
        [155, 152, 229],
        [152, 180, 218],
    ][index % 9];
    Color32::from_rgb(r, g, b)
}

struct Ring<'a> {
    painter: &'a egui::Painter,
    center: egui::Pos2,
    radius: f32,
}
impl Ring<'_> {
    fn segment(&self, start: f32, end: f32, inner: f32, outer: f32, color: Color32) {
        let gap = 1.7 / (self.radius * outer);
        if end - start <= gap {
            return;
        }
        let steps = ((end - start) * self.radius / 5.).ceil() as u32;
        let mut mesh = egui::Mesh::default();
        for i in 0..=steps {
            let angle = start + gap * 0.5 + (end - start - gap) * i as f32 / steps as f32;
            let dir = egui::Vec2::angled(angle) * self.radius;
            mesh.colored_vertex(self.center + dir * inner, color);
            mesh.colored_vertex(self.center + dir * outer, color);
            if i > 0 {
                let n = i * 2;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n, n - 1, n + 1)
            }
        }
        self.painter.add(mesh);
    }
}

fn storage_chart(
    ui: &mut egui::Ui,
    rows: &[Value],
    total: u64,
    title: &str,
    highlight: Option<usize>,
    progress: f32,
) -> Option<usize> {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let side = ui.available_width().min(ui.available_height()).max(1.);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    if side < 64. || total == 0 {
        return None;
    }
    let painter = ui.painter_at(rect);
    let radius = side * 0.435;
    let center = rect.center() - egui::vec2(0., side * 0.057);
    let ring = Ring {
        painter: &painter,
        center,
        radius,
    };
    let hover = response
        .hover_pos()
        .map(|p| p - center)
        .filter(|v| v.length() >= radius * 0.435 && v.length() <= radius);
    let mut current = -FRAC_PI_2;
    let mut clicked = None;
    for (i, row) in rows.iter().enumerate() {
        let span = |value: &Value| {
            TAU * (value["bytes"].as_u64().unwrap_or_default() as f64 / total as f64).min(1.) as f32
        };
        let width = row["sector"]
            .as_f64()
            .map_or_else(|| span(row) * progress, |share| TAU * share as f32);
        let end = current + width;
        let hovered = hover.is_some_and(|v| {
            let angle = (v.angle() + FRAC_PI_2).rem_euclid(TAU) - FRAC_PI_2;
            (current..end).contains(&angle)
        });
        let color = palette(i);
        if (hovered || highlight == Some(i)) && width * radius > 5. {
            let steps = (width * radius / 4.).ceil() as usize;
            let points = (0..=steps)
                .map(|j| {
                    let angle = current + 0.03 + (width - 0.06).max(0.) * j as f32 / steps as f32;
                    center + egui::Vec2::angled(angle) * (radius * 0.435 - 4.)
                })
                .collect();
            painter.line(points, egui::Stroke::new(2.5_f32, color));
        }
        let children = row["children"].as_array().filter(|v| !v.is_empty());
        ring.segment(
            current,
            end,
            0.435,
            if children.is_some() { 0.74 } else { 1. },
            color,
        );
        let mut angle = current;
        for (n, child) in children.into_iter().flatten().enumerate() {
            let next = (angle + span(child) * progress).min(end);
            ring.segment(
                angle,
                next,
                0.752,
                1.,
                color.lerp_to_gamma(Color32::BLACK, 0.1 + (n % 2) as f32 * 0.11),
            );
            angle = next
        }
        if hovered {
            response.clone().on_hover_text(format!(
                "{}   {}",
                row["name"].as_str().unwrap_or_default(),
                storage_size(row["bytes"].as_u64().unwrap_or_default())
            ));
            if response.clicked() {
                clicked = Some(i)
            }
        }
        current = end;
    }
    let label = title.chars().take(14).collect::<String>();
    painter.text(
        center - egui::vec2(0., 7.),
        egui::Align2::CENTER_CENTER,
        storage_size(total),
        egui::FontId::proportional((radius * 0.136).min(20.)),
        Color32::WHITE,
    );
    painter.text(
        center + egui::vec2(0., 17.),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional((radius * 0.087).min(13.)),
        Color32::LIGHT_GRAY,
    );
    clicked
}

#[derive(Default)]
pub struct Inspector {
    pub back: bool,
    pub processes: bool,
    actions: bool,
    monitor_menu: dashboard::Menu,
    monitor: Job,
    storage: Job,
    last_sample: Option<Instant>,
    memory_total: Option<u64>,
    monitor_notice: Option<(&'static str, Instant)>,
    paused: bool,

    history: VecDeque<Sample>,
    demo: bool,
    fixture: String,
    parents: Vec<drill::Parent>,
    browser: browser::Browser,
    cleanup: cleanup::Cleanup,
    preview: storage::View,
    storage_filter: String,
    navigation_filter: Option<String>,
    storage_visible: bool,
    path: String,
    scanned: String,
    scan_started: Option<f64>,
}

/// Closed form of the zero-bounce spring in storage_motion.blood. Sampling
/// absolute time avoids frame-count dependence when the scanner stalls.
fn scan_spring(start: Option<f64>, now: f64, response: f64) -> f32 {
    let Some(start) = start else { return 1. };
    if !now.is_finite() {
        return 1.;
    }
    let phase = (now - start).max(0.) * std::f64::consts::TAU / response;
    if phase > 12. {
        return 1.;
    }
    let remainder = (1. + phase) * (-phase).exp();
    if remainder < 0.001 {
        1.
    } else {
        (1. - remainder) as f32
    }
}
impl Inspector {
    pub(crate) fn storage_busy(&self) -> bool {
        self.storage.pending.is_some() || self.cleanup.review
    }
    pub fn start_scan_animation(&mut self, now: f64) {
        self.scan_started = now.is_finite().then_some(now);
    }
    pub fn scan_progress(&self, now: f64) -> f32 {
        if self.demo
            && let Some(first) = self.scan_started
        {
            return scan::progress(first, now);
        }
        scan_spring(self.scan_started, now, 0.42)
    }
    pub fn show(&mut self, ui: &mut egui::Ui, mode: &str, demo: bool, fixture: &str) {
        let mut background = ui.clip_rect();
        background.min.y = ui.cursor().min.y;
        ui.painter()
            .rect_filled(background, 0., Color32::from_gray(15));
        ui.visuals_mut().weak_text_color = Some(Color32::from_gray(156));
        ui.visuals_mut().override_text_color = Some(Color32::from_gray(215));
        if self.demo != demo || (demo && self.fixture != fixture) {
            *self = Self {
                demo,
                fixture: fixture.to_string(),
                scan_started: self.scan_started,
                navigation_filter: self.navigation_filter.take(),
                ..Default::default()
            };
            if demo {
                self.storage.data = Some(demo_storage());
                self.scanned = "Home".into();
                self.monitor.data = Some(demo_monitor());
                self.paused = true;
                for i in 0..59 {
                    let wave = |mid: f32, amp: f32, phase: f32| {
                        Some(
                            mid + amp
                                * (0.62 * (i as f32 * 0.21 + phase).sin()
                                    + 0.38 * (i as f32 * 0.57 + phase * 1.7).sin()),
                        )
                    };
                    self.history.push_back([
                        wave(0.23, 0.09, 0.4),
                        wave(0.606, 0.024, 2.8),
                        wave(900000., 420000., 1.3),
                        wave(150000., 70000., 2.1),
                    ]);
                }
                self.remember();
                self.variant(fixture);
            }
        }
        match mode {
            "monitor" => self.monitor(ui),
            "storage" => {
                self.enter_storage();
                self.storage(ui);
            }
            _ => {}
        }
    }
    fn variant(&mut self, fixture: &str) {
        let Some(data) = self.monitor.data.as_mut() else {
            return;
        };
        match fixture {
            "empty" => {
                *data = json!({});
                self.history.clear();
            }
            "desktop" => {
                data["battery_percent"] = Value::Null;
                data["battery_status"] = Value::Null;
            }
            "spikes" | "dense" => {
                let spikes = fixture == "spikes";
                let samples = if spikes { 7 } else { 60 };
                self.history = (0..samples)
                    .map(|i| {
                        if i % 2 == 0 {
                            [Some(0.), Some(1.), Some(98_400_000.), Some(0.)]
                        } else {
                            [Some(1.), Some(0.), Some(0.), Some(12_500_000.)]
                        }
                    })
                    .collect();
                data["cpu_percent"] = json!(if spikes { 0 } else { 100 });
                data["memory_used_bytes"] = if spikes {
                    data["memory_total_bytes"].clone()
                } else {
                    json!(0)
                };
                data["rx_bytes_per_sec"] = json!(if spikes { 98_400_000 } else { 0 });
                data["tx_bytes_per_sec"] = json!(if spikes { 0 } else { 12_500_000 });
                if spikes {
                    data["battery_percent"] = json!(9);
                    data["battery_status"] = json!("Discharging");
                    for field in [
                        "battery_minutes",
                        "battery_cycles",
                        "battery_health_percent",
                    ] {
                        data[field] = Value::Null;
                    }
                    data["pressure"] = json!("Critical");
                }
            }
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
                .map(|(used, total)| (used / total).clamp(0., 1.) as f32);
            let total = data["memory_total_bytes"].as_u64();
            if self.memory_total.is_some() && self.memory_total != total {
                for point in &mut self.history {
                    point[1] = None;
                }
            }
            self.memory_total = total;
            if self.history.len() == 60 {
                self.history.pop_front();
            }
            self.history.push_back([
                cpu,
                mem,
                data["rx_bytes_per_sec"].as_f64().map(|n| n as f32),
                data["tx_bytes_per_sec"].as_f64().map(|n| n as f32),
            ])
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
        } else if self.monitor.error.is_some() {
            self.monitor.data = None;
            self.history.clear();
            self.memory_total = None;
        }
        if !self.demo && !self.paused {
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
        self.dashboard(ui);
    }
    pub fn storage_back(&mut self) -> bool {
        if self.demo {
            return self.preview.back();
        }
        if self.cleanup.back() || self.browser.actions.back() {
            return true;
        }
        if !self.storage_filter.is_empty() {
            self.storage_filter.clear();
            self.browser.cursor = 0;
            self.browser.reveal = true;
            return true;
        }
        if self.restore_directory() {
            return true;
        }
        self.cleanup = Default::default();
        self.browser = Default::default();
        false
    }
    fn storage(&mut self, ui: &mut egui::Ui) {
        use browser::Action;
        if !self.demo && self.cleanup.review {
            self.review_storage(ui);
            return;
        }
        if self.demo && self.scan_started.is_none() {
            self.back = self.preview.show(ui);
            return;
        }
        let now = ui.input(|input| input.time);
        if self.storage.poll() {
            self.start_scan_animation(now);
        }
        let progress = self.scan_progress(now);
        let opacity = scan_spring(self.scan_started, now, 0.32);
        let simulation = if self.demo {
            self.scan_started.map(|first| scan::frame(first, now))
        } else {
            None
        };
        if progress < 1.
            || (simulation.is_some() && self.scan_started.is_some_and(|first| now - first < 1.5))
        {
            ui.ctx().request_repaint();
        }
        let busy = self.storage.pending.is_some();
        let mut start = false;
        let mut path_focus = false;
        if !self.demo {
            let can_switch = cfg!(target_os = "macos")
                && !busy
                && self.storage.data.is_some()
                && ui.available_width() >= 440.;
            let mut switch = None;
            ui.horizontal(|ui| {
                let reserve = if can_switch { 212. } else { 100. };
                let width = (ui.available_width() - reserve).max(100.);
                let input = ui.add_enabled(
                    !busy,
                    egui::TextEdit::singleline(&mut self.path)
                        .hint_text("Directory to inspect")
                        .desired_width(width),
                );
                path_focus = input.has_focus() || input.lost_focus();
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
                if can_switch {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(104., 28.), egui::Sense::hover());
                    let disk =
                        std::path::Path::new(&self.scanned).starts_with("/System/Volumes/Data");
                    // A native scan always requires a deliberate click. Tab stays
                    // available to move between the path and filter fields.
                    switch = storage::root_switch(ui, rect, disk, false);
                }
            });
            if let Some(disk) = switch {
                let target = if disk {
                    Some(std::path::PathBuf::from("/System/Volumes/Data"))
                } else {
                    std::env::home_dir()
                };
                if target.is_some_and(|path| path != std::path::Path::new(&self.scanned)) {
                    self.storage_action(ui.ctx(), if disk { Action::Disk } else { Action::Home });
                    return;
                }
            }
        }
        if start {
            self.browser = Default::default();
            self.cleanup = Default::default();
            self.parents.clear();
            if self.storage.data.is_some() {
                self.storage_filter.clear();
            }
            self.scanned = self.path.clone();
            self.storage.data = None;
            self.storage
                .launch(ui.ctx(), vec!["storage".into(), self.scanned.clone()]);
            ui.ctx().request_repaint();
        }
        if let Some(e) = &self.storage.error {
            ui.colored_label(AMBER, e);
        }
        if !self.parents.is_empty() && ui.button("← Parent").clicked() {
            self.restore_directory();
            return;
        }
        let Some(report) = simulation
            .as_ref()
            .map(|s| &s.report)
            .or(self.storage.data.as_ref())
        else {
            if !self.demo && !self.storage_filter.is_empty() {
                ui.add(
                    egui::TextEdit::singleline(&mut self.storage_filter)
                        .hint_text("Filter files and folders…")
                        .desired_width(f32::INFINITY),
                );
            }
            if !busy && !start && !self.demo {
                ui.weak("Scan results stay in this window.");
                if !self.browser.message.is_empty() {
                    ui.label(&self.browser.message);
                }
                if ui.button("Scan Home Folder").clicked() {
                    self.storage_action(ui.ctx(), Action::Home);
                }
                if cfg!(target_os = "macos") && ui.button("Scan Data Volume").clicked() {
                    self.storage_action(ui.ctx(), Action::Disk);
                }
            }
            return;
        };
        let drill = browser::drill_key(
            ui.ctx(),
            !self.demo
                && !path_focus
                && !self.browser.actions.open
                && self.storage_filter.is_empty(),
        );
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.storage_filter)
                .interactive(!self.browser.actions.open)
                .hint_text("Filter files and folders…")
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.browser.cursor = 0;
            self.browser.reveal = true;
        }
        if !path_focus && !self.demo && !self.browser.actions.open {
            search.request_focus();
        }
        ui.add_space(5.);
        let rows = report["rows"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let total = report["bytes"].as_u64().unwrap_or_default();
        let title = &self.scanned;
        ui.add(egui::Label::new(RichText::new(title).size(17.).color(Color32::WHITE)).truncate())
            .on_hover_text(title);
        let needle = self.storage_filter.trim().to_lowercase();
        let visible = browser::indices(rows, &needle);
        let current =
            self.browser
                .selected(ui, &visible, path_focus, !self.storage_filter.is_empty());
        let mut action = if self.demo {
            None
        } else {
            let target = current.map(|index| storage::actions::Target {
                index,
                folder: rows[index]["folder"] == true,
                marked: self.cleanup.count() > 0
                    && rows[index]["name"]
                        .as_str()
                        .and_then(|name| drill::child_path(title, name))
                        .is_some_and(|path| self.cleanup.marked(&path)),
            });
            self.browser.controls(
                ui,
                target,
                self.cleanup.count(),
                !path_focus && !search.changed(),
            )
        };
        if action.is_none() && !search.changed() && !self.browser.actions.open {
            action = match drill {
                Some(egui::Key::ArrowLeft | egui::Key::Backspace) if !self.parents.is_empty() => {
                    Some(Action::Parent)
                }
                Some(egui::Key::ArrowRight) => current
                    .filter(|&i| rows[i]["folder"] == true)
                    .map(Action::Explore),
                _ => None,
            };
        }
        let mut click = None;
        let mut hover = if self.demo { None } else { current };
        let height = (ui.available_height() - 32.).max(80.);
        if progress == 0. {
            return;
        }
        ui.columns(2, |cols| {
            cols[0].set_opacity(opacity);
            cols[1].set_opacity(opacity);
            egui::ScrollArea::vertical()
                .id_salt(("storage-results", title))
                .max_height(height)
                .show(&mut cols[0], |ui| {
                    let mut found = false;
                    let layout = simulation
                        .as_ref()
                        .filter(|_| needle.is_empty())
                        .map(|sample| {
                            let stride = 30. + ui.spacing().item_spacing.y;
                            let (_, bounds) = ui.allocate_space(egui::vec2(
                                ui.available_width(),
                                stride * rows.len() as f32,
                            ));
                            (sample, stride, bounds)
                        });
                    for (row, &i) in visible.iter().enumerate() {
                        let item = &rows[i];
                        let name = item["name"].as_str().unwrap_or("Unknown");
                        found = true;
                        let can_enter = item["folder"] == true;
                        let n = item["bytes"].as_u64().unwrap_or_default();
                        let (rect, response, alpha) = if let Some((sample, stride, bounds)) = layout
                        {
                            let pose = sample.rows[i];
                            let alpha = pose.alpha();
                            if alpha <= 0. {
                                continue;
                            }
                            let rect = egui::Rect::from_min_size(
                                bounds.min + egui::vec2(0., pose.top * stride),
                                egui::vec2(bounds.width(), 30. * pose.height),
                            );
                            (
                                rect,
                                ui.interact(rect, ui.id().with(("scan", i)), egui::Sense::click()),
                                alpha,
                            )
                        } else {
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 30.),
                                egui::Sense::click(),
                            );
                            (rect, response, 1.)
                        };
                        let mut painter = ui.painter_at(rect);
                        painter.multiply_opacity(alpha);
                        if current == Some(i) && self.browser.reveal {
                            response.scroll_to_me(None);
                            self.browser.reveal = false;
                        }
                        if response.hovered() || current == Some(i) {
                            if response.hovered() {
                                hover = Some(i);
                            }
                            painter.rect_filled(
                                rect,
                                6.,
                                Color32::from_gray(if response.hovered() { 47 } else { 37 }),
                            );
                        }
                        if !self.browser.actions.open && response.clicked() {
                            self.browser.cursor = row;
                            if cfg!(target_os = "macos")
                                && response
                                    .interact_pointer_pos()
                                    .is_some_and(|pos| pos.x < rect.left() + 21.)
                            {
                                action = Some(Action::Mark(i));
                            } else {
                                click = Some(i);
                            }
                        }
                        let marked = self.cleanup.count() > 0
                            && drill::child_path(title, name)
                                .is_some_and(|p| self.cleanup.marked(&p));
                        if marked {
                            painter.circle_stroke(
                                rect.left_center() + egui::vec2(11., 0.),
                                7.,
                                egui::Stroke::new(1.5_f32, MINT),
                            );
                        }
                        response.on_hover_text(format!(
                            "{name}   {}\n{}",
                            bytes(n),
                            browser::details(item)
                        ));
                        painter.circle_filled(
                            rect.left_center() + egui::vec2(11., 0.),
                            4.,
                            palette(i),
                        );
                        let text = egui::Rect::from_min_max(
                            rect.min + egui::vec2(23., 0.),
                            rect.max - egui::vec2(98., 0.),
                        );
                        if text.width() > 0. {
                            painter.with_clip_rect(text).text(
                                text.left_center(),
                                egui::Align2::LEFT_CENTER,
                                name,
                                egui::FontId::proportional(14.),
                                Color32::WHITE,
                            );
                        }
                        painter.text(
                            rect.right_center() - egui::vec2(18., 0.),
                            egui::Align2::RIGHT_CENTER,
                            storage_size(n),
                            egui::FontId::proportional(13.),
                            Color32::LIGHT_GRAY,
                        );
                        if can_enter {
                            painter.text(
                                rect.right_center() - egui::vec2(6., 0.),
                                egui::Align2::RIGHT_CENTER,
                                "›",
                                egui::FontId::proportional(16.),
                                Color32::LIGHT_GRAY,
                            );
                        }
                    }
                    if !found {
                        ui.weak("No matching entries");
                    }
                });
            cols[1].set_max_height(height);
            cols[1].vertical_centered(|ui| {
                if let Some(index) = storage_chart(ui, rows, total, title, hover, progress) {
                    click = Some(index)
                }
            });
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if simulation.is_some() {
                ui.weak(format!("Demo   ·   {} items", report["visited"]));
            } else if self.demo {
                ui.weak("Demo   ·   68.0 GB free   ·   612,942 items");
            } else {
                ui.weak(format!(
                    "{} entries · {} {} · {} links skipped",
                    report["visited"],
                    storage_size(total),
                    report["accounting"].as_str().unwrap_or_default(),
                    report["links"]
                ))
                .on_hover_text(browser::details(report));
            }
            if report["scanning"] == true {
                ui.weak("Scanning…");
            } else if report["partial"] == true {
                ui.colored_label(
                    AMBER,
                    format!("Partial scan   ·   {} skipped", report["skipped"]),
                );
            } else {
                ui.colored_label(MINT, "Scan complete");
            }
        });
        if let Some(i) = click.filter(|_| !self.browser.actions.open && action.is_none()) {
            if let Some(row) = visible.iter().position(|&idx| idx == i) {
                self.browser.cursor = row;
            }
            action = Some(if ui.input(|i| i.modifiers.command) {
                Action::Reveal(i)
            } else {
                Action::Explore(i)
            });
        }
        if let Some(choice) = action {
            self.storage_action(ui.ctx(), choice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storage_reveal_is_frame_independent_and_monotonic() {
        let mut panel = Inspector::default();
        assert_eq!(panel.scan_progress(0.), 1.);
        let start = 5. / 120.;
        panel.start_scan_animation(start);
        let mut previous = 0.;
        let mut largest = 0_f32;
        for frame in 0..300 {
            let now = frame as f64 / 120.;
            let x = panel.scan_progress(now);
            if frame <= 5 {
                assert_eq!(x, 0.);
            }
            assert!(x >= previous && x <= 1.);
            largest = largest.max(x - previous);
            previous = x;
        }
        assert_eq!(previous, 1.);
        assert!((0.01..0.15).contains(&largest));
        let expected = 1. - 2. / std::f32::consts::E;
        assert!(
            (panel.scan_progress(start + 0.42 / std::f64::consts::TAU) - expected).abs() < 0.00001
        );
        panel.start_scan_animation(1.);
        assert_eq!(panel.scan_progress(1.), 0.);
        assert_eq!(panel.scan_progress(2.), 1.);
    }
    #[test]
    fn storage_reveal_waits_for_real_data_and_keeps_static_demos() {
        let mut panel = Inspector::default();
        let ctx = egui::Context::default();
        let draw = |panel: &mut Inspector, now: f64, demo: bool| {
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(now),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| panel.show(ui, "storage", demo, ""));
                },
            );
        };
        draw(&mut panel, 0., true);
        assert_eq!(panel.scan_progress(0.), 1.);
        draw(&mut panel, 1., false);
        let (tx, rx) = mpsc::sync_channel(1);
        panel.storage.pending = Some(rx);
        draw(&mut panel, 2., false);
        assert!(panel.storage.data.is_none() && panel.scan_started.is_none());
        tx.send(Ok(demo_storage())).unwrap();
        draw(&mut panel, 3., false);
        assert_eq!(panel.scan_progress(3.), 0.);
        draw(&mut panel, 3.15, false);
        assert!((0.1..0.9).contains(&panel.scan_progress(3.15)));
        draw(&mut panel, 4., false);
        assert_eq!(panel.scan_progress(4.), 1.);
    }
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
        assert_eq!(panel.history[0], [Some(0.35), Some(0.2), None, None]);
        let ctx = egui::Context::default();
        for mode in ["monitor", "storage"] {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, mode, false, ""));
            });
            assert!(!output.shapes.is_empty());
        }
        assert!(panel.monitor.pending.is_none() && panel.storage.pending.is_none())
    }
    #[test]
    fn memory_changes_reset_only_memory_and_failed_jobs_clear_stale_readings() {
        let mut panel = Inspector {
            paused: true,
            ..Default::default()
        };
        panel.monitor.data = Some(demo_monitor());
        panel.remember();
        panel.monitor.data.as_mut().unwrap()["memory_total_bytes"] = json!(1024);
        panel.remember();
        assert!(panel.history[0][0].is_some());
        assert_eq!(panel.history[0][1], None);
        assert_eq!(panel.history[1][1], Some(1.));
        let (tx, rx) = mpsc::sync_channel(1);
        panel.monitor.pending = Some(rx);
        tx.send(Err("No sample".to_owned())).unwrap();
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, "monitor", false, ""));
        });
        assert!(panel.history.is_empty());
        assert!(panel.monitor.data.is_none());
        assert_eq!(panel.monitor.error.as_deref(), Some("No sample"));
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
    fn demo_never_starts_workers() {
        let mut inspector = Inspector::default();
        let ctx = egui::Context::default();
        for mode in ["storage", "monitor", "storage"] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Default::default(),
                    egui::vec2(750., 460.),
                )),
                ..Default::default()
            };
            let run = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| inspector.show(ui, mode, true, ""));
            });
            assert!(run.shapes.len() > 25);
            assert!(inspector.storage.pending.is_none() && inspector.monitor.pending.is_none());
        }
        let data = inspector.storage.data.as_ref().unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 9);
        assert_eq!(
            rows.iter()
                .map(|r| r["bytes"].as_u64().unwrap())
                .sum::<u64>(),
            data["bytes"]
        );
        assert_eq!(inspector.history.len(), 60);
        assert_eq!(inspector.history[59][2], Some(1258291.));
        assert_eq!(storage_size(data["bytes"].as_u64().unwrap()), "274.0 GB");
    }
    #[test]
    fn demo_variants_use_the_reported_last_sample_and_no_workers() {
        let ctx = egui::Context::default();
        let mut inspector = Inspector::default();
        for (fixture, samples) in [("empty", 0), ("spikes", 7), ("dense", 60), ("desktop", 60)] {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| inspector.show(ui, "monitor", true, fixture));
            });
            assert_eq!(inspector.history.len(), samples);
            assert!(inspector.monitor.pending.is_none());
            let data = inspector.monitor.data.as_ref().unwrap();
            match fixture {
                "empty" => assert!(data["cpu_percent"].is_null()),
                "desktop" => assert!(data["battery_percent"].is_null()),
                "spikes" => {
                    assert_eq!(data["battery_percent"], 9);
                    assert_eq!(inspector.history[6][2], Some(98_400_000.));
                }
                _ => {
                    assert_eq!(data["cpu_percent"], 100);
                    assert_eq!(inspector.history[59][3], Some(12_500_000.));
                }
            }
        }
    }
    #[test]
    fn sizes() {
        assert_eq!(bytes(1024), "1.0 KiB");
        assert_eq!(bytes(3), "3 B")
    }
}
