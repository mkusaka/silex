//! Lightweight transcript formatting. Model output remains selectable, inert text.
use crate::highlight;
pub(super) mod context;
mod markdown;
use super::*;
use egui::{Align, FontId, Frame, Label, Layout, TextFormat, Ui, vec2};

pub(super) const SAMPLE: &str = "The crash is a **use-after-free**: `NSWindow` tears down its controller on close, but the repeating `NSTimer` still targets it and calls `-tick:`.\n\n## Fix\n\n- Invalidate the timer in `windowWillClose:` before the window goes away.\n- Capture `self` weakly in block-based timers so the run loop never retains it.\n\n```objc\n- (void)windowWillClose:(NSNotification *)note {\n    [self.timer invalidate];\n    self.timer = nil;\n}\n```\n\nRe-run with **Zombies** enabled in Instruments to confirm no messages reach deallocated instances.";
const FG: Color32 = Color32::from_rgb(223, 225, 228);
const DIM: Color32 = Color32::from_rgb(174, 181, 190);
const CARD: Color32 = Color32::from_rgb(33, 34, 35);
const CHIP: Color32 = Color32::from_gray(52);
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
    use markdown::{Line, Style};
    let (kind, body) = markdown::classify(line);
    if kind == Line::Gap {
        ui.add_space(10.);
        return;
    }
    if kind == Line::Heading && !body.contains(['*', '`']) {
        ui.label(RichText::new(body).strong().color(FG).size(14.5));
        ui.add_space(10.);
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    if let Line::List { marker, depth } = kind {
        job.append(
            &format!("  {marker}  "),
            depth as f32 * 16.,
            TextFormat {
                valign: Align::Center,
                ..TextFormat::simple(FontId::proportional(14.), DIM)
            },
        );
    }
    let mut spans = Vec::new();
    let mut last_code = false;
    for (style, span) in markdown::inline(body) {
        let code = style == Style::Code;
        if code {
            spans.push(job.text.len()..job.text.len() + span.len());
        }
        let space = if job.text.is_empty() && kind == Line::Quote {
            14.
        } else if code || last_code {
            5.5
        } else {
            0.
        };
        last_code = code;
        job.append(
            span,
            space,
            TextFormat {
                font_id: match style {
                    Style::Code => FontId::monospace(12.),
                    Style::Bold => FontId::proportional(15.),
                    _ => FontId::proportional(14.5),
                },
                italics: style == Style::Italic,
                color: match style {
                    Style::Code => Color32::from_rgb(187, 211, 246),
                    Style::Bold => Color32::WHITE,
                    _ if kind == Line::Quote => DIM,
                    _ => FG,
                },
                line_height: (!code).then_some(22.),
                valign: Align::Center,
                ..Default::default()
            },
        );
    }
    // Keep the text selectable without inserting padding into copied code.
    job.wrap.max_width = ui.available_width();
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let slot = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(Label::new(galley.clone()).selectable(true));
    if kind == Line::Heading {
        ui.add_space(4.);
    }
    if !spans.is_empty() && ui.is_rect_visible(response.rect) {
        let mut backgrounds = Vec::new();
        let mut offset = 0;
        let mut ranges = spans.into_iter().peekable();
        for row in &galley.rows {
            let center = response.rect.top() + row.rect().center().y - 2.;
            let mut start = None;
            for (index, glyph) in row.glyphs.iter().enumerate() {
                let end = offset + glyph.chr.len_utf8();
                if let Some(range) = ranges.peek()
                    && range.contains(&offset)
                {
                    let x = response.rect.left() + row.pos.x + glyph.pos.x;
                    let left = *start.get_or_insert(x);
                    if end == range.end || index + 1 == row.glyphs.len() {
                        let right = x + glyph.advance_width;
                        let rect = egui::Rect::from_center_size(
                            egui::pos2((left + right) / 2., center),
                            vec2(right - left + 8., 18.),
                        );
                        backgrounds.push(egui::Shape::rect_filled(rect, 4., CHIP));
                        start = None;
                    }
                    if end == range.end {
                        ranges.next();
                    }
                }
                offset = end;
            }
        }
        ui.painter().set(slot, egui::Shape::Vec(backgrounds));
    }
}

