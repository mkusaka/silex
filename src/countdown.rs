//! Timer dashboard backed by a live profile or an isolated demo session.
mod dashboard;
mod wheel;
use eframe::egui::{self, Color32};
use serde_json::Value;
use silex::{Launcher, timers};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Countdown {
    demo: Option<bool>,
    fixture: String,
    session: timers::DemoTimers,
    presets: Vec<Value>,
    rows: Vec<Value>,
    text: String,
    delta: i32,
    menu: bool,
    menu_key: Option<Vec<String>>,
    toast: Option<(String, Instant)>,
    initialized: bool,

    wheel: wheel::Wheel,
    selected: usize,
    last_timer: usize,
    first: usize,
    reveal: Option<usize>,
    notice: String,
    last: Option<Instant>,
}

pub(crate) fn progress(row: &Value) -> f32 {
    let total = row["total_s"].as_i64().unwrap_or(1).max(1);
    let left = row["left_s"].as_i64().unwrap_or_default().clamp(0, total);
    (total - left) as f32 / total as f32
}

impl Countdown {
    fn now(&self) -> i64 {
        if self.demo == Some(true) && !self.fixture.is_empty() {
            1_800_000_000
        } else {
            chrono::Utc::now().timestamp()
        }
    }
    fn command(&mut self, app: &Launcher, args: &[String]) -> Result<Value, String> {
        if app.demo {
            return self.session.execute(args, self.now());
        }
        timers::interact(args, &app.home.join("share"), &self.rows)
    }

    fn refresh(&mut self, app: &Launcher) {
        self.last = Some(Instant::now());
        let (initial, rows) = if app.demo {
            match self.command(app, &["list".into()]) {
                Ok(Value::Array(rows)) => (self.selected, rows),
                _ => {
                    self.notice = "Could not load demo timers".into();
                    return;
                }
            }
        } else {
            match timers::view(&app.home.join("share")) {
                Ok(snapshot) => snapshot,
                Err(e) => {
                    self.notice = e;
                    return;
                }
            }
        };
        if self.initialized {
            let remap = |index: usize| -> usize {
                let Some(current) = self.rows.get(index) else {
                    return rows.len() + (index - self.rows.len());
                };
                rows.iter()
                    .position(|r| r["id"] == current["id"])
                    .unwrap_or_else(|| {
                        let retained = rows
                            .iter()
                            .filter_map(|r| r["id"].as_u64())
                            .collect::<std::collections::HashSet<_>>();
                        self.rows[..index]
                            .iter()
                            .filter(|old| {
                                old["id"].as_u64().is_some_and(|id| retained.contains(&id))
                            })
                            .count()
                            .min(rows.len().saturating_sub(1))
                    })
            };
            self.selected = remap(self.selected);
            self.last_timer = remap(self.last_timer).min(rows.len().saturating_sub(1));
            if app.demo {
                let done = rows
                    .iter()
                    .filter(|new| {
                        new["state"] == "done"
                            && self
                                .rows
                                .iter()
                                .any(|old| old["id"] == new["id"] && old["state"] == "running")
                    })
                    .collect::<Vec<_>>();
                match done.as_slice() {
                    [] => {}
                    [one] => self.finished(&format!(
                        "{} finished",
                        one["label"].as_str().unwrap_or("Timer")
                    )),
                    many => self.finished(&format!("{} timers finished", many.len())),
                }
            }
        } else {
            self.selected = initial;
            self.initialized = true;
        }
        self.rows = rows;
    }

    pub fn finished(&mut self, message: &str) {
        self.toast = Some((message.to_owned(), Instant::now()));
    }

    /// Root and the panel share a single session even before the first panel draw.
    pub fn start(&mut self, app: &Launcher, query: &str) -> String {
        self.prepare(app);
        self.apply(app, &["start".into(), query.into()]);
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        self.toast
            .as_ref()
            .map(|(s, _)| s.clone())
            .unwrap_or_else(|| "Timer started".into())
    }

