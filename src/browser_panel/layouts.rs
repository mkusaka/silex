//! Window placement is always reviewed in a separate panel. Selecting a
//! Switch Window result continues to mean focus, never placement.
use super::*;
use silex::windows::layouts::{Layouts, Preview};

enum Task {
    Load,
    Save(String),
    Delete(usize),
    Apply(Preview),
}
enum Review {
    Delete(usize, String),
    Move(Preview),
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) visible: bool,
    state: Option<Layouts>,
    pending: Option<Receiver<(Option<Layouts>, String)>>,
    review: Option<Review>,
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
        self.review = None;
        self.task(ui.ctx(), app, Task::Load);
    }
    pub(super) fn back(&mut self) {
        if self.pending.is_none() && self.review.take().is_none() {
            self.visible = false;
        }
    }
    fn receive(&mut self, state: Option<Layouts>, notice: String) {
        if let Some(s) = &state {
            self.name = s.suggest();
            let rows = s.windows();
            if !rows.iter().any(|(index, _)| *index == self.left) {
                self.left = rows.first().map_or(0, |r| r.0);
            }
        }
        self.state = state;
        self.notice = notice;
    }
    fn task(&mut self, ctx: &egui::Context, app: &Launcher, task: Task) {
        if self.pending.is_some() {
            return;
        }
        self.review = None;
        let mut state = self.state.take();
        if app.demo {
            let mut state = state.unwrap_or_else(Layouts::demo);
            let msg = perform(&mut state, task).map_or_else(|e| e, str::to_owned);
            self.receive(Some(state), msg);
            return;
        }
        let config = app.home.join("config");
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("silex-layouts".into())
            .spawn(move || {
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
                let _ = tx.send((state, result.map_or_else(|e| e, str::to_owned)));
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.notice = "Cannot start window worker.".into(),
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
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
        let mut task = None;
        ui.horizontal(|ui| {
            if ui.button("‹ Back").clicked() {
                self.back();
            }
            ui.heading("Window Layouts");
            if app.demo {
                ui.weak("Demo · in memory only");
            }
            if self.review.is_none() && ui.button("Refresh").clicked() {
                task = Some(Task::Load);
            }
        });
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if let Some(state) = &self.state {
            let mut review = None;
            let mut cancel = false;
            egui::ScrollArea::vertical().show(ui,|ui|{
                if let Some(current)=&self.review{
                    match current{
                        Review::Delete(i,name)=>{
                            ui.label(format!("Remove saved layout “{name}”? This leaves your windows in place."));
                            if ui.button("Remove layout").clicked_by(egui::PointerButton::Primary){task=Some(Task::Delete(*i));}
                        }
                        Review::Move(plan)=>{
                            let lines=plan.lines();
                            ui.heading("Review placements");
                            for line in &lines{ui.label(line);}
                            ui.label(format!("{} unchanged · {} missing · {} fixed",plan.unchanged,plan.missing,plan.fixed));
                            if !lines.is_empty()&&ui.button("Apply positions").clicked_by(egui::PointerButton::Primary){task=Some(Task::Apply(plan.clone()));}
                        }
                    }
                    cancel=ui.button("Cancel").clicked();
                    return;
                }
                let choices=state.windows();
                ui.label(format!("Save the first {} eligible windows · {} skipped",choices.len().min(8),state.skipped()));
                ui.weak("Saved layouts contain app names, bundle IDs and positions. Window titles stay out of the file.");
                ui.horizontal(|ui|{
                    let edit=ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Layout name").char_limit(48));
                    if ui.add_enabled(!choices.is_empty(),egui::Button::new("Save layout")).clicked() || (edit.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter))){
                        task=Some(Task::Save(self.name.clone()));
                    }
                });
                let mut plan=None;
                for (i,name) in state.names().into_iter().enumerate(){
                    ui.horizontal(|ui|{
                        if ui.button("Review…").clicked(){plan=Some(state.preview(i));}
                        if ui.button("Remove…").clicked(){review=Some(Review::Delete(i,name.clone()));}
                        ui.label(name);
                    });
                }
                if state.can_restore()&&ui.button("Restore previous group…").clicked(){plan=Some(state.restore());}
                ui.separator();
                ui.heading("Pair windows");
                ui.weak("Select a left window, then choose a second window for the right half.");
                let gap=app.options.get("window_gaps").and_then(serde_json::Value::as_i64).unwrap_or_default();
                for (idx,label) in choices{
                    ui.horizontal(|ui|{
                        ui.radio_value(&mut self.left,idx,label);
                        if idx!=self.left&&ui.button("Pair on right…").clicked(){plan=Some(state.pair(self.left,idx,gap));}
                    });
                }
                if let Some(result)=plan{
                    match result{
                        Ok(p)=>review=Some(Review::Move(p)),
                        Err(e)=>self.notice=e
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

#[test]
fn demo_review_cancels_or_applies_without_workers() {
    let app = Launcher::new(Default::default(), true);
    let mut panel = Panel::default();
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            panel.open(ui, &app);
            panel.show(ui, &app);
        });
    });
    panel.task(&ctx, &app, Task::Save("Work".into()));
    let pair = panel.state.as_ref().unwrap().pair(0, 1, 10).unwrap();
    panel.review = Some(Review::Move(pair.clone()));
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
