//! Window placement is always reviewed in a separate panel. Selecting a
//! Switch Window result continues to mean focus, never placement.
use super::*;
use silex::windows::layouts::{Layouts, PairRequest, Preview};

/// Summon generation, process ID and bundle from the retained application.
pub(super) type Origin = (u64, u32, String);
const MANUAL: &str = "Could not verify the original pair. Choose two windows manually.";

enum PairIntent {
    Manual,
    FromOrigin(Origin, PairRequest),
}

enum Task {
    Load,
    Save(String),
    Delete(usize),
    Apply(Preview),
}
enum Review {
    Delete(usize, String),
    Move(Preview, Option<Origin>),
}

type Reply = (Option<Layouts>, Result<&'static str, String>);

#[derive(Default)]
pub(super) struct Panel {
    pub(super) visible: bool,
    state: Option<Layouts>,
    pending: Option<Receiver<Reply>>,
    save_only: bool,
    saving: bool,
    select_suggestion: bool,
    refocus: bool,
    review: Option<Review>,
    pair: Option<PairIntent>,
    notice: String,
    name: String,
    left: usize,
}

fn perform(state: &mut Layouts, task: Task) -> Result<&'static str, String> {
    match task {
        Task::Load => {
            state.refresh()?;
            Ok("Refreshed windows.")
        }
        Task::Save(name) => {
            state.save(&name)?;
            Ok("Saved layout.")
        }
        Task::Delete(index) => {
            state.remove(index)?;
            Ok("Removed layout.")
        }
        Task::Apply(plan) => {
            state.execute(&plan)?;
            Ok("Verified window positions.")
        }
    }
}

impl Panel {
    pub(super) fn open(&mut self, ui: &egui::Ui, app: &Launcher) {
        self.visible = true;
        self.pair = None;
        self.save_only = false;
        self.select_suggestion = false;
        self.refocus = false;
        self.review = None;
        self.task(ui.ctx(), app, Task::Load);
    }
    pub(super) fn open_pair(
        &mut self,
        ui: &egui::Ui,
        app: &Launcher,
        request: Option<(Origin, PairRequest)>,
    ) {
        self.open(ui, app);
        self.pair = Some(match request {
            Some((origin, request)) => PairIntent::FromOrigin(origin, request),
            None => PairIntent::Manual,
        });
        ui.ctx().request_repaint();
    }

    fn prepare_pair(&mut self, current: Option<&Origin>, gap: i64) {
        if matches!(&self.review,Some(Review::Move(_,Some(origin))) if Some(origin)!=current) {
            self.review = None;
            self.notice = MANUAL.into();
        }
        let Some(intent) = self.pair.take() else {
            return;
        };
        let Some(state) = &self.state else { return };
        if let PairIntent::FromOrigin(owner, request) = intent
            && Some(&owner) == current
            && let Ok(plan) = state.pair_with_current(&request, gap)
        {
            self.review = Some(Review::Move(plan, Some(owner)));
            self.notice.clear();
        } else {
            self.notice = MANUAL.into();
        }
    }

    pub(super) fn open_save(&mut self, ui: &egui::Ui, app: &Launcher) {
        self.open(ui, app);
        self.save_only = true;
        self.select_suggestion = true;
    }

    pub(super) fn cancel_review(&mut self) {
        self.review = None;
    }