    fn apply(&mut self, app: &Launcher, args: &[String]) {
        let verb = args.first().map(String::as_str).unwrap_or_default();
        let previous = self.rows.iter().find(|r| {
            args.get(1)
                .and_then(|id| id.parse::<u64>().ok())
                .is_some_and(|id| r["id"] == id)
        });
        let previous_name = previous
            .and_then(|r| r["label"].as_str())
            .unwrap_or("Timer")
            .to_owned();
        match self.command(app, args) {
            Ok(reply) => {
                let label = reply["label"].as_str().unwrap_or(&previous_name);
                let note = match verb {
                    "start" => format!(
                        "Started {}",
                        timers::preview(&args[1], true)
                            .map(|p| p.0)
                            .unwrap_or_else(|| label.into())
                    ),
                    "pause" => format!("Paused {label}"),
                    "resume" => format!("Resumed {label}"),
                    "reset" => format!("Restarted {label}"),
                    "remove" => format!("Removed {label}"),
                    "clear-done" => "Cleared finished timers".into(),
                    _ => format!("Adjusted {label}"),
                };
                self.notice.clear();
                self.finished(&note);
                feedback(app.demo, verb);
                self.refresh(app);
                if verb == "start" {
                    self.text.clear();
                    if let Some(index) = self.rows.iter().position(|r| r["id"] == reply["id"]) {
                        self.selected = index;
                        self.last_timer = index;
                    }
                }
                self.reveal = None;
            }
            Err(e) => self.notice = e,
        }
    }
    fn seed(&mut self) -> Result<(), String> {
        let now = chrono::Utc::now().timestamp();
        let mut start =
            |label: &str, at: i64| self.session.execute(&["start".into(), label.into()], at);
        match self.fixture.as_str() {
            "empty" => {}
            "single" => {
                start("12m Pasta", 1_800_000_000 - 258)?;
            }
            _ => {
                start("10m Espresso", now - 614)?;
                start("90m Roast", now - 900)?;
                start("12m Pasta", now - 18)?;
                start("3m Tea", now - 135)?;
                self.session.execute(&["pause".into(), "2".into()], now)?;
            }
        }
        Ok(())
    }

    fn prepare(&mut self, app: &Launcher) {
        let fixture = app
            .options
            .get("_timers")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if self.demo != Some(app.demo) || (app.demo && self.fixture != fixture) {
            *self = Self {
                demo: Some(app.demo),
                fixture: fixture.to_owned(),
                delta: 60,
                selected: if app.demo && fixture.is_empty() { 2 } else { 0 },
                ..Self::default()
            };
            if let Value::Array(rows) = timers::presets() {
                self.presets = rows;
            }
            if app.demo
                && let Err(e) = self.seed()
            {
                self.notice = e;
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        self.prepare(app);
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(4))
        {
            self.toast = None;
        }
        if self
            .last
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            self.refresh(app);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let submitting = !self.menu && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some(args) = self.dashboard(ui, app) {
            self.apply(app, &args);
            if submitting && self.notice.is_empty() {
                self.text.clear();
            }
        }
    }
}

pub(crate) fn feedback(demo: bool, verb: &str) {
    if !demo && matches!(verb, "start" | "pause" | "resume" | "reset") {
        #[cfg(all(target_os = "macos", not(test)))]
        {
            use objc2_app_kit::{
                NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
                NSHapticFeedbackPerformer,
            };
            if objc2::MainThreadMarker::new().is_some() {
                NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
                    NSHapticFeedbackPattern::Alignment,
                    NSHapticFeedbackPerformanceTime::Now,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_and_empty_fixtures_do_not_depend_on_elapsed_time() {
        let mut app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut panel = Countdown::default();
        for fixture in ["empty", "single", "empty"] {
            app.options.insert("_timers".into(), fixture.into());
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            });
            if fixture == "empty" {
                assert!(panel.rows.is_empty())
            } else {
                assert_eq!(panel.rows.len(), 1);
                assert_eq!(panel.rows[0]["label"], "Pasta");
                assert_eq!(panel.rows[0]["left_s"], 462);
                assert_eq!(panel.rows[0]["total_s"], 720);
            }
        }
    }
    #[test]
    fn demo_is_memory_only() {
        let home = std::env::temp_dir().join(format!("silex-countdown-{}", std::process::id()));
        let mut app = Launcher::new(home.clone(), true);
        let mut panel = Countdown::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
        });
        assert_eq!(panel.rows.len(), 4);
        assert_eq!(panel.rows[0]["state"], "done");
        assert_eq!(panel.rows[1]["state"], "paused");
        panel.apply(&app, &["resume".into(), "2".into()]);
        assert_eq!(panel.rows[1]["state"], "running");
        panel.apply(&app, &["add".into(), "2".into(), "-6000".into()]);
        assert_eq!(progress(&panel.rows[1]), 1.0);
        panel.apply(&app, &["clear-done".into()]);
        assert_eq!(panel.rows.len(), 2);
        assert!(!home.join("share/timers.tsv").exists());
    }
}

#[test]
fn root_start_and_panel_share_demo_with_local_expiry_and_stable_preset() {
    let mut app = Launcher::new(Default::default(), true);
    app.options.insert("_timers".into(), "empty".into());
    let mut panel = Countdown::default();
    assert_eq!(panel.start(&app, "countdown 10s Tea"), "Started 10s · Tea");
    panel.prepare(&app);
    assert_eq!(panel.rows[0]["label"], "Tea");
    assert_eq!(panel.selected, 0);
    panel.apply(&app, &["add".into(), "1".into(), "-10".into()]);
    assert_eq!(panel.toast.take().unwrap().0, "Tea finished");
    panel.refresh(&app);
    assert!(panel.toast.is_none());
    panel.selected = 4;
    panel.apply(&app, &["clear-done".into()]);
    assert_eq!(panel.selected, 3);
    assert!(panel.rows.is_empty());
}
