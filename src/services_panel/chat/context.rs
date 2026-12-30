//! Manual paste, explicit review and one-shot context for a new thread.
//! Only the character count survives dispatch. No access to the system clipboard.
use eframe::egui::{self, Event, Ui};
use silex::{Launcher, clipboard::Policy};

#[derive(Default)]
pub(in crate::services_panel) struct Attachment {
    reviewing: bool,
    sample_chars: Option<usize>,
    text: Option<String>,
    sent_label: Option<String>,
}

const MAX: usize = 16_384;
const REFUSED: &str = "Cannot attach this text. Check its size and clipboard exclusions.";

fn allowed(app: &Launcher, text: &str) -> bool {
    if app.demo || text.len() > MAX || text.trim().is_empty() || text.contains('\0') {
        return false;
    }
    let mut policy = Policy {
        recording: app
            .options
            .get("clipboard.enabled")
            .is_none_or(|v| v == true),
        ..Default::default()
    };
    if let Some(values) = app.options.get("clipboard.ignored_patterns") {
        let Some(patterns) = values.as_array().and_then(|values| {
            values
                .iter()
                .map(|v| v.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        }) else {
            return false;
        };
        policy.patterns = patterns;
    }
    policy.permits_text(text)
}

impl Attachment {
    pub(in crate::services_panel) fn demo() -> Self {
        Self {
            sent_label: Some(super::CONTEXT.into()),
            ..Default::default()
        }
    }
    pub(in crate::services_panel) fn sample_clip(text: &str) -> Self {
        Self {
            sample_chars: Some(text.chars().count()),
            ..Default::default()
        }
    }

    pub(in crate::services_panel) fn stage(
        &mut self,
        app: &Launcher,
        text: String,
    ) -> Result<(), &'static str> {
        self.text = None;
        if !allowed(app, &text) {
            return Err(REFUSED);
        }
        self.text = Some(text);
        self.reviewing = true;
        Ok(())
    }

    pub(in crate::services_panel) fn discard_draft(&mut self) {
        self.sample_chars = None;
        self.reviewing = false;
        self.text = None;
    }

    pub(in crate::services_panel) fn reviewing(&self) -> bool {
        self.reviewing
    }

    pub(super) fn label(&self) -> Option<String> {
        self.text
            .as_ref()
            .map(|s| s.chars().count())
            .or(self.sample_chars)
            .map(|count| format!("Clipboard · {count} chars"))
    }

    pub(super) fn sent_label(&self) -> Option<&str> {
        self.sent_label.as_deref()
    }

    pub(super) fn toggle(&mut self, app: &Launcher) -> &'static str {
        if self.text.is_some() || self.reviewing || self.sample_chars.is_some() {
            self.discard_draft();
            "Detached clipboard"
        } else if app.demo {
            "Offline demo · Clipboard unavailable"
        } else if app
            .options
            .get("clipboard.enabled")
            .is_some_and(|v| v != true)
        {
            "Enable clipboard in Settings to attach text."
        } else {
            self.reviewing = true;
            ""
        }
    }

    pub(super) fn review(&mut self, ui: &mut Ui, app: &Launcher, notice: &mut String) {
        if app.demo || ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.discard_draft();
            notice.clear();
            ui.ctx().request_repaint();
            return;
        }
        if self.text.as_ref().is_some_and(|s| !allowed(app, s)) {
            self.text = None;
            *notice = REFUSED.into();
        }
        ui.heading("Attach clipboard text");
        ui.label("Paste text here and review it. Attach adds it to your next message. Send shares it with the selected provider.");
        ui.weak(if cfg!(target_os = "macos") {
            "Paste with ⌘V"
        } else {
            "Paste with Ctrl+V"
        });
        let paste = ui.input_mut(|i| {
            let mut latest = None;
            i.events.retain_mut(|e| {
                if let Event::Paste(text) = e {
                    latest = Some(std::mem::take(text));
                    false
                } else {
                    true
                }
            });
            latest
        });
        if let Some(text) = paste {
            *notice = self.stage(app, text).err().unwrap_or_default().into();
        }
        if let Some(text) = &self.text {
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - 70.).max(32.))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(text).wrap().selectable(false));
                });
        }
        if !notice.is_empty() {
            ui.colored_label(super::super::AMBER, notice.as_str());
        }
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                self.discard_draft();
                notice.clear();
            }
            if ui
                .add_enabled(self.text.is_some(), egui::Button::new("Attach"))
                .clicked()
            {
                self.reviewing = false;
                notice.clear();
            }
        });
    }

    pub(super) fn prompt(&mut self, app: &Launcher, query: &str) -> Result<String, &'static str> {
        if self.reviewing {
            return Err("Review the attachment before sending.");
        }
        let Some(text) = self.text.as_ref() else {
            return Ok(query.to_owned());
        };
        if !allowed(app, text) {
            self.discard_draft();
            return Err(REFUSED);
        }
        let prompt = format!("<context source=\"clipboard\">\n{text}\n</context>\n\n{query}");
        if prompt.len() > MAX {
            return Err(
                "Shorten the question or detach the clipboard. The combined prompt exceeds 16 KiB.",
            );
        }
        self.sent_label = self.label();
        self.discard_draft();
        Ok(prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_panel::ServicesPanel;
    use egui::{Context, Key, Modifiers};

    fn fixture() -> Launcher {
        // Synthetic catalog and no local configuration or provider dispatch.
        let mut app = Launcher::new(Default::default(), true);
        app.demo = false;
        app.options.insert("clipboard.enabled".into(), true.into());
        app
    }

    #[test]
    fn policy_checks_complete_paste_and_is_rechecked_on_send() {
        let mut app = fixture();
        app.options.insert(
            "clipboard.ignored_patterns".into(),
            serde_json::json!(["(?i)blocked"]),
        );
        assert!(allowed(&app, "public"));
        for text in [
            "",
            "   ",
            "a\0b",
            "-----BEGIN PRIVATE KEY-----",
            "prefix BLOCKED",
        ] {
            assert!(!allowed(&app, text));
        }
        assert!(!allowed(&app, &"あ".repeat(MAX / 3 + 1)));
        assert!(!allowed(&app, &format!("{}blocked", "a".repeat(MAX - 7))));
        let mut attachment = Attachment {
            text: Some("public".into()),
            ..Default::default()
        };
        app.options.insert("clipboard.enabled".into(), false.into());
        assert_eq!(attachment.prompt(&app, "question"), Err(REFUSED));
        assert!(attachment.text.is_none() && attachment.sent_label().is_none());
        assert!(!attachment.toggle(&app).is_empty());
        assert!(!attachment.reviewing());
    }

    #[test]
    fn review_and_send_are_separate_and_only_the_count_survives() {
        let app = fixture();
        let mut attachment = Attachment {
            reviewing: true,
            text: Some("春の日".into()),
            ..Default::default()
        };
        assert!(attachment.prompt(&app, "question").is_err());
        attachment.reviewing = false;
        assert!(attachment.prompt(&app, &"a".repeat(MAX)).is_err());
        assert_eq!(attachment.label().as_deref(), Some("Clipboard · 3 chars"));
        assert_eq!(
            attachment.prompt(&app, "question").unwrap(),
            "<context source=\"clipboard\">\n春の日\n</context>\n\nquestion"
        );
        assert!(attachment.text.is_none());
        assert_eq!(attachment.sent_label(), Some("Clipboard · 3 chars"));
        assert_eq!(attachment.prompt(&app, "next").unwrap(), "next");
    }

    fn frame(ctx: &Context, panel: &mut ServicesPanel, app: &mut Launcher, event: Event) {
        let output = ctx.run(
            egui::RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.chat(ui, app));
            },
        );
        assert!(output.platform_output.commands.is_empty());
        assert!(panel.task.is_none() && panel.query.is_empty() && panel.history.is_empty());
    }

    fn chord(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            pressed: true,
            physical_key: None,
            repeat: false,
        }
    }

    #[test]
    fn manual_paste_stays_out_of_the_composer_and_cancellation_drops_it() {
        let mut app = fixture();
        let ctx = Context::default();
        let mut panel = ServicesPanel::default();
        let attach = chord(Key::C, Modifiers::COMMAND | Modifiers::SHIFT);
        for cancel in ["escape", "new thread"] {
            frame(&ctx, &mut panel, &mut app, attach.clone());
            assert!(panel.attachment.reviewing());
            frame(&ctx, &mut panel, &mut app, Event::Paste("sample".into()));
            assert_eq!(panel.attachment.text.as_deref(), Some("sample"));
            if cancel == "escape" {
                assert!(panel.chat_back());
            } else {
                frame(
                    &ctx,
                    &mut panel,
                    &mut app,
                    chord(Key::N, Modifiers::COMMAND),
                );
            }
            assert!(!panel.attachment.reviewing() && panel.attachment.text.is_none());
        }
        app.demo = true;
        panel.demo = true;
        frame(&ctx, &mut panel, &mut app, attach);
        assert!(!panel.attachment.reviewing() && panel.attachment.text.is_none());
    }

    #[test]
    fn clip_action_resets_the_thread_and_requires_review_without_prefilling_a_question() {
        let ctx = Context::default();
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "ai".into();
        let mut panel = ServicesPanel::default();
        panel.enter(&app, &ctx);
        panel.review_clip(&app, &ctx, "示例".into());
        assert!(panel.query.is_empty() && panel.task.is_none() && panel.history.is_empty());
        assert_eq!(
            panel.attachment.label().as_deref(),
            Some("Clipboard · 2 chars")
        );
        assert!(panel.attachment.text.is_none() && !panel.attachment.reviewing());
        let app = fixture();
        let mut attachment = Attachment::default();
        attachment.stage(&app, "sample".into()).unwrap();
        assert!(attachment.reviewing() && attachment.prompt(&app, "test").is_err());
        assert_eq!(attachment.stage(&app, " ".into()), Err(REFUSED));
        assert!(attachment.text.is_none());
    }

    #[test]
    fn synthetic_selection_and_sent_label_have_separate_lifetimes() {
        let ctx = Context::default();
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "ai".into();
        let mut panel = ServicesPanel::default();
        panel.enter(&app, &ctx);
        let (_, answer) = &panel.history[0];
        assert!(answer.contains("**use-after-free**") && answer.contains("**Zombies**"));
        assert_eq!(
            panel.attachment.sent_label(),
            Some("Selection · Brave · 137 chars")
        );
        frame(
            &ctx,
            &mut panel,
            &mut app,
            chord(Key::N, Modifiers::COMMAND),
        );
        assert!(panel.selection && panel.attachment.sent_label().is_none());
        panel.prefill_prompt(&app, &ctx, "fresh");
        assert!(!panel.selection && panel.attachment.sent_label().is_none());
    }
}
