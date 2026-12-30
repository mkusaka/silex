use super::{Panel, egui};
use silex::scripts::Script;
use std::sync::mpsc::{self, Receiver};
pub(super) struct ScriptUi {
    item: Script,
    argument: String,
    preview: bool,
    output: String,
    rx: Option<Receiver<Result<String, String>>>,
}
impl ScriptUi {
    pub(super) fn review(item: Script) -> Self {
        Self {
            item,
            argument: String::new(),
            preview: false,
            output: String::new(),
            rx: None,
        }
    }
}
impl Panel {
    pub(super) fn clear_script_preview(&mut self) {
        if self.script.as_ref().is_some_and(|s| s.preview) {
            self.script = None;
        }
    }
    pub(super) fn preview_script(&mut self, scene: &silex::dev_session::Scene) {
        if self.script.as_ref().is_some_and(|s| !s.preview) {
            return;
        }
        self.script = scene.script.as_ref().and_then(|key| {
            let row = self.app.preference_rows().iter().find(|r| &r.key == key)?;
            let silex::Action::Script(item) = &row.action else {
                return None;
            };
            let mut state = ScriptUi::review((**item).clone());
            state.preview = true;
            if state.item.argument.is_some() {
                state.argument.clone_from(&scene.view.query);
            }
            Some(state)
        });
    }
    pub(super) fn script_tick(&mut self, ctx: &egui::Context, esc: bool) -> bool {
        let Some(state) = &mut self.script else {
            return false;
        };
        if let Some(rx) = &state.rx {
            match rx.try_recv() {
                Ok(result) => {
                    state.output = result.unwrap_or_else(|e| e);
                    state.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    state.output = "Script interrupted".into();
                    state.rx = None;
                }
                _ => {}
            }
        }
        let mut leave = esc && state.rx.is_none();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(&state.item.title);
            ui.monospace(&state.item.file);
            ui.label(&state.item.description);
            ui.add_space(8.);
            if self.app.demo {
                ui.label("Demo preview. This command has no executable script.");
            } else if state.preview {
                ui.label("Automation preview. Open the script from search to run it.");
            } else {
                ui.label("This script runs with your user permissions. Run only code you trust.");
            }
            if let Some(label) = &state.item.argument {
                ui.label(label);
                ui.text_edit_singleline(&mut state.argument);
            }
            if state.rx.is_some() {
                ui.spinner();
                return;
            }
            ui.horizontal(|ui| {
                if ui.button("Back").clicked() {
                    leave = true;
                }
                if ui
                    .add_enabled(
                        !self.app.demo && !state.preview,
                        egui::Button::new("Run script"),
                    )
                    .clicked()
                {
                    let script = state.item.clone();
                    let arg = state.argument.clone();
                    let (tx, rx) = mpsc::sync_channel(1);
                    state.rx = Some(rx);
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(script.run(&arg));
                        ctx.request_repaint();
                    });
                }
                if !state.output.is_empty() && ui.button("Copy output").clicked() {
                    ctx.copy_text(state.output.clone())
                }
            });
            egui::ScrollArea::vertical().show(ui, |ui| ui.monospace(&state.output));
        });
        if leave {
            if state.preview {
                self.app.options.remove("_dev_script");
            }
            self.script = None;
        }
        true
    }
}
