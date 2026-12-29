use super::{Panel, egui};
use silex::scripts::Script;
use std::sync::mpsc::{self, Receiver};
pub(super) struct ScriptUi {
    item: Script,
    argument: String,
    output: String,
    rx: Option<Receiver<Result<String, String>>>,
}
impl ScriptUi {
    pub(super) fn review(item: Script) -> Self {
        Self {
            item,
            argument: String::new(),
            output: String::new(),
            rx: None,
        }
    }
}
impl Panel {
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
            ui.label("This script runs with your user permissions. Run only code you trust.");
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
                    .add_enabled(!self.app.demo, egui::Button::new("Run script"))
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
            self.script = None;
        }
        true
    }
}
