//! Lightweight transcript formatting. Model output remains selectable, inert text.
use super::*;
use egui::{Align, FontId, Frame, Label, Layout, TextFormat, Ui, vec2};

pub(super) const SAMPLE: &str = "The crash is a use-after-free: `NSWindow` tears down its controller on close, but the repeating `NSTimer` still targets it and calls `-tick:`.\n\n## Fix\n- Invalidate the timer in `windowWillClose:` before the window goes away.\n- Capture `self` weakly in block-based timers so the run loop never retains it.\n```objc\n- (void)windowWillClose:(NSNotification *)note {\n    [self.timer invalidate];\n    self.timer = nil;\n}\n```";
const FG: Color32 = Color32::from_rgb(223, 225, 228);
const DIM: Color32 = Color32::from_rgb(174, 181, 190);
const CARD: Color32 = Color32::from_rgb(33, 34, 35);
const CHIP: Color32 = Color32::from_gray(52);
const BLUE: Color32 = Color32::from_rgb(139, 185, 255);
const CONTEXT: &str = "Selection · Brave · 137 chars";

pub(super) fn shortcut(ui: &mut Ui, key: &str) {
    let width = if key.len() > 1 { 30. } else { 20. };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.), egui::Sense::hover());
    let center = rect.center();
    let p = ui.painter();
    p.rect_filled(rect, 4, Color32::from_gray(40));
    if key.is_empty() {
        let stroke = egui::Stroke::new(1_f32, DIM);
        let left = center + vec2(-4., 1.);
        let right = center + vec2(4., 1.);
        p.line_segment([left, right], stroke);
        p.line_segment([right, right - vec2(0., 5.)], stroke);
        for dy in [-3., 3.] {
            p.line_segment([left, left + vec2(3., dy)], stroke);
        }
    } else {
        p.text(
            center,
            egui::Align2::CENTER_CENTER,
            key,
            FontId::proportional(12.),
            DIM,
        );
    }
}

fn prose(ui: &mut Ui, line: &str) {
    if line.is_empty() {
        ui.add_space(10.);
        return;
    }
    if let Some(title) = line.strip_prefix('#') {
        ui.label(
            RichText::new(title.trim_start_matches('#').trim())
                .strong()
                .color(FG)
                .size(14.5),
        );
        ui.add_space(7.);
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    let bullet = line.starts_with("- ") || line.starts_with("* ");
    if bullet {
        job.append(
            " • ",
            0.,
            TextFormat::simple(FontId::proportional(14.), DIM),
        );
    }
    for (i, span) in line[if bullet { 2 } else { 0 }..].split('`').enumerate() {
        let code = i % 2 != 0;
        job.append(
            span,
            if i == 0 { 0. } else { 3. },
            TextFormat {
                font_id: if code {
                    FontId::monospace(12.5)
                } else {
                    FontId::proportional(14.5)
                },
                color: if code {
                    Color32::from_rgb(187, 211, 246)
                } else {
                    FG
                },
                background: if code { CHIP } else { Color32::TRANSPARENT },
                line_height: Some(21.5),
                ..Default::default()
            },
        );
    }
    ui.add(Label::new(job).wrap().selectable(true));
}

fn code_block(ui: &mut Ui, lang: &str, code: &str, demo: bool) {
    Frame::new()
        .fill(CARD)
        .inner_margin(egui::Margin::symmetric(7, 4))
        .corner_radius(7)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(lang).monospace().size(11.5).color(DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_sized([51., 20.], egui::Button::new("Copy"))
                        .clicked()
                        && !demo
                    {
                        ui.ctx().copy_text(code.into());
                    }
                });
            });
        });
    Frame::new()
        .fill(Color32::from_rgb(11, 12, 14))
        .inner_margin(egui::Margin::symmetric(7, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = egui::text::LayoutJob::default();
            for token in code.split_inclusive(|c: char| !c.is_alphanumeric() && c != '_') {
                let keyword = matches!(
                    token.trim_end_matches(|c: char| !c.is_alphanumeric()),
                    "self"
                        | "nil"
                        | "void"
                        | "NSNotification"
                        | "fn"
                        | "let"
                        | "mut"
                        | "pub"
                        | "return"
                        | "if"
                        | "else"
                        | "for"
                        | "in"
                        | "def"
                        | "class"
                        | "true"
                        | "false"
                        | "None"
                );
                job.append(
                    token,
                    0.,
                    TextFormat {
                        font_id: FontId::monospace(12.5),
                        color: if keyword { BLUE } else { FG },
                        line_height: Some(20.5),
                        ..Default::default()
                    },
                );
            }
            ui.add(Label::new(job).wrap().selectable(true));
        });
}

