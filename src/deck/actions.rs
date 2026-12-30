//! Clipboard shortcuts run before focused text editing. Opening the menu is inert.
mod menu;
use super::{Deck, Draft, Kind, Launcher, egui};
use egui::{Key, Modifiers};
pub(super) use menu::{Menu, ranked};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Copy,
    CopyDetails,
    Paste,
    Plain,
    ClearStack,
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
    ClearUnpinned,
    Markdown,
    Open,
}

fn question(clip: &super::Clip) -> Option<&str> {
    let raw = if clip.kind == Kind::Image {
        clip.ocr.as_deref()?
    } else {
        clip.text.as_str()
    };
    if raw.trim().is_empty() {
        return None;
    }
    Some(raw)
}

impl Deck {
    fn details(&self, clip: &super::Clip) -> Option<String> {
        if clip.kind == Kind::Image {
            return clip.ocr.as_ref().filter(|s| !s.trim().is_empty()).cloned();
        }
        let card = self.links.lookup(clip)?;
        let text = if card.body.is_empty() {
            card.title
        } else {
            card.body
        };
        (!text.is_empty()).then_some(text)
    }
    fn queue_commands(&self, items: &mut Vec<(Action, &'static str)>) {
        use Action::*;
        items.push((Review, "Open Paste Deck"));
        if !self.queue.is_empty() {
            items.push((Next, "Paste Next from Stack"));
            if self.queue.len() > 1 {
                items.extend([
                    (Together(false), "Paste Together (Newlines)"),
                    (Together(true), "Paste Together (Markdown List)"),
                ]);
            }
            items.push((ClearStack, "Clear Paste Stack"));
        }
    }

    fn commands(&self) -> Vec<(Action, &'static str)> {
        use Action::*;
        let mut items = Vec::new();
        let Some(index) = self.selected else {
            if !self.queue.is_empty() {
                self.queue_commands(&mut items);
            }
            return items;
        };
        let item = &self.history.items[index];
        if item.kind != Kind::Image || item.has_png() {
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
                        "Copy to Clipboard"
                    },
                ),
            ]);
        }
        if item.kind == Kind::Image {
            items.push((
                Inspect,
                if cfg!(target_os = "macos") {
                    "Quick Look Image"
                } else {
                    "Preview Image"
                },
            ));
        } else if item.kind == Kind::Link {
            items.extend([(Open, "Open in Browser"), (Markdown, "Copy Markdown Link")]);
        }
        if self.details(item).is_some() {
            items.push((
                CopyDetails,
                if item.kind == Kind::Image {
                    "Copy Image Text"
                } else {
                    "Copy Body Text"
                },
            ));
        }
        if item.kind != Kind::Image {
            items.push((Plain, "Paste as Plain Text"));
            super::transforms::append_actions(item, &mut items);
            items.push((Snippet, "Save as Snippet…"));
        }
        if question(item).is_some() {
            items.push((Question, "Ask AI About This Clip…"));
        }
        items.push((
            Pin,
            if item.pinned {
                "Unpin Entry"
            } else {
                "Pin Entry"
            },
        ));
        if item.kind != Kind::Image || item.has_png() {
            items.push((
                Toggle,
                if self.queue.contains(&index) {
                    "Remove from Paste Stack"
                } else {
                    "Add to Paste Stack"
                },
            ));
        }
        self.queue_commands(&mut items);
        if item.kind != Kind::Image && (!item.html.is_empty() || !item.rtf.is_empty()) {
            items.push((Inspect, "Formats…"));
        }
        items.push((Delete, "Delete Entry…"));
        if self.history.items.iter().any(|c| !c.pinned) {
            items.push((ClearUnpinned, "Clear Unpinned…"));
        }
        items
    }

    pub(super) fn input(&mut self, ui: &egui::Ui, app: &Launcher) -> Option<Action> {
        use Action::*;
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        if key(cmd, Key::K) {
            self.actions = !self.actions;
            self.reset_actions();
            return None;
        }
        if self.actions {
            return None;
        }
        self.move_selection(ui);
        if self.query.is_empty() && key(cmd, Key::Backspace) {
            self.confirm = None;
            return Some(Delete);
        }
        // egui-winit maps both Command-C chords to Event::Copy.
        if key(cmd | Modifiers::SHIFT, Key::C)
            || ui.input(|i| {
                i.modifiers.command
                    && i.modifiers.shift
                    && i.events.iter().any(|e| matches!(e, egui::Event::Copy))
            })
        {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Copy)));
            return Some(
                if self
                    .selected
                    .is_some_and(|id| self.details(&self.history.items[id]).is_some())
                {
                    CopyDetails
                } else {
                    Copy
                },
            );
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
            (Modifiers::ALT | Modifiers::SHIFT, Key::Enter, Plain),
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
        let mut toggle_menu = false;
        let clip = self.selected.and_then(|i| self.history.items.get(i));
        let stacked = !self.queue.is_empty();
        if clip.is_none() && !stacked {
            return None;
        }
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let enter_copy = app
            .options
            .get("clipboard.enter_action")
            .is_some_and(|v| v == "copy");
        ui.add_space(2.);
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(30.);
            ui.add_space(9.);
            let (icon, _) = ui.allocate_exact_size(egui::vec2(12., 16.), egui::Sense::hover());
            let stroke = egui::Stroke::new(1.2_f32, ui.visuals().weak_text_color());
            ui.painter().rect_stroke(
                icon.shrink2(egui::vec2(1., 2.)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            ui.painter().rect_filled(
                egui::Rect::from_center_size(
                    icon.center_top() + egui::vec2(0., 2.),
                    egui::vec2(6., 3.),
                ),
                1.,
                stroke.color,
            );
            ui.weak("Clipboard");
            if self.confirm.is_some() && self.confirm == self.selected {
                if ui.button("Confirm delete").clicked() {
                    act = Some(Delete);
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                use crate::desktop::results::shortcut;
                ui.visuals_mut().override_text_color = Some(egui::Color32::from_gray(175));
                ui.add_space(9.);
                if shortcut(ui, "Actions", &[modifier, "K"]).clicked() {
                    toggle_menu = true;
                }
                let alt = if cfg!(target_os = "macos") {
                    "Opt"
                } else {
                    "Alt"
                };
                let can_send = clip.is_some_and(|c| c.kind != Kind::Image || c.has_png());
                if stacked {
                    if can_send && shortcut(ui, "Stack", &[alt, "Enter"]).clicked() {
                        act = Some(Toggle);
                    }
                    if shortcut(ui, "Deck", &[modifier, "D"]).clicked() {
                        act = Some(Review);
                    }
                    if shortcut(ui, "Paste Next", &["Shift", "Enter"]).clicked() {
                        act = Some(Next);
                    }
                    return;
                }
                let image = clip.is_some_and(|c| c.kind == Kind::Image);
                if can_send {
                    let primary = if enter_copy { "Copy" } else { "Paste" };
                    if shortcut(ui, primary, &["Enter"]).clicked() {
                        act = Some(if enter_copy { Copy } else { Paste });
                    }
                    if enter_copy {
                        if image {
                            if shortcut(ui, "Paste", &[]).clicked() {
                                act = Some(Paste);
                            }
                        } else if shortcut(ui, "Paste Plain", &[alt, "Shift", "Enter"]).clicked() {
                            act = Some(Plain);
                        }
                    } else {
                        let keys: &[&str] = if self.query.is_empty() {
                            &[modifier, "C"]
                        } else {
                            &[]
                        };
                        if shortcut(ui, "Copy", keys).clicked() {
                            act = Some(Copy);
                        }
                    }
                }
                if image
                    && shortcut(
                        ui,
                        if cfg!(target_os = "macos") {
                            "Quick Look"
                        } else {
                            "Preview"
                        },
                        &[modifier, "Y"],
                    )
                    .clicked()
                {
                    act = Some(Inspect);
                }
            });
        });
        if toggle_menu {
            self.actions = !self.actions;
            self.reset_actions();
        }
        if self.actions {
            let area = egui::Area::new("deck-actions".into())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -43.))
                .movable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(295.);
                        act = self.action_menu(ui, app.demo);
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
            ClearStack => {
                self.clear_stack();
                return;
            }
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
        if matches!(action, Copy | Paste)
            && self.media.review_rich(
                ctx,
                app,
                i,
                clip,
                if action == Copy {
                    super::media::RichAction::Copy
                } else {
                    super::media::RichAction::Paste
                },
            )
        {
            return;
        }
        match action {
            Toggle => self.toggle(i),
            Paste | Copy if !text => self.send_image(ctx, app, i, None, action == Paste),
            Pin => self.edit(app, i, false),
            Delete if self.confirm == Some(i) => self.edit(app, i, true),
            Delete => self.confirm = Some(i),
            Inspect if !text || !clip.html.is_empty() || !clip.rtf.is_empty() => {
                self.menu.restore_focus = true;
                self.media.open(ctx, i, clip)
            }
            Snippet if text => self.draft = Some(Draft::Snippet(clip.text.clone())),
            ClearUnpinned => {
                self.confirm_clear = true;
                self.confirm = None;
            }
            Question => match question(clip) {
                Some(context) if context.len() > 16_384 => {
                    self.notice = "Choose a shorter clip. The message limit is 16 KiB.".into();
                }
                Some(context) => self.draft = Some(Draft::Question(context.to_owned())),
                None => self.notice = "No text to ask about".into(),
            },
            CopyDetails => {
                if let Some(value) = self.details(clip) {
                    if app.demo {
                        self.notice = "Demo · no clipboard changes".into();
                    } else {
                        ctx.copy_text(value);
                        self.notice = "Copied preview text".into();
                    }
                } else {
                    self.notice = "No preview text to copy".into();
                }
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
            Copy | Paste | Plain | Markdown | Open if app.demo => {
                self.notice = "Demo · no clipboard changes".into()
            }
            Copy if text => {
                ctx.copy_text(clip.text.clone());
                self.notice = "Copied".into();
            }
            Paste | Plain if text => {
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

#[test]
fn contextual_actions_preserve_markup_boundaries_and_use_ocr_instead_of_pixels() {
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.load(&app);
    let ctx = egui::Context::default();
    deck.selected = Some(0);
    deck.history.items[0].text = format!("{}日", "x".repeat(16383));
    deck.run(&ctx, &app, Action::Question);
    assert!(deck.draft.is_none());
    assert!(deck.notice.contains("16 KiB"));
    deck.history.items[0].text = "Short question".into();
    deck.run(&ctx, &app, Action::Question);
    assert!(matches!(deck.draft.take(),Some(Draft::Question(s)) if s=="Short question"));
    deck.history.items[0].kind = Kind::Image;
    deck.history.items[0].text = "PNG1:synthetic".into();
    deck.run(&ctx, &app, Action::Question);
    assert!(deck.draft.is_none());
    deck.history.items[0].ocr = Some("recognized fragment".into());
    deck.run(&ctx, &app, Action::Question);
    assert!(matches!(deck.draft.take(),Some(Draft::Question(s)) if s=="recognized fragment"));
    assert_eq!(
        deck.details(&deck.history.items[0]).as_deref(),
        Some("recognized fragment")
    );
    let link = &mut deck.history.items[1];
    let mut meta = silex::link_preview::Card::decode(&link.link).unwrap();
    meta.body.clear();
    link.link = meta.encode();
    assert_eq!(
        deck.details(&deck.history.items[1]),
        Some(meta.title.clone())
    );
    meta.body = "Read the comments".into();
    deck.history.items[1].link = meta.encode();
    assert_eq!(deck.details(&deck.history.items[1]), Some(meta.body));
    let raw = egui::RawInput {
        modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
        events: vec![egui::Event::Copy],
        ..Default::default()
    };
    let output = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            assert!(deck.input(ui, &app) == Some(Action::CopyDetails));
            assert!(ui.input(|i| i.events.is_empty()));
        });
    });
    assert!(output.platform_output.commands.is_empty());
    let output = ctx.run(Default::default(), |ctx| {
        deck.run(ctx, &app, Action::CopyDetails)
    });
    assert!(output.platform_output.commands.is_empty());
}

#[test]
fn clear_is_confirmed_across_filters_and_preserves_pinned_queue_order() {
    let app = Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    deck.load(&app);
    let ctx = egui::Context::default();
    deck.history.items[1].pinned = true;
    deck.history.items[5].pinned = true;
    deck.queue = vec![5, 2, 1];
    deck.query = "from:browser".into();
    deck.filter();
    deck.run(&ctx, &app, Action::ClearUnpinned);
    assert!(deck.confirm_clear && deck.back());
    deck.clear_unpinned(&app);
    assert_eq!(deck.history.items.len(), 9);
    deck.run(&ctx, &app, Action::ClearUnpinned);
    deck.clear_unpinned(&app);
    assert_eq!(deck.history.items.len(), 2);
    assert_eq!(deck.visible, [0]);
    assert_eq!(deck.queue, [1, 0]);
    assert!(deck.history.items.iter().all(|c| c.pinned));
}
