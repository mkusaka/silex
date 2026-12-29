//! Per-view measurements using actual demo panels, raw egui input and a hidden render target.
use super::{Launcher, Panel, egui};
use crate::bench_root::{files, median};
use egui::{Event, Key, Modifiers};
use serde_json::{Value, json};
use silex::clipboard::{Clip, History};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};
#[cfg(feature = "capture")]
mod gpu;

const VIEWS: [(&str, &str); 29] = [
    ("root", "safr"),
    ("clipboard", "note"),
    ("emoji", "fire"),
    ("gif", "cat"),
    ("camera", ""),
    ("processes", "node"),
    ("weather", "Tokyo"),
    ("schedule", "sync"),
    ("chat", "hello"),
    ("widgets", ""),
    ("audio", "mac"),
    ("bluetooth", "air"),
    ("snippets", "sig"),
    ("quicklinks", "git"),
    ("dictionary", "ephemeral"),
    ("timers", "tea"),
    ("tabs", "doc"),
    ("windows", "code"),
    ("menu_items", "save"),
    ("calc_history", "1"),
    ("storage", "app"),
    ("settings", "glass"),
    ("app_icon", ""),
    ("contacts", "a"),
    ("system_monitor", ""),
    ("translate", "hello"),
    ("onboarding", ""),
    ("speedtest", ""),
    ("uninstall", ""),
];
const NOW: i64 = 1_795_600_000;

fn clipboard() -> History {
    History {
        items: (0..500)
            .map(|i| {
                Clip::text(
                    format!(
                        "synthetic note entry {i} — benchmark payload for filter latency check"
                    ),
                    NOW - (i + 10) * 60,
                )
            })
            .collect(),
        ..Default::default()
    }
}
fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .into()
}

#[derive(Default)]
struct Output {
    #[cfg(feature = "capture")]
    gpu: Option<gpu::Target>,
}
impl Output {
    fn available(&self) -> bool {
        #[cfg(feature = "capture")]
        {
            self.gpu.is_some()
        }
        #[cfg(not(feature = "capture"))]
        {
            false
        }
    }
}
struct View<'a> {
    panel: Panel,
    ctx: egui::Context,
    ts: f64,
    focus_next: bool,
    scale: f32,
    out: &'a mut Output,
}
impl<'a> View<'a> {
    fn new(app: Launcher, out: &'a mut Output) -> Self {
        assert!(app.demo);
        let ctx = egui::Context::default();
        super::fonts::configure(&ctx);
        Self {
            panel: Panel::new(app),
            ctx,
            ts: 0.,
            focus_next: false,
            scale: 2.,
            out,
        }
    }
    fn enter(&mut self, name: &str) -> Result<(), String> {
        let app = &mut self.panel.app;
        match name {
            "audio" | "bluetooth" | "camera" | "speedtest" => {
                app.options.insert("_overlay".into(), name.into());
                if name == "camera" {
                    app.options.insert("_scan".into(), "qr".into());
                }
            }
            "uninstall" => self.panel.native.preview_uninstall("uninstall-running"),
            _ => {
                app.set_mode(match name {
                    "chat" => "ai",
                    "menu_items" => "menus",
                    "calc_history" => "history",
                    "app_icon" => "shell",
                    "system_monitor" => "monitor",
                    "onboarding" => "tour",
                    m => m,
                })?;
                if name == "clipboard" {
                    self.panel.deck.benchmark_history(clipboard());
                }
                self.panel.refresh();
            }
        }
        Ok(())
    }