fn answer(ui: &mut Ui, body: &str, demo: bool) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        for (i, part) in body.split("```").enumerate() {
            if i % 2 == 0 {
                Frame::new()
                    .inner_margin(egui::Margin::symmetric(7, 8))
                    .show(ui, |ui| {
                        for line in part.lines() {
                            prose(ui, line);
                        }
                    });
            } else {
                let (lang, body) = part.split_once('\n').unwrap_or(("", part));
                code_block(ui, lang, body.trim_end(), demo);
            }
        }
    });
}

#[derive(Clone, Copy)]
enum Command {
    Paste,
    Copy,
    Switch,
    Open,
    Reset,
}

impl ServicesPanel {
    fn can_open(&self) -> bool {
        self.task.is_none()
            && if self.demo {
                !self.history.is_empty()
            } else {
                self.quick_session.is_some()
            }
    }

    fn request_open(&mut self) {
        self.chat_actions = false;
        if self.demo {
            self.notice = "Offline demo · OpenCode was not launched".into();
        } else if self.can_open() {
            self.confirm_open = true;
        }
    }

    fn confirm_handoff(&mut self, ui: &mut Ui) {
        if self.demo || !self.can_open() {
            self.confirm_open = false;
            return;
        }
        ui.heading("Open in OpenCode?");
        ui.label("Keep this local session on the server and pass its ID to the installed OpenCode app or terminal. Tool permissions remain restricted. This clears completed answers here and keeps your unsent draft.");
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                self.chat_back();
            }
            if ui.button("Keep session and open").clicked()
                && let Some(mut session) = self.quick_session.take()
            {
                self.confirm_open = false;
                self.chat_focus = false;
                self.start(ui.ctx(), move |stop| {
                    let retry = session.open(stop).is_err().then_some(session);
                    Ok(Reply::Handoff(retry))
                });
            }
        });
    }

    fn chat_menu(&mut self, ui: &mut Ui, was_open: bool) -> Option<Command> {
        let answer = !self.history.is_empty();
        let commands = [
            (
                answer && (self.demo || crate::clipboard_os::SUPPORTED),
                Command::Paste,
                "Paste Answer",
            ),
            (answer, Command::Copy, "Copy Answer"),
            (true, Command::Switch, "Switch Model"),
            (self.can_open(), Command::Open, "Open in OpenCode"),
            (true, Command::Reset, "New Thread"),
        ];
        let items = commands.iter().filter(|item| item.0).collect::<Vec<_>>();
        let mut action = None;
        ui.input_mut(|i| {
            use egui::{Key, Modifiers};
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                self.chat_cursor += 1;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.chat_cursor = self.chat_cursor.saturating_sub(1);
            }
            self.chat_cursor = self.chat_cursor.min(items.len() - 1);
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                action = Some(items[self.chat_cursor].1);
            }
        });
        let menu = egui::Area::new("chat-menu".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-12., -44.))
            .movable(false)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(210.);
                    for (index, &&(_, command, label)) in items.iter().enumerate() {
                        if ui
                            .add_sized(
                                [210., 26.],
                                egui::Button::selectable(self.chat_cursor == index, label),
                            )
                            .clicked()
                        {
                            action = Some(command);
                        }
                    }
                });
            });
        if action.is_some() || (was_open && menu.response.clicked_elsewhere()) {
            self.chat_actions = false;
            self.chat_focus = false;
        }
        action
    }

    pub(super) fn chat(&mut self, ui: &mut Ui, app: &mut Launcher) {
        if self.confirm_open {
            self.confirm_handoff(ui);
            return;
        }
        let was_open = self.chat_actions;
        let mut open = false;
        let mut reset = false;
        let mut switch = false;
        let mut copy = false;
        let mut paste = false;
        ui.input_mut(|i| {
            use egui::{Key, Modifiers};
            let cmd = Modifiers::COMMAND;
            if i.consume_key(cmd, Key::K) {
                self.chat_actions = !self.chat_actions;
                self.chat_cursor = 0;
                self.chat_focus = false;
            }
            open = self.can_open() && i.consume_key(cmd, Key::J);
            reset = i.consume_key(cmd, Key::N);
            switch = i.consume_key(cmd, Key::M);
            copy = i.consume_key(cmd | Modifiers::SHIFT, Key::C);
            paste = i.consume_key(cmd, Key::Enter);
        });
        if self.chat_actions
            && let Some(action) = self.chat_menu(ui, was_open)
        {
            match action {
                Command::Copy => copy = true,
                Command::Paste => paste = true,
                Command::Switch => switch = true,
                Command::Open => open = true,
                Command::Reset => reset = true,
            }
        }
        if open {
            self.request_open();
            if self.confirm_open {
                return;
            }
        }
        if reset {
            self.chat_actions = false;
            self.task = None;
            self.quick_session = None;
            self.history.clear();
            self.notice.clear();
            self.query.clear();
            self.selection = false;
            self.chat_focus = false;
        }
        if switch {
            self.chat_actions = false;
            let _ = app.set_mode("ai-model");
            return;
        }
        if (copy || paste)
            && let Some((_, answer)) = self.history.last()
        {
            self.chat_actions = false;
            if !self.demo {
                if paste {
                    self.notice = crate::clipboard_os::paste_back(ui.ctx(), app, answer)
                        .map_or_else(
                            |e| e,
                            |_| "Switch to the target window within 3 seconds".into(),
                        );
                } else {
                    ui.ctx().copy_text(answer.clone());
                }
            }
        }
        let busy = self.task.is_some();
        ui.visuals_mut().selection.stroke.color = Color32::from_rgb(66, 133, 245);
        ui.visuals_mut().weak_text_color = Some(Color32::from_rgb(139, 145, 154));
        let mut send = false;
        let mut back = false;
        ui.horizontal(|ui| {
            ui.set_height(40.);
            let (r, click) = ui.allocate_exact_size(vec2(32., 32.), egui::Sense::click());
            let p = r.center();
            let stroke = egui::Stroke::new(1.4_f32, DIM);
            for y in [-4., 4.] {
                ui.painter()
                    .line_segment([p + vec2(6., y), p + vec2(2., 0.)], stroke);
            }
            back = click.on_hover_text("Back").clicked();
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .frame(false)
                    .font(FontId::proportional(19.5))
                    .hint_text(if self.history.is_empty() {
                        "Ask AI…"
                    } else {
                        "Ask a follow-up…"
                    })
                    .char_limit(16384)
                    .desired_width(f32::INFINITY),
            );
            if !self.chat_focus && !self.chat_actions {
                input.request_focus();
                self.chat_focus = true;
            }
            send = !was_open
                && !self.chat_actions
                && input.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if back && !self.chat_back() {
            let _ = app.set_mode("root");
            return;
        }
        if self.selection {
            ui.add_space(5.);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("  ≡    {CONTEXT}       ×  "))
                            .size(12.)
                            .color(DIM),
                    )
                    .fill(CHIP)
                    .corner_radius(12)
                    .min_size(vec2(220., 22.)),
                )
                .clicked()
            {
                self.selection = false;
            }
            ui.add_space(15.);
        }
        if !self.notice.is_empty() {
            ui.colored_label(AMBER, &self.notice);
        }
        if !self.demo {
            ui.weak(format!(
                "Send this message and up to eight recent exchanges to {}",
                self.provider.endpoint
            ));
        }
        let ready = !busy
            && !self.demo
            && (self.provider.opencode || !self.provider.model.is_empty())
            && !self.query.trim().is_empty()
            && self.query.len() <= 16384;
        egui::TopBottomPanel::bottom("chat_actions")
            .exact_height(32.)
            .show_separator_line(false)
            .frame(Frame::new())
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let model = if self.demo {
                        "OpenCode"
                    } else if self.provider.model.is_empty() {
                        "Select model"
                    } else {
                        &self.provider.model
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "  ◇  {}",
                                    model.chars().take(35).collect::<String>()
                                ))
                                .size(12.)
                                .color(DIM),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        let _ = app.set_mode("ai-model");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ctrl = if cfg!(target_os = "macos") {
                            "Cmd"
                        } else {
                            "Ctrl"
                        };
                        use crate::desktop::results::shortcut as hint;
                        ui.visuals_mut().override_text_color = Some(DIM);
                        if hint(ui, "Actions", &[ctrl, "K"]).clicked() {
                            self.chat_cursor = 0;
                            self.chat_actions = !was_open;
                        }
                        if self.can_open() && ui.available_width() > 400. {
                            if hint(ui, "Open in OpenCode", &[ctrl, "J"]).clicked() {
                                self.request_open();
                            }
                            if self.demo {
                                if hint(ui, "Paste", &[ctrl, "Enter"]).clicked() {
                                    self.notice = "Offline demo · No answer pasted".into();
                                }
                            } else if let Some((_, a)) = self.history.last()
                                && ui.button("Copy answer").clicked()
                            {
                                ui.ctx().copy_text(a.clone());
                            }
                        } else if let Some((_, a)) = self.history.last()
                            && ui.button("Copy answer").clicked()
                            && !self.demo
                        {
                            ui.ctx().copy_text(a.clone());
                        }
                        if busy {
                            if ui.button("Cancel").clicked() {
                                self.task = None;
                                self.notice = "Cancelled".into();
                            }
                            ui.spinner();
                        } else {
                            if ui
                                .add_enabled_ui(ready || self.demo, |ui| {
                                    hint(ui, "Send", &["Enter"])
                                })
                                .inner
                                .clicked()
                            {
                                send = true;
                            }
                        }
                    });
                });
            });
        egui::ScrollArea::vertical()
            .stick_to_bottom(!self.demo)
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(egui::Margin::symmetric(4, 0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (q, a) in &self.history {
                            Frame::new()
                                .fill(CARD)
                                .corner_radius(8)
                                .inner_margin(egui::Margin::symmetric(7, 13))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if self.demo {
                                        ui.label(RichText::new(CONTEXT).size(14.).color(DIM));
                                    }
                                    ui.label(RichText::new(q).size(14.5).color(FG));
                                });
                            ui.add_space(7.);
                            answer(ui, a, self.demo);
                        }
                    });
            });
        if send && self.demo {
            self.notice = "Offline demo · No prompt sent".into();
        }
        if send && ready && !paste && !self.chat_actions && !was_open && !self.confirm_open {
            let (p, h, q) = (
                self.provider.clone(),
                self.history.clone(),
                self.query.clone(),
            );
            self.chat_focus = false;
            self.start(ui.ctx(), move |stop| {
                p.ask_desktop(&h, &q, stop)
                    .map(|(answer, session)| Reply::Chat(q, answer, session))
            });
        }
    }
}