fn code_block(ui: &mut Ui, lang: &str, code: &str, demo: bool) {
    Frame::new()
        .fill(CARD)
        .inner_margin(egui::Margin::symmetric(7, 4))
        .corner_radius(egui::CornerRadius {
            nw: 7,
            ne: 7,
            sw: 0,
            se: 0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang)
                        .monospace()
                        .size(11.)
                        .color(Color32::from_gray(145)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_sized(
                            [51., 20.],
                            egui::Button::new(RichText::new("Copy").size(11.).color(DIM))
                                .corner_radius(4.),
                        )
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
        .inner_margin(egui::Margin {
            left: 7,
            right: 7,
            top: 12,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let job = highlight::layout(lang, code);
            ui.add(Label::new(job).wrap().selectable(true));
        });
}

fn answer(ui: &mut Ui, body: &str, demo: bool) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        for block in markdown::blocks(body) {
            match block {
                markdown::Block::Prose(part) => {
                    Frame::new()
                        .inner_margin(egui::Margin {
                            left: 7,
                            right: 7,
                            top: 8,
                            bottom: 5,
                        })
                        .show(ui, |ui| {
                            let mut gap = false;
                            let mut after_heading = false;
                            for line in part.lines() {
                                let kind = markdown::classify(line).0;
                                if kind == markdown::Line::Gap {
                                    gap = !after_heading;
                                    continue;
                                }
                                if gap {
                                    ui.add_space(10.);
                                    gap = false;
                                }
                                after_heading = kind == markdown::Line::Heading;
                                prose(ui, line);
                            }
                        });
                }
                markdown::Block::Code { lang, source } => code_block(ui, lang, source, demo),
            }
        }
    });
}

/// The transcript owns vertical navigation while the composer is focused.
fn transcript_key(ui: &Ui) -> Option<egui::Key> {
    use egui::{Key, Modifiers};
    let hit = |m, k| ui.input_mut(|i| i.consume_key(m, k));
    for key in [Key::ArrowUp, Key::ArrowDown] {
        let up = key == Key::ArrowUp;
        if hit(Modifiers::COMMAND, key) {
            return Some(if up { Key::Home } else { Key::End });
        }
        if hit(Modifiers::ALT, key) {
            return Some(if up { Key::PageUp } else { Key::PageDown });
        }
        let ctrl = if up {
            [Key::P, Key::K]
        } else {
            [Key::N, Key::J]
        };
        if hit(Modifiers::NONE, key)
            || cfg!(target_os = "macos") && ctrl.iter().any(|&k| hit(Modifiers::CTRL, k))
        {
            return Some(key);
        }
    }
    [Key::Home, Key::End, Key::PageUp, Key::PageDown]
        .into_iter()
        .find(|&key| hit(Modifiers::NONE, key))
}

#[derive(Default, Clone, Copy)]
struct Transcript {
    offset: f32,
    height: f32,
    max: f32,
    latest: bool,
}

