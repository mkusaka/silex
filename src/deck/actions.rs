//! Clipboard shortcuts run before focused text editing. Opening the menu is inert.
use super::{Deck, Draft, Kind, Launcher, egui};
use egui::{Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Copy,
    Paste,
    Pin,
    Inspect,
    Question,
    Snippet,
    Toggle,
    Transform(super::transforms::Transform),
    Review,
    Together(bool),
    Next,
    Delete,
    Markdown,
    Open,
}

impl Deck {
    fn commands(&self) -> Vec<(Action, &'static str)> {
        use Action::*;
        let Some(index) = self.selected else {
            return vec![];
        };
        let item = &self.history.items[index];
        let mut items = Vec::new();
        if item.kind != Kind::Image || item.png().is_some() {
            items.extend([
                (
                    Paste,
                    if item.kind == Kind::Image {
                        "Paste image in 3s"
                    } else {
                        "Paste"
                    },
                ),
                (
                    Copy,
                    if item.kind == Kind::Image {
                        "Copy image"
                    } else {
                        "Copy"
                    },
                ),
                (
                    Toggle,
                    if self.queue.contains(&index) {
                        "Remove from deck"
                    } else {
                        "Add to deck"
                    },
                ),
            ]);
        }
        if item.kind != Kind::Image {
            if item.kind == Kind::Link {
                items.extend([(Markdown, "Copy Markdown Link"), (Open, "Open Link")]);
            }
            super::transforms::append_actions(item, &mut items);
            items.push((Snippet, "Save as snippet…"));
            if item.text.len() <= 16384 {
                items.push((Question, "Ask AI…"));
            }
        }
        if item.kind == Kind::Image || !item.html.is_empty() || !item.rtf.is_empty() {
            items.push((
                Inspect,
                if item.kind == Kind::Image {
                    "Image / OCR…"
                } else {
                    "Formats…"
                },
            ));
        }
        items.push((Pin, if item.pinned { "Unpin" } else { "Pin" }));
        items.push((Review, "Paste Deck"));
        if !self.queue.is_empty() {
            items.push((Next, "Paste next"));
            if self.queue.len() > 1 {
                items.extend([
                    (Together(false), "Paste Together…"),
                    (Together(true), "Paste as Markdown List…"),
                ]);
            }
        }
        items.push((Delete, "Delete…"));
        items
    }