    pub(super) fn back(&mut self) {
        if self.pending.is_none() && self.review.take().is_none() {
            self.visible = false;
        }
    }
    fn receive(&mut self, state: Option<Layouts>, result: Result<&'static str, String>) {
        let saved = std::mem::take(&mut self.saving);
        if saved && result.is_ok() && self.save_only {
            self.visible = false;
        }
        if let Some(s) = &state {
            if saved && result.is_err() {
                self.refocus = true;
            } else {
                self.name = s.suggest();
            }
            let rows = s.windows();
            if !rows.iter().any(|(index, _)| *index == self.left) {
                self.left = rows.first().map_or(0, |r| r.0);
            }
        }
        self.state = state;
        self.notice = result.map_or_else(|e| e, str::to_owned);
    }
    fn task(&mut self, ctx: &egui::Context, app: &Launcher, task: Task) {
        if self.pending.is_some() {
            return;
        }
        self.review = None;
        self.saving = matches!(&task, Task::Save(_));
        let mut state = self.state.take();
        if app.demo {
            let mut state = state.unwrap_or_else(Layouts::demo);
            let msg = perform(&mut state, task);
            self.receive(Some(state), msg);
            return;
        }
        let config = app.home.join("config");
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("silex-layouts".into())
            .spawn(move || {
                let loading = matches!(&task, Task::Load);
                let result = if let Some(model) = &mut state {
                    perform(model, task)
                } else if matches!(task, Task::Load) {
                    Layouts::open(&config).map(|model| {
                        state = Some(model);
                        "Loaded eligible windows."
                    })
                } else {
                    Err("Refresh first.".into())
                };
                if result.is_err() && loading {
                    // A failed refresh cannot authorize a new pair from an old snapshot.
                    state = None;
                }
                let _ = tx.send((state, result));
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.notice = "Cannot start window worker.".into(),
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &Launcher, current: Option<&Origin>) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((state, note)) => {
                    self.pending = None;
                    self.receive(state, note);
                }
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking window positions…");
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.notice = "Request interrupted. Refresh to verify positions.".into();
                }
            }
        }
        if !self.visible {
            ui.ctx().request_repaint();
            return;
        }
        let gap = app
            .options
            .get("window_gaps")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or_default();
        self.prepare_pair(current, gap);
        if self.review.is_some() {
            // Return can otherwise activate a focused Back or Cancel button.
            // An explicit pointer action confirms a review. Escape still
            // dismisses it through the parent panel.
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            ..
                        }
                    )
                });
            });
        }
        let mut task = None;
        ui.horizontal(|ui| {
            if ui.button("‹ Back").clicked() {
                self.back();
            }
            ui.heading(if self.save_only {
                "Save Window Layout"
            } else {
                "Window Layouts"
            });
            if app.demo {
                ui.weak("Demo · in memory only");
            }
            if self.review.is_none() && ui.button("Refresh").clicked() {
                task = Some(Task::Load);
            }
        });
        if !self.visible {
            return;
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if let Some(state) = &self.state {
            let mut review = None;
            let mut cancel = false;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(current) = &self.review {
                    match current {
                        Review::Delete(i, name) => {
                            ui.label(format!(
                                "Remove saved layout “{name}”? This leaves your windows in place."
                            ));
                            if ui.button("Remove layout").clicked_by(egui::PointerButton::Primary) {
                                task = Some(Task::Delete(*i));
                            }
                        }
                        Review::Move(plan,_) => {
                            let lines = plan.lines();
                            ui.heading("Review placements");
                            for line in &lines { ui.label(line); }
                            ui.label(format!(
                                "{} unchanged · {} missing · {} fixed",
                                plan.unchanged, plan.missing, plan.fixed
                            ));
                            if !lines.is_empty()
                                && ui.button("Apply positions").clicked_by(egui::PointerButton::Primary)
                            {
                                task = Some(Task::Apply(plan.clone()));
                            }
                        }
                    }
                    cancel = ui.button("Cancel").clicked();
                    return;
                }
                let choices = state.windows();
                ui.label(format!(
                    "Save the first {} eligible windows · {} skipped",
                    choices.len().min(8), state.skipped()
                ));
                ui.weak(state.capture_summary());
                ui.weak("Saved layouts contain app names, bundle IDs and positions. Window titles stay out of the file.");
                ui.horizontal(|ui| {
                    let save = edit_name(
                        ui, &mut self.name, &mut self.select_suggestion, &mut self.refocus
                    );
                    let clicked = ui.add_enabled(
                        !choices.is_empty(), egui::Button::new("Save layout")
                    ).clicked();
                    if !choices.is_empty() && (save || clicked) {
                        task = Some(Task::Save(self.name.clone()));
                    }
                });
                if self.save_only { return; }
                let mut plan = None;
                for (i, name) in state.names().into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Review…").clicked() { plan = Some(state.preview(i)); }
                        if ui.button("Remove…").clicked() {
                            review = Some(Review::Delete(i, name.clone()));
                        }
                        ui.label(name);
                    });
                }
                if state.can_restore() && ui.button("Restore previous group…").clicked() {
                    plan = Some(state.restore());
                }
                ui.separator();
                ui.heading("Pair windows");
                ui.weak("Select a left window, then choose a second window for the right half.");
                for (idx, label) in choices {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.left, idx, label);
                        if idx != self.left && ui.button("Pair on right…").clicked() {
                            plan = Some(state.pair(self.left, idx, gap));
                        }
                    });
                }
                if let Some(result) = plan {
                    match result {
                        Ok(p) => review = Some(Review::Move(p,None)),
                        Err(e) => self.notice = e
                    }
                }
            });
            if cancel {
                self.review = None;
            }
            if review.is_some() {
                self.review = review;
                self.notice.clear();
            }
        }
        if let Some(task) = task {
            self.task(ui.ctx(), app, task);
        }
    }
}

/// Return requests a save only from the focused editor. Layout application
/// and deletion remain separate, pointer-confirmed reviews.
fn edit_name(ui: &mut egui::Ui, name: &mut String, select: &mut bool, refocus: &mut bool) -> bool {
    use egui::text::{CCursor, CCursorRange};
    let id = ui.id().with("window-layout-name");
    let select = std::mem::take(select);
    if std::mem::take(refocus) || select {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if select {
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(name.chars().count()),
        )));
        state.store(ui.ctx(), id);
    }
    let save = ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
    if ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Backspace))
    {
        name.clear();
    }
    let edit = ui.add(
        egui::TextEdit::singleline(name)
            .id(id)
            .hint_text("Layout name")
            .char_limit(48),
    );
    if edit.changed() {
        name.retain(|ch| !ch.is_control());
        name.truncate(name.floor_char_boundary(48));
    }
    save
}

