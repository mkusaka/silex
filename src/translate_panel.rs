//! Side-by-side translation with submission limited to an explicit click.
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const MINT: Color32 = Color32::from_rgb(155, 220, 204);
const AMBER: Color32 = Color32::from_rgb(255, 200, 115);
const MAX_TEXT: usize = 4800;
const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Detect language"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("nl", "Dutch"),
    ("ca", "Catalan"),
    ("sv", "Swedish"),
    ("pl", "Polish"),
    ("uk", "Ukrainian"),
    ("ru", "Russian"),
    ("el", "Greek"),
    ("tr", "Turkish"),
    ("ar", "Arabic"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("vi", "Vietnamese"),
    ("th", "Thai"),
    ("id", "Indonesian"),
];

#[derive(Debug)]
struct Reply {
    text: String,
    detected: Option<String>,
}

fn decode(raw: &str) -> Result<Reply, String> {
    let error = "Unexpected translation response.";
    let data: Value = serde_json::from_str(raw).map_err(|_| error)?;
    let text = data["translation"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(error)?;
    Ok(Reply {
        text: text.into(),
        detected: data["detected"].as_str().map(str::to_owned),
    })
}

pub struct TranslatePanel {
    source: usize,
    target: usize,
    input: String,
    pending: Option<Receiver<Result<Reply, String>>>,
    result: Option<Result<Reply, String>>,
}

impl Default for TranslatePanel {
    fn default() -> Self {
        Self {
            source: 0,
            target: 2,
            input: String::new(),
            pending: None,
            result: None,
        }
    }
}

impl TranslatePanel {
    fn ready(&self) -> bool {
        self.pending.is_none()
            && self.source != self.target
            && self.input.len() <= MAX_TEXT
            && !self.input.contains('\0')
            && !self.input.trim().is_empty()
    }

    fn request(
        &mut self,
        ctx: &egui::Context,
        send: impl FnOnce(&str, &str, &str) -> Result<String, String> + Send + 'static,
    ) {
        if !self.ready() {
            return;
        }
        let source = LANGUAGES[self.source].0;
        let target = LANGUAGES[self.target].0;
        let text = self.input.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        self.result = None;
        match std::thread::Builder::new()
            .name("silex-translation".into())
            .spawn(move || {
                let reply = send(source, target, &text).and_then(|s| decode(&s));
                let _ = tx.send(reply);
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.result = Some(Err("Could not start the translation worker.".into())),
        }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        self.result = Some(match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Translation worker stopped. Try again.".into()),
        });
        self.pending = None;
    }

    fn swap(&mut self) {
        if self.source == 0 || self.pending.is_some() {
            return;
        }
        std::mem::swap(&mut self.source, &mut self.target);
        if let Some(Ok(reply)) = self.result.take() {
            self.input = reply.text;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &silex::Launcher) {
        self.draw(ui, app.demo);
    }

    fn draw(&mut self, ui: &mut egui::Ui, demo: bool) {
        ui.heading("Translate");
        if demo {
            ui.colored_label(AMBER, "Demo · offline sample");
            ui.add_space(8.);
            ui.columns(2, |cols| {
                cols[0].strong("English");
                cols[0].label("See you tomorrow at the station.");
                cols[1].strong("Spanish");
                cols[1].colored_label(MINT, "Nos vemos mañana en la estación.");
            });
            return;
        }
        self.poll();
        let busy = self.pending.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            let before = (self.source, self.target);
            ui.horizontal_wrapped(|ui| {
                picker(ui, "From", &mut self.source, 0);
                if ui
                    .add_enabled(self.source != 0, egui::Button::new("Swap"))
                    .clicked()
                {
                    self.swap();
                }
                picker(ui, "To", &mut self.target, 1);
                if ui.button("Clear").clicked() {
                    self.input.clear();
                    self.result = None;
                }
            });
            if before != (self.source, self.target) {
                self.result = None;
            }
        });
        ui.add_space(6.);
        let height = (ui.available_height() - 95.).clamp(65., 260.);
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("translation-input")
                .max_height(height)
                .show(&mut cols[0], |ui| {
                    let editor = egui::TextEdit::multiline(&mut self.input)
                        .hint_text("Enter text to translate…")
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(0., height - 6.));
                    if ui.add_enabled(!busy, editor).changed() {
                        self.result = None;
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt("translation-output")
                .max_height(height)
                .show(&mut cols[1], |ui| {
                    if busy {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Translating…");
                        });
                    } else {
                        match &self.result {
                            Some(Ok(reply)) => {
                                ui.add(
                                    egui::Label::new(RichText::new(&reply.text).color(MINT))
                                        .wrap()
                                        .selectable(true),
                                );
                            }
                            Some(Err(message)) => {
                                ui.colored_label(AMBER, message);
                            }
                            None => {
                                ui.weak("Translation");
                            }
                        }
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.ready(), egui::Button::new("Translate with Google"))
                .clicked()
            {
                self.request(ui.ctx(), silex::translate::google);
            }
            let count = format!("{} / {MAX_TEXT} bytes", self.input.len());
            if self.input.len() > MAX_TEXT {
                ui.colored_label(AMBER, count);
            } else {
                ui.weak(count);
            }
            if self.source == self.target {
                ui.colored_label(AMBER, "Choose different languages.");
            } else if self.input.contains('\0') {
                ui.colored_label(AMBER, "Remove NUL characters.");
            }
            if let Some(Ok(reply)) = &self.result {
                if self.source == 0
                    && let Some(code) = &reply.detected
                {
                    let name = LANGUAGES
                        .iter()
                        .find(|(c, _)| c == code)
                        .map_or(code.as_str(), |p| p.1);
                    ui.weak(format!("Detected {name}"));
                }
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(reply.text.clone());
                }
            }
        });
        ui.weak("Translating sends this text to Google. Avoid confidential text.");
    }
}

