//! Side-by-side translation with submission limited to an explicit click.
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use silex::services::{Cancel, Provider};
use std::sync::atomic::Ordering;

#[derive(Default)]
struct Stop(Cancel);
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn prompt(source: &str, target: &str, text: &str) -> String {
    let name = |code: &str| {
        LANGUAGES
            .iter()
            .find(|p| p.0 == code)
            .map_or("unknown", |p| p.1)
    };
    let from = if source == "auto" {
        String::new()
    } else {
        format!(" from {}", name(source))
    };
    format!(
        "Translate the text below{from} into {}. Return only the translation. Preserve line breaks and formatting. Do not add notes or quotation marks.\n\n{text}",
        name(target)
    )
}
fn clean(raw: &str) -> &str {
    let text = raw.trim();
    if let Some((opening, body)) = text.split_once('\n')
        && let Some((content, closing)) = body.rsplit_once('\n')
    {
        let ticks = opening.len() - opening.trim_start_matches('`').len();
        let end = |line: &str| line.trim().len() >= ticks && line.trim().bytes().all(|b| b == b'`');
        if ticks >= 3
            && !opening[ticks..].contains('`')
            && end(closing)
            && !content.lines().any(end)
        {
            return content.trim();
        }
    }
    text.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(text)
}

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
    demo_input: String,
    demo_editing: bool,
    stop: Stop,
    loaded: bool,
    locked: bool,
    only: bool,
    provider: Option<Provider>,
    source: usize,
    target: usize,
    input: String,
    pending: Option<Receiver<Result<Reply, String>>>,
    result: Option<Result<Reply, String>>,
}

impl Default for TranslatePanel {
    fn default() -> Self {
        Self {
            demo_input: String::new(),
            demo_editing: false,
            source: 0,
            stop: Stop::default(),
            loaded: false,
            locked: false,
            only: false,
            provider: None,
            target: 2,
            input: String::new(),
            pending: None,
            result: None,
        }
    }
}

impl TranslatePanel {
    /// Navigation supplies text only. Keep the language preferences, while
    /// cancelling any reply that belongs to an older input.
    pub(crate) fn navigation_query(&mut self, app: &silex::Launcher, query: String) {
        self.stop = Stop::default();
        self.pending = None;
        self.result = None;
        if app.demo {
            self.demo_editing = true;
            self.demo_input = query;
        } else {
            self.input = query;
        }
    }

