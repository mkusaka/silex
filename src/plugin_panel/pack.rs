//! Schema 1 execution starts only after reviewing a concrete expansion.
use eframe::egui;
use silex::{
    Launcher,
    extensions::{Command, Inputs},
    services::Cancel,
};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Duration,
};

pub(super) struct PackPanel {
    command: Command,
    speed: super::speed::Speed,
    input: Inputs,
    pending: Option<Receiver<Result<String, String>>>,
    stop: Cancel,
    output: String,
}
impl Drop for PackPanel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}
impl PackPanel {
    pub(super) fn new(command: Command) -> Self {
        Self {
            command,
            speed: Default::default(),
            input: Inputs::default(),
            pending: None,
            stop: Cancel::default(),
            output: String::new(),
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if app.demo {
            return;
        }
        if let Some(tool) = &self.command.speed {
            self.speed.show(ui, tool);
            return;
        }
        ui.heading(&self.command.title);
        ui.weak(format!("{} · {}", self.command.target, self.command.mode));
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(res) => self.output = res.unwrap_or_else(|e| e),
                Err(TryRecvError::Disconnected) => self.output = "Command worker stopped.".into(),
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    if ui.button("Cancel").clicked() {
                        self.stop.store(true, Ordering::Relaxed)
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(60));
                    return;
                }
            }
            self.pending = None;
        }
        egui::ScrollArea::vertical().show(ui,|ui|{
            if self.command.argument.is_some(){
                ui.label(if self.command.optional{"Optional argument"}else{"Argument"});
                ui.add(egui::TextEdit::singleline(&mut self.input.argument).hint_text(&self.command.placeholder).char_limit(16384));
            }
            for (name,label,value) in [("selection","Selected text",&mut self.input.selection),("clipboard","Clipboard text",&mut self.input.clipboard)]{
                if self.command.requires(name){
                    ui.label(label);
                    ui.add(egui::TextEdit::multiline(value).desired_rows(3).hint_text("Paste only the text you want to share.").char_limit(16384));
                }
            }
            match self.command.plan(&app.home,&self.input){
                Err(e)=>{ui.label(e);}
                Ok(plan)=>{
                    ui.separator();
                    let button=match self.command.target.as_str(){
                        "prompt"=>"Send to provider",
                        "url"=>"Open URL",
                        _=>{ui.strong("This program runs with your account’s permissions. Review every argument before running it.");"Run command"}
                    };
                    ui.monospace(plan.preview());
                    if ui.button(button).clicked(){
                        let (tx,rx)=mpsc::sync_channel(1);
                        self.pending=Some(rx);
                        self.output.clear();
                        self.stop=Cancel::default();
                        let stop=self.stop.clone();
                        std::thread::spawn(move||{
                            let result=plan.run(&stop).map(|s|if s.is_empty(){"Done".to_owned()}else{s});
                            let _=tx.send(result);
                        });
                        ui.ctx().request_repaint();
                    }
                }
            }
            if !self.output.is_empty(){
                ui.separator();
                if ui.button("Copy result").clicked(){ui.ctx().copy_text(self.output.clone())}
                ui.label(&self.output);
            }
        });
    }
}