    pub(super) fn input(&mut self, ui: &egui::Ui, app: &Launcher) -> Option<Action> {
        use Action::*;
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        if key(cmd, Key::K) {
            self.actions = !self.actions;
            self.cursor = 0;
            self.scroll_actions = true;
            return None;
        }
        let down = key(plain, Key::ArrowDown);
        let up = key(plain, Key::ArrowUp);
        if self.actions {
            let commands = self.commands();
            self.scroll_actions |= down || up;
            self.cursor = (self.cursor + usize::from(down))
                .saturating_sub(usize::from(up))
                .min(commands.len().saturating_sub(1));
            return if key(plain, Key::Enter) {
                commands.get(self.cursor).map(|r| r.0)
            } else {
                None
            };
        }
        if up || down {
            let old = self
                .visible
                .iter()
                .position(|&id| Some(id) == self.selected)
                .unwrap_or_default();
            let new = (old + usize::from(down))
                .saturating_sub(usize::from(up))
                .min(self.visible.len().saturating_sub(1));
            self.selected = self.visible.get(new).copied();
            self.scroll = true;
            self.links.confirming = None;
            self.confirm = None;
            self.notice.clear();
        }
        for (n, digit) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if key(cmd, digit) {
                self.selected = Some(*self.visible.get(n)?);
                self.scroll = true;
                self.confirm = None;
                self.links.confirming = None;
                return Some(Paste);
            }
        }
        for (m, k, a) in [
            (cmd, Key::D, Review),
            (cmd, Key::Enter, Together(false)),
            (cmd, Key::P, Pin),
            (cmd, Key::Y, Inspect),
            (cmd, Key::J, Question),
            (cmd, Key::S, Snippet),
            (cmd | Modifiers::SHIFT, Key::M, Markdown),
            (cmd, Key::O, Open),
            (Modifiers::ALT | Modifiers::SHIFT, Key::Enter, Paste),
            (Modifiers::ALT, Key::Enter, Toggle),
            (Modifiers::SHIFT, Key::Enter, Next),
        ] {
            if key(m, k) {
                return Some(a);
            }
        }
        if key(plain, Key::Enter) {
            return Some(
                if app
                    .options
                    .get("clipboard.enter_action")
                    .is_some_and(|v| v == "copy")
                {
                    Copy
                } else {
                    Paste
                },
            );
        }
        if ui.input_mut(|i| {
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            if copy && self.query.is_empty() {
                i.events.retain(|e| !matches!(e, egui::Event::Copy));
                true
            } else {
                false
            }
        }) {
            return Some(Copy);
        }
        None
    }

    pub(super) fn footer(
        &mut self,
        ui: &mut egui::Ui,
        was_open: bool,
        app: &Launcher,
    ) -> Option<Action> {
        use Action::*;
        let mut act = None;
        let i = self.selected?;
        let clip = &self.history.items[i];
        let queued = self.queue.contains(&i);
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let enter_copy = app
            .options
            .get("clipboard.enter_action")
            .is_some_and(|v| v == "copy");
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(30.);
            ui.weak("   Clipboard");
            if self.confirm == Some(i) {
                if ui.button("Confirm delete").clicked() {
                    act = Some(Delete);
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
                return;
            }
            if (clip.kind != Kind::Image || clip.png().is_some())
                && ui
                    .add(
                        egui::Button::new(if queued {
                            "Remove from deck"
                        } else {
                            "Add to deck"
                        })
                        .frame(false)
                        .small(),
                    )
                    .clicked()
            {
                act = Some(Toggle);
            }
            if !self.queue.is_empty()
                && ui
                    .button(format!("Paste Deck · {}", self.queue.len()))
                    .clicked()
            {
                act = Some(Review);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                use crate::desktop::results::shortcut;
                ui.visuals_mut().override_text_color = Some(egui::Color32::from_gray(175));
                if shortcut(ui, "Actions", &[modifier, "K"]).clicked() {
                    self.actions = !self.actions;
                    self.cursor = 0;
                    self.scroll_actions = true;
                }
                if clip.kind != Kind::Image {
                    if shortcut(ui, "Paste", if enter_copy { &[] } else { &["Enter"] }).clicked() {
                        act = Some(Paste);
                    }
                    let keys: &[&str] = if enter_copy {
                        &["Enter"]
                    } else if self.query.is_empty() {
                        &[modifier, "C"]
                    } else {
                        &[]
                    };
                    if shortcut(ui, "Copy", keys).clicked() {
                        act = Some(Copy);
                    }
                } else if ui.button("Image / OCR…").clicked() {
                    act = Some(Inspect);
                }
            });
        });
        if self.actions {
            let area = egui::Area::new("deck-actions".into())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -43.))
                .movable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(245.);
                        let scroll = std::mem::take(&mut self.scroll_actions);
                        egui::ScrollArea::vertical()
                            .max_height((ui.ctx().content_rect().height() - 76.).clamp(96., 320.))
                            .show(ui, |ui| {
                                for (n, (a, label)) in self.commands().into_iter().enumerate() {
                                    let row = ui.selectable_label(n == self.cursor, label);
                                    if scroll && n == self.cursor {
                                        row.scroll_to_me(None);
                                    }
                                    if row.clicked() {
                                        act = Some(a);
                                    }
                                }
                            });
                    });
                });
            if was_open && area.response.clicked_elsewhere() {
                self.actions = false;
            }
        }
        act
    }

    pub(super) fn run(&mut self, ctx: &egui::Context, app: &Launcher, action: Action) {
        use Action::*;
        self.actions = false;
        match action {
            Review => {
                self.open_stack(false);
                return;
            }
            Next => {
                self.paste_at(ctx, app, 0);
                return;
            }
            Together(markdown) => {
                if self.queue.len() > 1 {
                    self.open_stack(false);
                    self.open_together(markdown);
                }
                return;
            }
            _ => {}
        }
        let Some(i) = self.selected else { return };
        let clip = &self.history.items[i];
        let text = clip.kind != Kind::Image;
        self.notice.clear();
        match action {
            Toggle => self.toggle(i),
            Paste | Copy if !text => self.send_image(ctx, app, i, None, action == Paste),
            Pin => self.edit(app, i, false),
            Delete if self.confirm == Some(i) => self.edit(app, i, true),
            Delete => self.confirm = Some(i),
            Inspect if !text || !clip.html.is_empty() || !clip.rtf.is_empty() => {
                self.media.open(ctx, i, clip)
            }
            Snippet if text => self.draft = Some(Draft::Snippet(clip.text.clone())),
            Question if text && clip.text.len() <= 16384 => {
                self.draft = Some(Draft::Question(clip.text.clone()))
            }
            Transform(transform) if text => {
                let Some(result) = transform.apply(&clip.text) else {
                    self.notice = "Nothing to transform".into();
                    return;
                };
                if app.demo {
                    self.notice = "Demo · no clipboard changes".into();
                } else if crate::clipboard_os::SUPPORTED {
                    self.notice = crate::clipboard_os::paste_back(ctx, app, &result).map_or_else(
                        |e| e,
                        |()| "Switch to the target window within 3 seconds".into(),
                    );
                } else {
                    ctx.copy_text(result);
                    self.notice = "Copied transformed text".into();
                }
            }
            Copy | Paste | Markdown | Open if app.demo => {
                self.notice = "Demo · no clipboard changes".into()
            }
            Copy if text => {
                ctx.copy_text(clip.text.clone());
                self.notice = "Copied".into();
            }
            Paste if text => {
                self.notice = crate::clipboard_os::paste_back(ctx, app, &clip.text).map_or_else(
                    |e| e,
                    |_| "Switch to the target window within 3 seconds".into(),
                );
            }
            Markdown if clip.kind == Kind::Link => {
                if let Some(md) = self.links.lookup(clip).and_then(|c| c.markdown(&clip.text)) {
                    ctx.copy_text(md);
                    self.notice = "Copied Markdown".into();
                }
            }
            Open if clip.kind == Kind::Link => {
                if let Ok(url) = url::Url::parse(&clip.text)
                    && matches!(url.scheme(), "https" | "http")
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
                {
                    self.notice = silex::platform::open(url.as_str())
                        .err()
                        .unwrap_or_default();
                }
            }
            _ => self.notice = "Action unavailable for this clip".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_search_supports_selection_review_and_queued_paste_without_os_access() {
        let app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut deck = Deck::default();
        let draw = |deck: &mut Deck, events| {
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
                },
            );
            assert!(output.platform_output.commands.is_empty());
        };
        let key = |key, modifiers| {
            vec![egui::Event::Key {
                key,
                modifiers,
                physical_key: None,
                pressed: true,
                repeat: false,
            }]
        };
        draw(&mut deck, vec![]);
        draw(&mut deck, key(Key::ArrowDown, Modifiers::NONE));
        assert_eq!(deck.selected, Some(1));
        draw(&mut deck, key(Key::Enter, Modifiers::ALT));
        assert_eq!(deck.queue, [1]);
        draw(&mut deck, key(Key::K, Modifiers::COMMAND));
        assert!(deck.actions);
        draw(&mut deck, key(Key::ArrowDown, Modifiers::NONE));
        assert_eq!(deck.cursor, 1);
        assert_eq!(deck.selected, Some(1));
        assert!(deck.back());
        deck.run(&ctx, &app, Action::Review);
        draw(&mut deck, vec![]);
        assert!(deck.preview && deck.prepared.is_none());
        assert!(deck.back());
        assert!(!deck.preview);
        draw(&mut deck, key(Key::Enter, Modifiers::SHIFT));
        assert!(deck.queue.is_empty());
        assert!(deck.notice.contains("Demo"));
        draw(&mut deck, key(Key::Num4, Modifiers::COMMAND));
        assert_eq!(deck.selected, Some(3));
        deck.run(&ctx, &app, Action::Delete);
        assert_eq!(deck.confirm, Some(3));
        assert!(deck.back());
        assert_eq!(deck.history.items.len(), 9);
        assert!(!deck.back());
    }
}

#[test]
fn transform_actions_are_contextual_and_demo_never_writes_or_mutates() {
    use super::transforms::Transform::*;
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.load(&app);
    deck.selected = Some(0);
    let has = |d: &Deck, kind| {
        d.commands()
            .iter()
            .any(|(a, _)| *a == Action::Transform(kind))
    };
    assert!(has(&deck, SingleLine));
    assert!(!has(&deck, PrettyJson));
    deck.history.items[0].text = r#"{"k":1}"#.into();
    assert!(has(&deck, PrettyJson));
    assert!(!has(&deck, SingleLine));
    deck.history.items[0].kind = Kind::Link;
    deck.history.items[0].text = "https://example.org/?utm_source=news".into();
    assert!(has(&deck, CleanLink));
    let ctx = egui::Context::default();
    let output = ctx.run(Default::default(), |ctx| {
        deck.run(ctx, &app, Action::Transform(CleanLink))
    });
    assert!(output.platform_output.commands.is_empty());
    assert!(deck.notice.contains("Demo"));
    assert!(deck.history.items[0].text.contains("utm_source"));
    deck.history.items[0].kind = Kind::Image;
    assert!(!has(&deck, CleanLink));
    assert!(!has(&deck, Trim));
}