    fn encode(&mut self, events: Vec<Event>, step: f64) -> (Duration, egui::FullOutput) {
        self.ts += step;
        let modifiers = events
            .first()
            .and_then(|event| match event {
                Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        let mut input = egui::RawInput {
            events,
            modifiers,
            time: Some(self.ts),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.scale);
        let start = Instant::now();
        let frame = self.ctx.run(input, |ctx| {
            if std::mem::take(&mut self.focus_next) {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
            }
            self.panel.draw(ctx);
        });
        (start.elapsed(), frame)
    }
    fn cpu(&mut self, events: Vec<Event>) -> Duration {
        let (elapsed, frame) = self.encode(events, 1. / 120.);
        black_box(&frame.shapes);
        #[cfg(feature = "capture")]
        if let Some(gpu) = &mut self.out.gpu {
            gpu.upload(&frame.textures_delta);
            gpu.free(frame.textures_delta);
        }
        elapsed
    }
    fn present(&mut self) -> Result<(Duration, Duration, Duration), String> {
        let start = Instant::now();
        let (encode, frame) = self.encode(Vec::new(), 0.04);
        let mesh = Instant::now();
        let jobs = self.ctx.tessellate(frame.shapes, frame.pixels_per_point);
        black_box(&jobs);
        #[cfg(feature = "capture")]
        if let Some(gpu) = &mut self.out.gpu {
            gpu.upload(&frame.textures_delta);
        }
        let sync = mesh.elapsed();
        #[cfg(feature = "capture")]
        if let Some(gpu) = &mut self.out.gpu {
            gpu.present(&jobs)?;
            gpu.free(frame.textures_delta);
        }
        Ok((encode, sync, start.elapsed()))
    }

    fn measure(
        mut self,
        mode: &str,
        query: &str,
        quick: bool,
    ) -> Result<(Value, Duration, Duration), String> {
        if quick {
            self.scale = 1.;
        }
        let count = |n| {
            if quick {
                match n {
                    4 => 2,
                    120 => 8,
                    _ => 3,
                }
            } else {
                n
            }
        };
        let start = Instant::now();
        self.enter(mode)?;
        let enter = start.elapsed();
        let (cold, mesh, _) = self.present()?;
        for _ in 0..count(4) {
            self.cpu(vec![]);
        }
        let n = count(120);
        let warm: Duration = (0..n).map(|_| self.cpu(vec![])).sum();
        let mut filters = vec![];
        if !query.is_empty() && self.focus_editor() {
            for _ in 0..count(9) {
                self.clear();
                filters.push(self.cpu(vec![Event::Text(query.into())]));
            }
            self.clear();
        }
        let arrows = if mode == "weather" {
            [Key::ArrowRight, Key::ArrowLeft]
        } else {
            [Key::ArrowDown, Key::ArrowUp]
        };
        let arrow = median(
            (0..count(15))
                .map(|i| self.cpu(key(arrows[i % 2], Modifiers::NONE)))
                .collect(),
        );
        let scroll = median(
            (0..count(15))
                .map(|i| {
                    self.cpu(vec![
                        Event::PointerMoved(egui::pos2(310., 210.)),
                        Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0., [-48., 48.][i % 2]),
                            modifiers: Modifiers::NONE,
                        },
                    ])
                })
                .collect(),
        );
        let mut actions = vec![];
        for _ in 0..count(11) {
            let t = self.cpu(key(Key::K, Modifiers::COMMAND));
            if std::mem::take(&mut self.panel.actions) || self.panel.native.close_device_actions() {
                actions.push(t);
            }
        }
        let mut timings = vec![];
        let mut sync = Duration::ZERO;
        if self.out.available() || mode == "weather" {
            for i in 0..count(15) {
                let (_, t, total) = self.present()?;
                if i == count(15) / 2 {
                    sync = t;
                }
                if self.out.available() {
                    timings.push(total);
                }
            }
        }
        Ok((
            json!({"mode":mode,"enter_us":enter.as_micros() as u64,"cold_encode_us":cold.as_micros() as u64,
            "warm_encode_ns":(warm.as_nanos()/n as u128) as u64,"filter_us":median(filters),"arrow_us":arrow,"scroll_us":scroll,
            "actions_us":median(actions),"present_offscreen_us":median(timings)}),
            mesh,
            sync,
        ))
    }
    fn focus_editor(&mut self) -> bool {
        // Advance focus without sending Tab to a screen-specific command.
        // A painted demo with no input widget cannot yield a filter sample.
        for _ in 0..16 {
            if let Some(id) = self.ctx.memory(|m| m.focused())
                && egui::TextEdit::load_state(&self.ctx, id).is_some()
            {
                return true;
            }
            self.focus_next = true;
            self.cpu(vec![]);
        }
        false
    }
    fn clear(&mut self) {
        self.cpu(key(Key::A, Modifiers::COMMAND));
        self.cpu(key(Key::Backspace, Modifiers::NONE));
    }
}
fn report(out: &mut Output, quick: bool) -> Result<Value, String> {
    let boot = Instant::now();
    let demo = || Launcher::new(Default::default(), true);
    let mut app = demo();
    let boot = boot.elapsed();
    let trace = std::env::var_os("SILEX_BENCH_TRACE").is_some();
    let files_count = if cfg!(test) { 40 } else { 40_000 };
    app.seed_benchmark_files((0..files_count).map(files));
    let root = median(
        (0..9)
            .map(|_| {
                black_box(app.search("", 50));
                let start = Instant::now();
                for q in ["s", "sa", "saf", "safr"] {
                    black_box(app.search(q, 50));
                }
                start.elapsed()
            })
            .collect(),
    );
    let history = clipboard();
    let filter = median(
        (0..11)
            .map(|_| {
                let start = Instant::now();
                black_box(history.search("payload 42", NOW, 0));
                start.elapsed()
            })
            .collect(),
    );
    let mut first = Some(app);
    let mut screens = Vec::new();
    let mut weather = (0, 0);
    for (mode, q) in VIEWS {
        let before = Instant::now();
        let view = View::new(first.take().unwrap_or_else(demo), out);
        let (row, cold, warm) = view.measure(mode, q, quick)?;
        if mode == "weather" {
            weather = (cold.as_micros() as u64, warm.as_micros() as u64);
        }
        if trace {
            eprintln!("screen {mode} {} ms", before.elapsed().as_millis());
        }
        screens.push(row);
    }
    Ok(
        json!({"schema":"switchblade.screens.v1","version":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"offscreen_only":true,
    "present_backend":if out.available(){"wgpu"}else{"none"},"boot_demo_us":boot.as_micros() as u64,"root_40k_type_4q_us":root,
    "clipboard_500_filter_us":filter,"weather_cold_mesh_us":weather.0,"weather_warm_sync_us":weather.1,"screens":screens}),
    )
}
fn target(_quick: bool) -> Output {
    Output {
        #[cfg(feature = "capture")]
        gpu: gpu::Target::new(_quick),
    }
}
pub(crate) fn root_frames() -> Result<[u64; 4], String> {
    let mut out = target(false);
    let mut view = View::new(Launcher::new(Default::default(), true), &mut out);
    for _ in 0..8 {
        view.present()?;
    }
    let average = |view: &mut View<'_>, event: fn() -> Vec<Event>| {
        let total: Duration = (0..500).map(|_| view.cpu(event())).sum();
        (total.as_nanos() / 500) as u64
    };
    let idle = average(&mut view, Vec::new);
    let arrow = average(&mut view, || key(Key::ArrowDown, Modifiers::NONE));
    view.panel.query = "sa".into();
    view.panel.refresh();
    for _ in 0..4 {
        view.cpu(vec![]);
    }
    let highlight = average(&mut view, Vec::new);
    let mut times = Vec::new();
    if view.out.available() {
        for _ in 0..100 {
            times.push(view.present()?.2);
        }
    }
    Ok([idle, arrow, highlight, median(times)])
}
pub fn run(json: bool) -> Result<(), String> {
    let quick = std::env::args_os().any(|flag| flag == "--bench-quick");
    let mut report = report(&mut target(quick), quick)?;
    if quick {
        report["quick"] = true.into();
    }
    if json {
        println!("{report}");
        return Ok(());
    }
    println!("silex --bench-screens (29 views, synthetic fixtures, offscreen only)");
    if quick {
        println!("Quick run · reduced samples · 1× output scale");
    }
    for field in [
        "platform",
        "present_backend",
        "boot_demo_us",
        "root_40k_type_4q_us",
        "clipboard_500_filter_us",
        "weather_cold_mesh_us",
        "weather_warm_sync_us",
    ] {
        println!("{field} = {}", report[field]);
    }
    println!(
        "{:<16} {:>9} {:>9} {:>10} {:>10} {:>9} {:>9} {:>10} {:>11}",
        "mode",
        "enter_us",
        "cold_us",
        "warm_ns",
        "filter_us",
        "arrow_us",
        "scroll_us",
        "actions_us",
        "present_us"
    );
    for row in report["screens"].as_array().unwrap() {
        print!("{:<16}", row["mode"].as_str().unwrap());
        for field in [
            "enter_us",
            "cold_encode_us",
            "warm_encode_ns",
            "filter_us",
            "arrow_us",
            "scroll_us",
            "actions_us",
            "present_offscreen_us",
        ] {
            print!(" {:>10}", row[field].as_u64().unwrap());
        }
        println!();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_demo_screens_encode_without_a_device() {
        let report = report(&mut Output::default(), true).unwrap();
        assert_eq!(report["schema"], "switchblade.screens.v1");
        assert_eq!(report["present_backend"], "none");
        let rows = report["screens"].as_array().unwrap();
        assert_eq!(rows.len(), 29);
        for ((name, query), row) in VIEWS.into_iter().zip(rows) {
            assert_eq!(row["mode"], name);
            assert_eq!(row["present_offscreen_us"], 0);
            if query.is_empty() {
                assert_eq!(row["filter_us"], 0);
            }
        }
    }
    #[test]
    fn deterministic_fixture_and_median() {
        assert_eq!(clipboard().items.len(), 500);
        assert!(files(39_996).ends_with("safari_notes_4999.md"));
        assert_eq!(median(vec![]), 0);
        assert_eq!(median([9, 2, 7].map(Duration::from_micros).into()), 7);
    }
}
