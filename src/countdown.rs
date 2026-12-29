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
    wheel: wheel::Wheel,
    selected: usize,
    last_timer: usize,
    first: usize,
    reveal: Option<usize>,
    notice: String,
    last: Option<Instant>,
}

fn progress(row: &Value) -> f32 {
    let total = row["total_s"].as_i64().unwrap_or(1).max(1);
    let left = row["left_s"].as_i64().unwrap_or_default().clamp(0, total);
    (total - left) as f32 / total as f32
}

impl Countdown {
    fn command(&mut self, app: &Launcher, args: &[String]) -> Result<Value, String> {
        if app.demo {
            let now = if self.fixture.is_empty() {
                chrono::Utc::now().timestamp()
            } else {
                1_800_000_000
            };
            return self.session.execute(args, now);
        }
        let json = timers::cli(args, &app.home.join("share"))?;
        serde_json::from_str(&json).map_err(|_| "Invalid timer response".into())
    }

    fn refresh(&mut self, app: &Launcher) {
        self.last = Some(Instant::now());
        match self.command(app, &["list".into()]) {
            Ok(Value::Array(rows)) => self.rows = rows,
            Ok(_) => self.notice = "Unexpected timer list".into(),
            Err(e) => self.notice = e,
        }
    }
    fn apply(&mut self, app: &Launcher, args: &[String]) {
        match self.command(app, args) {
            Ok(reply) => {
                let selected = if args.first().is_some_and(|s| s == "start") {
                    reply["id"].as_u64()
                } else {
                    self.rows.get(self.selected).and_then(|r| r["id"].as_u64())
                };
                self.notice.clear();
                if args.first().is_some_and(|s| s == "start") {
                    self.text.clear();
                }
                self.refresh(app);
                let index = selected.and_then(|id| self.rows.iter().position(|r| r["id"] == id));
                self.selected =
                    index.unwrap_or_else(|| self.selected.min(self.rows.len().saturating_sub(1)));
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

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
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
        if self
            .last
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            self.refresh(app);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        if let Some(args) = self.dashboard(ui, app) {
            self.apply(app, &args);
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