fn picker(ui: &mut egui::Ui, label: &str, selected: &mut usize, first: usize) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .selected_text(LANGUAGES[*selected].1)
        .width(135.)
        .show_ui(ui, |ui| {
            for (index, (_, name)) in LANGUAGES.iter().enumerate().skip(first) {
                ui.selectable_value(selected, index, *name);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_entry_and_demo_are_offline() {
        let ctx = egui::Context::default();
        let mut panel = TranslatePanel {
            input: "Hello".into(),
            ..Default::default()
        };
        for demo in [false, true] {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui, demo));
            });
            assert!(!output.shapes.is_empty());
            assert!(panel.pending.is_none() && panel.result.is_none());
        }
        assert_eq!(panel.input, "Hello");
    }

    #[test]
    fn byte_limit_and_language_validation() {
        let mut panel = TranslatePanel::default();
        for input in [" ".into(), "\0".into(), "あ".repeat(1601)] {
            panel.input = input;
            assert!(!panel.ready());
        }
        panel.input = "あ".repeat(1600);
        assert!(panel.ready());
        panel.source = panel.target;
        assert!(!panel.ready());
    }

    #[test]
    fn explicit_worker_and_swap() {
        let ctx = egui::Context::default();
        let mut panel = TranslatePanel {
            source: 1,
            input: "Hello".into(),
            ..Default::default()
        };
        panel.request(&ctx, |source, target, text| {
            assert_eq!((source, target, text), ("en", "es", "Hello"));
            Ok(r#"{"translation":"Hola","detected":"en"}"#.into())
        });
        assert!(!panel.ready());
        panel.request(&ctx, |_, _, _| panic!("duplicate submit"));
        let rx = panel.pending.take().unwrap();
        panel.result = Some(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap());
        panel.swap();
        assert_eq!(panel.input, "Hola");
        assert_eq!((panel.source, panel.target), (2, 1));
        assert!(panel.result.is_none());
    }

    #[test]
    fn failure_states() {
        let mut panel = TranslatePanel::default();
        let (tx, rx) = mpsc::sync_channel(1);
        panel.pending = Some(rx);
        panel.poll();
        assert!(panel.pending.is_some());
        tx.send(decode("{}")).unwrap();
        panel.poll();
        assert!(matches!(panel.result, Some(Err(_))));
        let (tx, rx) = mpsc::sync_channel(1);
        panel.pending = Some(rx);
        drop(tx);
        panel.poll();
        assert!(matches!(panel.result, Some(Err(_))));
    }
}