impl Transcript {
    fn step(&self, key: egui::Key) -> f32 {
        use egui::Key;
        match key {
            Key::ArrowUp => self.offset - 44.,
            Key::ArrowDown => self.offset + 44.,
            Key::PageUp => self.offset - 0.85 * self.height,
            Key::PageDown => self.offset + 0.85 * self.height,
            Key::Home => 0.,
            Key::End => self.max,
            _ => self.offset,
        }
        .clamp(0., self.max)
    }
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
    fn can_attach(&self) -> bool {
        self.query.is_empty()
            && self.history.is_empty()
            && self.task.is_none()
            && self.quick_session.is_none()
    }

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
            (
                self.can_attach(),
                Command::Copy,
                if self.attachment.label().is_some() {
                    "Detach Clipboard"
                } else {
                    "Attach Clipboard…"
                },
            ),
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
        if self.attachment.reviewing() {
            self.attachment.review(ui, app, &mut self.notice);
            self.chat_focus = false;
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
            copy = i.consume_key(cmd | Modifiers::SHIFT, Key::C)
                || (i.modifiers.command
                    && i.modifiers.shift
                    && i.events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Copy)));
            if copy {
                i.events.retain(|event| !matches!(event, egui::Event::Copy));
            }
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
            self.attachment = Default::default();
            self.chat_focus = false;
        }
        if switch {
            self.chat_actions = false;
            let _ = app.set_mode("ai-model");
            return;
        }
        if copy && self.can_attach() && !reset {
            self.chat_actions = false;
            self.chat_focus = false;
            self.notice = self.attachment.toggle(app).into();
            if self.attachment.reviewing() {
                ui.ctx().request_repaint();
                return;
            }
        } else if (copy || paste)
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
                    self.notice = "Copied answer".into();
                }
            }
        } else if copy && !reset {
            self.notice = "No answer to copy".into();
        } else if paste && !self.demo {
            self.notice = "No answer to paste".into();
        }
        let nav = if self.chat_actions || was_open || self.history.is_empty() {
            None
        } else {
            transcript_key(ui)
        };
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
        if let Some(label) = self
            .attachment
            .label()
            .or_else(|| self.selection.then(|| CONTEXT.to_owned()))
        {
            ui.add_space(5.);
            if ui
                .horizontal(|ui| {
                    ui.add_space(4.);
                    ui.add(
                        egui::Button::new(
                            RichText::new(format!("  ≡   {label}       ×  "))
                                .size(12.)
                                .color(DIM),
                        )
                        .fill(CHIP)
                        .corner_radius(12)
                        .min_size(vec2(220., 22.)),
                    )
                    .clicked()
                })
                .inner
            {
                self.selection = false;
                self.attachment.discard_draft();
            }
            ui.add_space(15.);
        }
        if !self.notice.is_empty() {
            ui.colored_label(AMBER, &self.notice);
        }
        if !self.demo {
            let scope = if self.attachment.label().is_some() {
                "Send this message and the attached text"
            } else {
                "Send this message and up to eight recent exchanges"
            };
            ui.weak(format!("{scope} to {}", self.provider.endpoint));
        }
        let ready = !busy
            && !self.demo
            && (self.provider.opencode || !self.provider.model.is_empty())
            && !self.query.trim().is_empty()
            && self.query.len() <= 16384;
        egui::TopBottomPanel::bottom("chat_actions")
            .exact_height(30.)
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
                    ui.add_space(12.);
                    let (r, click) = ui.allocate_exact_size(vec2(11., 16.), egui::Sense::click());
                    let center = r.center();
                    let stroke = egui::Stroke::new(1.2_f32, Color32::from_rgb(192, 213, 242));
                    ui.painter().rect_stroke(
                        egui::Rect::from_center_size(center - vec2(0., 1.), vec2(9., 7.)),
                        2.,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                    ui.painter()
                        .line_segment([center + vec2(-1., 2.), center + vec2(-3., 5.)], stroke);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(model.chars().take(35).collect::<String>())
                                    .size(12.5)
                                    .color(DIM),
                            )
                            .frame(false),
                        )
                        .clicked()
                        || click.clicked()
                    {
                        let _ = app.set_mode("ai-model");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ctrl = if cfg!(target_os = "macos") {
                            "Cmd"
                        } else {
                            "Ctrl"
                        };
                        ui.add_space(9.);
                        ui.spacing_mut().item_spacing.x = 9.;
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
                                self.cancel_chat();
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
        let id = ui.id().with("chat-position");
        let previous = ui
            .data(|data| data.get_temp::<Transcript>(id))
            .unwrap_or_default();
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("chat-transcript")
            .stick_to_bottom(!self.demo && nav.is_none());
        if let Some(key) = nav {
            scroll = scroll.vertical_scroll_offset(previous.step(key));
        }
        let pending = self.task.as_ref().and_then(|task| task.prompt.as_deref());
        let viewport = ui.available_height();
        let transcript = scroll.show(ui, |ui| {
            Frame::new()
                .inner_margin(egui::Margin::symmetric(4, 0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let turns = self
                        .history
                        .iter()
                        .map(|(q, a)| (q.as_str(), Some(a.as_str())))
                        .chain(pending.map(|prompt| (prompt, None)));
                    let mut anchor = 0.0;
                    for (index, (q, a)) in turns.enumerate() {
                        if index > 0 {
                            // Keep the prompt clear of the 22pt top fade, allowing
                            // for the 10pt inset above the transcript.
                            anchor = (ui.cursor().top() - ui.min_rect().top() - 12.).max(0.);
                        }
                        Frame::new()
                            .fill(CARD)
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(7, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if index == 0
                                    && let Some(label) = self.attachment.sent_label()
                                {
                                    ui.label(RichText::new(label).size(14.5).color(DIM));
                                    ui.add_space(2.);
                                }
                                ui.label(RichText::new(q).size(14.7).color(FG));
                            });
                        ui.add_space(5.);
                        if let Some(a) = a {
                            answer(ui, a, self.demo);
                        } else {
                            ui.weak("Waiting for a reply…");
                        }
                    }
                    // A short follow-up still has a full page of reading room.
                    // Existing scroll position wins once the reader moves up.
                    if anchor > 0. {
                        ui.set_min_height(anchor + viewport);
                    }
                    if previous.latest && nav.is_none() {
                        ui.scroll_to_rect_animation(
                            ui.min_rect(),
                            Some(Align::BOTTOM),
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                });
        });
        let height = transcript.inner_rect.height();
        let mut position = Transcript {
            offset: transcript.state.offset.y,
            height,
            max: (transcript.content_size.y - height).max(0.),
            latest: false,
        };
        if position.max - position.offset > 60. && !self.chat_actions {
            let area = egui::Rect::from_center_size(
                transcript.inner_rect.center_bottom() - vec2(0., 18.),
                vec2(86., 26.),
            );
            if ui
                .put(area, egui::Button::new("↓  Latest").corner_radius(13.))
                .clicked()
            {
                position.latest = true;
                ui.ctx().request_repaint();
            }
        }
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
            let outbound = match self.attachment.prompt(app, &q) {
                Ok(text) => text,
                Err(message) => {
                    self.notice = message.into();
                    return;
                }
            };
            self.start(ui.ctx(), move |stop| {
                p.ask_desktop(&h, &outbound, stop)
                    .map(|(answer, session)| Reply::Chat(q, answer, session))
            });
            if let Some(task) = &mut self.task {
                task.prompt = Some(std::mem::take(&mut self.query));
                position.latest = true;
                ui.ctx().request_repaint();
            } else if self.history.is_empty() {
                self.attachment = Default::default();
            }
        }
        ui.data_mut(|data| data.insert_temp(id, position));
    }
}