#[test]
fn demo_review_cancels_or_applies_without_workers() {
    let app = Launcher::new(Default::default(), true);
    let mut panel = Panel::default();
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            panel.open(ui, &app);
            panel.show(ui, &app, None);
        });
    });
    panel.task(&ctx, &app, Task::Save("Work".into()));
    let pair = panel.state.as_ref().unwrap().pair(0, 1, 10).unwrap();
    panel.review = Some(Review::Move(pair.clone(), None));
    panel.back();
    assert!(panel.visible && panel.review.is_none());
    panel.task(&ctx, &app, Task::Apply(pair));
    let state = panel.state.as_ref().unwrap();
    assert!(state.can_restore());
    assert_eq!(state.names(), ["Work"]);
    assert!(panel.pending.is_none());
    panel.back();
    assert!(!panel.visible);
}

#[test]
fn switch_window_save_shortcut_selects_the_suggestion_and_retains_rejected_drafts() {
    use egui::{Event, Modifiers as M};
    let ctx = egui::Context::default();
    let mut app = Launcher::new(Default::default(), true);
    app.set_mode("windows").unwrap();
    let mut browser = BrowserPanel::default();
    let mut frame = |panel: &mut BrowserPanel, events: Vec<Event>| {
        let modifiers = events
            .iter()
            .find_map(|event| match event {
                Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        let result = ctx.run(
            egui::RawInput {
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            },
        );
        assert!(result.platform_output.commands.is_empty());
        assert!(panel.job.is_none() && panel.layouts.pending.is_none());
    };
    let key = |key, modifiers| {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            })
            .to_vec()
    };
    frame(&mut browser, key(Key::S, M::SHIFT | M::COMMAND));
    assert!(!browser.layouts.visible);
    frame(&mut browser, key(Key::S, M::COMMAND));
    assert!(browser.layouts.visible && browser.layouts.save_only);
    assert_eq!(browser.layouts.name, "Terminal + Safari + 1");
    frame(&mut browser, key(Key::Backspace, M::NONE));
    assert!(browser.layouts.name.is_empty());
    frame(&mut browser, key(Key::Enter, M::NONE));
    assert!(browser.layouts.visible && browser.layouts.name.is_empty());
    frame(&mut browser, vec![Event::Text("Coding".into())]);
    frame(&mut browser, key(Key::Enter, M::NONE));
    assert!(!browser.layouts.visible);
    assert_eq!(browser.layouts.state.as_ref().unwrap().names(), ["Coding"]);
    frame(&mut browser, key(Key::S, M::COMMAND));
    frame(&mut browser, vec![Event::Text("coding".into())]);
    frame(&mut browser, key(Key::Enter, M::NONE));
    assert!(browser.layouts.visible && browser.layouts.notice.contains("already taken"));
    assert_eq!(browser.layouts.name, "coding");
    frame(&mut browser, key(Key::Backspace, M::COMMAND));
    frame(&mut browser, vec![Event::Paste("旅".repeat(20))]);
    assert_eq!(browser.layouts.name, "旅".repeat(16));
    assert!(browser.back());
    assert_eq!(browser.layouts.state.as_ref().unwrap().names(), ["Coding"]);
    assert!(!browser.layouts.visible);
}

#[test]
fn pair_with_current_never_applies_on_return_or_reuses_a_later_summon() {
    let ctx = egui::Context::default();
    let mut app = Launcher::new(Default::default(), true);
    app.set_mode("windows").unwrap();
    let mut panel = BrowserPanel::default();
    let mut frame = |panel: &mut BrowserPanel, key: Option<Key>, modifiers| {
        let events = key
            .map(|key| {
                [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .to_vec()
            })
            .unwrap_or_default();
        let output = ctx.run(
            egui::RawInput {
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &mut app));
            },
        );
        assert!(panel.layouts.pending.is_none() && panel.job.is_none());
        assert!(output.platform_output.commands.is_empty());
    };
    let none = egui::Modifiers::NONE;
    frame(&mut panel, None, none);
    panel.selected = 1;
    frame(&mut panel, Some(Key::J), egui::Modifiers::COMMAND);
    frame(&mut panel, None, none);
    assert!(matches!(
        &panel.layouts.review,
        Some(Review::Move(_, Some(_)))
    ));
    for modifiers in [none, egui::Modifiers::COMMAND, none] {
        frame(&mut panel, Some(Key::Enter), modifiers);
        assert!(!panel.layouts.state.as_ref().unwrap().can_restore());
        assert!(matches!(
            panel.layouts.review,
            Some(Review::Move(_, Some(_)))
        ));
    }
    panel.window_origin.as_mut().unwrap().0 += 1;
    frame(&mut panel, None, none);
    assert!(panel.layouts.review.is_none());
    assert_eq!(panel.layouts.notice, MANUAL);
    assert!(panel.back());
    assert!(!panel.layouts.visible);
    panel.window_origin = None;
    frame(&mut panel, Some(Key::J), egui::Modifiers::COMMAND);
    frame(&mut panel, None, none);
    assert!(panel.layouts.visible && panel.layouts.review.is_none());
    assert_eq!(panel.layouts.notice, MANUAL);
    assert!(!panel.layouts.state.as_ref().unwrap().can_restore());
}