    fn restore(&mut self, path: &std::path::Path) {
        use std::io::Read;
        let mut raw = String::new();
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Ok(m) if m.is_file() && m.len() <= 256 => {
                let _ = std::fs::File::open(path)
                    .and_then(|f| f.take(257).read_to_string(&mut raw))
                    .map_err(|_| raw.clear());
            }
            _ => (),
        }
        self.only = true;
        self.locked = true;
        let line = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .unwrap_or(&raw);
        if line.contains(['\r', '\n']) || raw.len() > 256 {
            return;
        }
        let parts = line.split('\t').collect::<Vec<_>>();
        if let ["v1", from, to] | ["v1", from, to, "opencode-only"] = parts.as_slice() {
            self.only = parts.len() == 4;
            self.locked = false;
            if let Some(n) = LANGUAGES.iter().position(|p| p.0 == *from) {
                self.source = n;
            }
            if let Some(n) = LANGUAGES
                .iter()
                .position(|p| p.0 == *to)
                .filter(|n| *n != 0)
            {
                self.target = n;
            }
        }
    }
    fn record(&self) -> String {
        format!(
            "v1\t{}\t{}{}\n",
            LANGUAGES[self.source].0,
            LANGUAGES[self.target].0,
            if self.only { "\topencode-only" } else { "" }
        )
    }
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

    pub fn show(&mut self, ui: &mut egui::Ui, app: &mut silex::Launcher) {
        if !app.demo && !self.loaded {
            self.loaded = true;
            self.restore(&app.home.join("share/translator.tsv"));
            self.provider = Provider::configured(&app.home, &app.options)
                .ok()
                .filter(|p| p.opencode || !p.model.is_empty());
        }
        if app.demo {
            if demo_panel(
                ui,
                &mut self.demo_input,
                &mut self.demo_editing,
                app.options
                    .get("_card")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ) {
                let _ = app.set_mode("root");
            }
            return;
        }
        let before = self.record();
        self.draw(ui, app.demo);
        let after = self.record();
        if !self.locked && before != after {
            let share = app.home.join("share");
            if silex::private_dir(&share)
                .and_then(|_| silex::save(&share.join("translator.tsv"), &after))
                .is_err()
            {
                self.result = Some(Err("Could not save language preferences.".into()));
            }
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui, demo: bool) {
        if demo {
            demo_panel(ui, &mut self.demo_input, &mut self.demo_editing, "");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Translate");
            if self.locked {
                ui.colored_label(
                    AMBER,
                    "Unreadable preferences · OpenCode only · Saving disabled",
                );
            } else {
                ui.add_enabled(
                    self.pending.is_none(),
                    egui::Checkbox::new(&mut self.only, "OpenCode only"),
                );
            }
            if self.only && !self.provider.as_ref().is_some_and(|p| p.opencode) {
                ui.weak("Configure OpenCode in Set Default AI Command Model.");
            }
        });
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
        let height = (ui.available_height() - 125.).clamp(65., 260.);
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("translation-input")
                .max_height(height)
                .show(&mut cols[0], |ui| {
                    let editor = egui::TextEdit::multiline(&mut self.input)
                        .hint_text("Enter text to translate…")
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(0., height - 6.));
                    let response = ui.add_enabled(!busy, editor);
                    crate::hotkeys::paint_preedit(ui, &response);
                    if response.changed() {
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
            if busy && ui.button("Cancel").clicked() {
                self.stop = Stop::default();
                self.pending = None;
                self.result = Some(Err("Cancelled".into()));
            }
            if let Some(p) = self.provider.clone().filter(|p| p.opencode || !self.only)
                && ui
                    .add_enabled(
                        self.ready(),
                        egui::Button::new(if p.opencode {
                            "Translate with OpenCode"
                        } else {
                            "Translate with AI"
                        }),
                    )
                    .clicked()
            {
                self.stop = Stop::default();
                let stop = self.stop.0.clone();
                self.request(ui.ctx(), move |source, target, text| {
                    let reply = p.ask(&[], &prompt(source, target, text), &stop)?;
                    Ok(serde_json::json!({"translation":clean(&reply)}).to_string())
                });
            }
            if ui
                .add_enabled(
                    self.ready() && !self.only,
                    egui::Button::new("Translate with Google"),
                )
                .clicked()
            {
                self.stop = Stop::default();
                let stop = self.stop.0.clone();
                self.request(ui.ctx(), move |s, t, text| {
                    silex::translate::google_cancelable(s, t, text, &stop)
                });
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
        if let Some(p) = &self.provider {
            ui.weak(format!("AI endpoint · {}", p.endpoint));
        }
        ui.weak("Only the selected provider receives your text. Avoid confidential information.");
    }
}

fn demo_spanish(text: &str) -> &'static str {
    match text.trim().to_lowercase().trim_end_matches(['!', '?', '.']) {
        "" => "",
        "hello" | "hi" => "Hola",
        "hello world" => "Hola, mundo",
        "how are you" => "¿Cómo estás?",
        "good morning" => "Buenos días",
        "good evening" | "good night" => "Buenas noches",
        "thank you" | "thanks" => "Gracias",
        "please" => "Por favor",
        "goodbye" => "Adiós",
        "where is the station" => "¿Dónde está la estación?",
        _ => "Offline sample · Try “hello”, “good morning” or “thank you”.",
    }
}
fn demo_panel(ui: &mut egui::Ui, input: &mut String, editing: &mut bool, card: &str) -> bool {
    use egui::{Align2, FontId, Stroke, vec2};
    let area = ui.max_rect().expand(8.);
    let sc = (area.width() / 750.)
        .min(area.height() / 460.)
        .clamp(0.55, 1.5);
    let point = |x: f32, y: f32| area.min + vec2(x * area.width() / 750., y * area.height() / 460.);
    let p = ui.painter().clone();
    let fg = Color32::from_rgb(226, 229, 235);
    let dim = Color32::from_rgb(174, 181, 190);
    let low = Color32::from_rgb(137, 143, 151);
    let stroke = Stroke::new(1.4_f32, dim);
    for y in [24., 32.] {
        p.line_segment([point(30., y), point(26., 28.)], stroke);
    }
    p.line_segment(
        [point(375., 56.), point(375., 416.)],
        Stroke::new(1_f32, Color32::from_gray(37)),
    );
    for (x, w, text) in [
        (187.5, 159., "English (Detected)"),
        (562.5, 95., "Spanish"),
        (375., 32., ""),
    ] {
        let r = egui::Rect::from_center_size(point(x, 28.), vec2(w, 32.) * sc);
        p.rect_filled(r, 6, Color32::from_gray(53));
        if text.is_empty() {
            p.line_segment([point(368., 28.), point(382., 28.)], stroke);
            for y in [22., 34.] {
                p.line_segment([point(376., y), point(382., 28.)], stroke);
            }
        } else {
            let center = r.left_center() + vec2(19., 0.) * sc;
            p.circle_stroke(center, 6. * sc, stroke);
            p.add(egui::Shape::ellipse_stroke(
                center,
                vec2(3., 6.) * sc,
                stroke,
            ));
            p.line_segment(
                [center - vec2(6., 0.) * sc, center + vec2(6., 0.) * sc],
                stroke,
            );
            p.text(
                r.center() + vec2(12., 0.) * sc,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(13.7 * sc),
                dim,
            );
        }
    }
    let (left, right) = match card {
        "translate-empty" => ("", ""),
        "translate-edit" => (
            "Saturday in Barcelona\n\nMeet me at the café near the station at nine.\nBring a notebook and a pencil.",
            "Sábado en Barcelona\n\nNos vemos a las nueve en la cafetería cerca de la estación.\nTrae un cuaderno y un lápiz.",
        ),
        "translate-long" => (
            "A day in Barcelona\n\n09:00 — Breakfast\nMeet me at the café near the station. Bring a notebook and a pencil.\n\n10:00 — Old town\nFollow the narrow streets to the cathedral. Look up at the balconies and sketch one you like.\n\n12:30 — Market\nPick up some bread, olives and fresh fruit for a picnic.\n\n14:00 — Lunch in the park\nFind a shady spot by the fountain.\n\n16:00 — Along the coast\nWalk to the beach and watch the boats come in.\n\nSee you at sunset!",
            "Un día en Barcelona\n\n09:00 — Desayuno\nNos vemos en la cafetería cerca de la estación. Trae un cuaderno y un lápiz.\n\n10:00 — Casco antiguo\nSigue las callejuelas hasta la catedral. Mira los balcones y dibuja uno que te guste.\n\n12:30 — Mercado\nCompra pan, aceitunas y fruta fresca para un pícnic.\n\n14:00 — Almuerzo en el parque\nBusca un sitio a la sombra junto a la fuente.\n\n16:00 — Por la costa\nCamina hasta la playa y observa cómo llegan los barcos.\n\n¡Nos vemos al atardecer!",
        ),
        _ => (
            "Could you recommend a quiet café near the station? We'd like to sit outside and work for an hour.",
            "¿Podrías recomendarnos una cafetería tranquila cerca de la estación? Nos gustaría sentarnos fuera y trabajar durante una hora.",
        ),
    };
    if !*editing {
        left.clone_into(input);
    }
    crate::desktop::demo_edit::field(
        ui,
        egui::Rect::from_min_max(point(19., 56.), point(359., 389.)),
        "translation-source",
        input,
        editing,
        15.2 * sc,
        true,
    );
    let right = if *editing && input != left {
        demo_spanish(input)
    } else if card == "translate-fallback" {
        "OpenCode is unavailable. Choose Google Translate to try again."
    } else {
        right
    };
    for (x, text, selected) in [(19., input.as_str(), true), (394., right, false)] {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = area.width() * 0.447;
        job.append(
            if text.is_empty() {
                if selected {
                    "Enter text to translate…"
                } else {
                    "Translation"
                }
            } else {
                text
            },
            0.,
            egui::TextFormat {
                font_id: FontId::proportional(15.2 * sc),
                line_height: Some(21. * sc),
                color: if text.is_empty() {
                    low
                } else if !selected && card == "translate-fallback" {
                    AMBER
                } else {
                    fg
                },
                background: if selected
                    && !matches!(
                        card,
                        "translate-long" | "translate-empty" | "translate-edit"
                    ) {
                    Color32::from_rgb(18, 40, 99)
                } else {
                    Color32::TRANSPARENT
                },
                ..Default::default()
            },
        );
        if !selected || !*editing {
            p.with_clip_rect(egui::Rect::from_min_max(
                point(x, 56.),
                point(x + 340., 389.),
            ))
            .galley(point(x, 56.), p.layout_job(job), fg);
        }
        let source = if selected || text.is_empty() {
            ""
        } else if *editing {
            "  ·  Offline sample"
        } else if card == "translate-fallback" {
            "  ·  Google"
        } else {
            "  ·  OpenCode"
        };
        p.text(
            point(x, 405.),
            Align2::LEFT_CENTER,
            format!(
                "{} characters · {} words{source}",
                text.chars().count(),
                text.split_whitespace().count()
            ),
            FontId::proportional(11.5 * sc),
            low,
        );
    }
    let ctrl = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    for (x, text) in [
        (20., "Aa   Translate"),
        (340., "Copy"),
        (414., "Paste"),
        (522., "Swap"),
        (630., "Actions"),
    ] {
        p.text(
            point(x, 439.),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12. * sc),
            dim,
        );
    }
    for (x, key) in [
        (386., ""),
        (469., ctrl),
        (496., ""),
        (574., ctrl),
        (602., "S"),
        (706., ctrl),
        (730., "K"),
    ] {
        let w = if key.len() > 1 { 30. } else { 20. };
        p.rect_filled(
            egui::Rect::from_center_size(point(x, 439.), vec2(w, 20.) * sc),
            4,
            Color32::from_gray(39),
        );
        if key.is_empty() {
            p.line_segment([point(x - 4., 440.), point(x + 4., 440.)], stroke);
            p.line_segment([point(x + 4., 440.), point(x + 4., 435.)], stroke);
            for y in [437., 443.] {
                p.line_segment([point(x - 4., 440.), point(x - 1., y)], stroke);
            }
        } else {
            p.text(
                point(x, 439.),
                Align2::CENTER_CENTER,
                key,
                FontId::proportional(12. * sc),
                dim,
            );
        }
    }
    if card == "languages" {
        p.rect_filled(
            egui::Rect::from_min_max(point(465., 51.), point(670., 349.)),
            7,
            Color32::from_gray(40),
        );
        for (i, (_, language)) in LANGUAGES.iter().skip(1).take(11).enumerate() {
            p.text(
                point(480., 70. + i as f32 * 26.),
                Align2::LEFT_CENTER,
                language,
                FontId::proportional(14. * sc),
                if i == 1 { MINT } else { fg },
            );
        }
    }
    if card == "translate-hover" {
        p.circle_filled(point(375., 28.), 17. * sc, Color32::from_white_alpha(40));
    }
    ui.interact(
        egui::Rect::from_center_size(point(28., 28.), vec2(36., 36.)),
        ui.id().with("translate-back"),
        egui::Sense::click(),
    )
    .on_hover_text("Back")
    .clicked()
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

#[test]
fn navigation_prefills_translation_without_sending_or_saving_it() {
    let mut app = silex::Launcher::new(Default::default(), true);
    app.set_mode("translate").unwrap();
    let mut view = TranslatePanel::default();
    let old = view.stop.0.clone();
    view.result = Some(Err("old reply".into()));
    view.navigation_query(&app, "こんにちは\nWorld".into());
    assert!(old.load(Ordering::Relaxed));
    assert!(view.demo_editing);
    assert_eq!(view.demo_input, "こんにちは\nWorld");
    assert!(view.pending.is_none() && view.result.is_none());
    app.demo = false;
    let prefs = view.record();
    view.navigation_query(&app, "an unsent draft".into());
    assert_eq!(view.input, "an unsent draft");
    assert_eq!(view.record(), prefs);
    assert!(view.pending.is_none() && view.result.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_migration_and_invalid_policy() {
        let path =
            std::env::temp_dir().join(format!("silex-language-{}", getrandom::u64().unwrap()));
        let mut panel = TranslatePanel::default();
        panel.restore(&path);
        assert_eq!(panel.record(), "v1\tauto\tes\n");
        for invalid in [
            "",
            "v1\ten",
            "v1\ten\tes\n\n",
            "v1\ten\tes\tunknown",
            "v2\tfr\tde",
        ] {
            std::fs::write(&path, invalid).unwrap();
            panel.restore(&path);
            assert!(panel.locked && panel.only);
        }
        std::fs::write(&path, "v1\ten\tja\topencode-only\r\n").unwrap();
        panel.restore(&path);
        assert!(!panel.locked && panel.only);
        assert_eq!(panel.record(), "v1\ten\tja\topencode-only\n");
        std::fs::write(&path, "v1\tunk\tauto\n").unwrap();
        panel.restore(&path);
        assert_eq!(panel.record(), "v1\ten\tja\n");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn translation_prompt_and_cleaning() {
        assert!(prompt("auto", "es", "two\nlines").ends_with("\n\ntwo\nlines"));
        assert!(prompt("en", "de", "Hi").contains("from English into German"));
        assert_eq!(clean("```txt\nHola\n```"), "Hola");
        let multiple = "```\none\n```\nthen\n```\ntwo\n```";
        assert_eq!(clean(multiple), multiple);
        let stop = Stop::default();
        let flag = stop.0.clone();
        drop(stop);
        assert!(flag.load(Ordering::Relaxed));
    }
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
    fn demo_translation_uses_a_separate_buffer_and_no_worker() {
        let ctx = egui::Context::default();
        let mut panel = TranslatePanel::default();
        for events in [vec![], vec![egui::Event::Text("Hello!".into())]] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui, true));
                },
            );
        }
        assert_eq!(panel.demo_input, "Hello!");
        assert_eq!(demo_spanish(&panel.demo_input), "Hola");
        assert!(panel.input.is_empty() && panel.pending.is_none() && panel.result.is_none());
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