#[test]
fn transcript_navigation_matches_two_lines_and_85_percent_pages() {
    use egui::Key;
    let position = Transcript {
        offset: 120.,
        height: 200.,
        max: 350.,
        latest: false,
    };
    assert_eq!(position.step(Key::ArrowUp), 76.);
    assert_eq!(position.step(Key::ArrowDown), 164.);
    assert_eq!(position.step(Key::PageUp), 0.);
    assert_eq!(position.step(Key::PageDown), 290.);
    assert_eq!(position.step(Key::Home), 0.);
    assert_eq!(position.step(Key::End), 350.);
}

#[test]
fn wrapped_code_chips_preserve_selectable_text_and_do_not_emit_commands() {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(116., 300.),
        )),
        ..Default::default()
    };
    let output = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            prose(ui, "日本語 `wrapped_identifier_with_長い名前` end");
        });
    });
    assert!(output.platform_output.commands.is_empty());
    let mut found = false;
    let mut chips = 0;
    for shape in &output.shapes {
        match &shape.shape {
            egui::Shape::Text(t) => {
                found |= t.galley.text() == "日本語 wrapped_identifier_with_長い名前 end"
            }
            egui::Shape::Vec(shapes) => {
                chips += shapes
                    .iter()
                    .filter(|s| matches!(s,egui::Shape::Rect(r) if r.fill==CHIP))
                    .count()
            }
            _ => {}
        }
    }
    assert!(found && chips > 1);
}

#[test]
fn transcript_arrows_page_and_home_work_with_a_focused_draft() {
    use egui::{Key, Modifiers};
    let app = &mut Launcher::new(Default::default(), true);
    app.mode = "ai".into();
    let ctx = egui::Context::default();
    let mut panel = ServicesPanel::default();
    panel.enter(app, &ctx);
    panel.history = vec![("question".into(), SAMPLE.repeat(5))];
    panel.query = "Unsent".into();
    let mut frame = |key: Option<Key>, modifiers: Modifiers| {
        let mut state = Transcript::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(750., 460.),
            )),
            modifiers,
            events: key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    modifiers,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                })
                .collect(),
            ..Default::default()
        };
        let result = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.chat(ui, app);
                state = ui
                    .data(|d| d.get_temp(ui.id().with("chat-position")))
                    .unwrap();
            });
        });
        assert!(result.platform_output.commands.is_empty());
        state
    };
    let start = frame(None, Modifiers::NONE);
    assert!(start.max > start.height && start.offset == 0.);
    assert_eq!(frame(Some(Key::ArrowDown), Modifiers::NONE).offset, 44.);
    let page = frame(Some(Key::ArrowDown), Modifiers::ALT);
    assert!((page.offset - 44. - start.height * 0.85).abs() < 1.);
    let end = frame(Some(Key::End), Modifiers::NONE);
    assert_eq!(end.offset, end.max);
    assert_eq!(frame(Some(Key::ArrowUp), Modifiers::COMMAND).offset, 0.);
    assert_eq!(panel.query, "Unsent");
    assert!(panel.task.is_none());
}

#[test]
fn follow_up_anchors_a_short_prompt_and_respects_scroll_and_new_draft() {
    use egui::{Key, Modifiers};
    let app = &mut Launcher::new(Default::default(), false);
    let ctx = egui::Context::default();
    let (sender, incoming) = mpsc::sync_channel(1);
    let mut panel = ServicesPanel {
        history: vec![("First".into(), SAMPLE.repeat(2))],
        task: Some(Task {
            prompt: Some("Next".into()),
            incoming,
            cancel: Cancel::default(),
        }),
        ..Default::default()
    };
    let mut frame = |panel: &mut ServicesPanel, up: bool| {
        let mut state = Transcript::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(750., 460.),
            )),
            events: if up {
                vec![egui::Event::Key {
                    key: Key::ArrowUp,
                    modifiers: Modifiers::NONE,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                }]
            } else {
                vec![]
            },
            ..Default::default()
        };
        let result = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.chat(ui, app);
                state = ui
                    .data(|d| d.get_temp(ui.id().with("chat-position")))
                    .unwrap();
            });
        });
        assert!(result.platform_output.commands.is_empty());
        state
    };
    let pending = frame(&mut panel, false);
    assert!(pending.max > pending.height && pending.offset == pending.max);
    let held = frame(&mut panel, true);
    assert_eq!(held.offset, pending.max - 44.);
    panel.query = "Next draft".into();
    sender
        .send(Ok(Reply::Chat("Next".into(), SAMPLE.repeat(3), None)))
        .ok()
        .unwrap();
    panel.poll();
    let finished = frame(&mut panel, false);
    assert!(finished.max > pending.max);
    assert_eq!(finished.offset, held.offset);
    assert_eq!(panel.query, "Next draft");
}

#[test]
fn cancel_or_error_restores_prompt_only_if_composer_is_empty() {
    for (draft, expected) in [("", "Pending"), ("New draft", "New draft")] {
        for cancel in [false, true] {
            let (sender, incoming) = mpsc::sync_channel(1);
            let mut panel = ServicesPanel {
                task: Some(Task {
                    prompt: Some("Pending".into()),
                    incoming,
                    cancel: Cancel::default(),
                }),
                query: draft.into(),
                ..Default::default()
            };
            if cancel {
                assert!(panel.chat_back());
            } else {
                assert!(sender.send(Err("Failed".into())).is_ok());
                panel.poll();
            }
            assert_eq!(panel.query, expected);
            assert!(panel.task.is_none() && panel.history.is_empty());
        }
    }
}

#[test]
fn direct_drafts_start_clean_without_dispatching_or_replaying_a_demo_exchange() {
    let ctx = egui::Context::default();
    let mut app = Launcher::new(Default::default(), true);
    app.mode = "ai".into();
    let mut panel = ServicesPanel::default();
    for prompt in ["", "gh what is 14% of 380"] {
        panel.prefill_prompt(&app, &ctx, prompt);
        assert_eq!(panel.query, prompt);
        assert!(panel.chat_focus && !panel.selection);
        assert!(panel.task.is_none() && panel.history.is_empty());
    }
}
