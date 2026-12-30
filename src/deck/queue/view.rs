use super::*;
use egui::{Color32, vec2};
impl Deck {
    fn together_view(&mut self, ui: &mut egui::Ui, app: &Launcher) -> Option<Command> {
        use Command::*;
        let prepared = self.prepared.get_or_insert_with(|| {
            let images = self
                .queue
                .iter()
                .filter(|&&i| self.history.items[i].kind == Kind::Image)
                .count();
            if images > 0 {
                Err(format!(
                    "Paste Together requires text. Paste or drop the image cards first ({images})."
                ))
            } else {
                self.history.together(&self.queue, self.markdown)
            }
        });
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!self.markdown, "Lines").clicked() {
                action = Some(Format(false));
            }
            if ui.selectable_label(self.markdown, "Markdown").clicked() {
                action = Some(Format(true));
            }
            if ui
                .add_enabled(
                    prepared.is_ok() && !app.demo,
                    egui::Button::new("Copy combined text"),
                )
                .clicked()
            {
                action = Some(Copy);
            }
            if ui
                .add_enabled(
                    prepared.is_ok() && (app.demo || crate::clipboard_os::SUPPORTED),
                    egui::Button::new(if app.demo {
                        "Simulate paste"
                    } else {
                        "Paste combined text in 3s"
                    }),
                )
                .clicked()
            {
                action = Some(Send);
            }
            if ui.button("Cancel preview").clicked() {
                action = Some(Cancel);
            }
        });
        match prepared {
            Ok(text) => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.monospace(text.chars().take(8192).collect::<String>());
                    if text.chars().nth(8192).is_some() {
                        ui.weak("Preview truncated. Copy includes all text.");
                    }
                });
            }
            Err(e) => {
                ui.weak(e.as_str());
            }
        }
        action
    }

    fn top_card(&mut self, ui: &mut egui::Ui, app: &Launcher) -> Option<Command> {
        use Command::*;
        let mut action = None;
        let can_paste = app.demo || crate::clipboard_os::SUPPORTED;
        let len = self.queue.len();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{len} queued"));
            if ui
                .add_enabled(
                    can_paste,
                    egui::Button::new(if app.demo {
                        "Simulate paste"
                    } else {
                        "Paste top in 3s"
                    }),
                )
                .clicked()
            {
                action = Some(Paste(0));
            }
            if self.history.items[self.queue[0]].kind == Kind::Image
                && ui.button("Copy image").clicked()
            {
                action = Some(CopyImage);
            }
            if ui.button("Drop top").clicked() {
                action = Some(Drop);
            }
            if ui
                .add_enabled(len > 1, egui::Button::new("Rotate"))
                .clicked()
            {
                action = Some(Rotate(1));
            }
            if ui.button("Clear queue").clicked() {
                action = Some(Clear);
            }
            if ui.button("Paste Together…").clicked() {
                action = Some(Together(false));
            }
            if ui.button("Markdown list…").clicked() {
                action = Some(Together(true));
            }
        });
        ui.add(
            egui::ProgressBar::new(len as f32 / self.stack.total.max(len) as f32)
                .desired_height(3.),
        );
        let depth = len.min(7) - 1;
        let height = (ui.available_height() - 10. * depth as f32 - 45.).clamp(68., 190.);
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), height + 10. * depth as f32),
            egui::Sense::hover(),
        );
        let front = egui::Rect::from_center_size(
            rect.center_top() + vec2(0., height / 2.),
            vec2(rect.width().min(360.), height),
        );
        for n in (1..=depth).rev() {
            let card = motion::layer(front, n);
            ui.painter()
                .rect_filled(card, 12., Color32::from_gray(67 - n as u8 * 5));
            let lip =
                egui::Rect::from_min_max(card.left_bottom() - vec2(0., 10.), card.right_bottom());
            if ui
                .interact(lip, ui.id().with(("deck-layer", n)), egui::Sense::click())
                .on_hover_text("Bring to top")
                .clicked()
            {
                action = Some(Rotate(n));
            }
        }
        let hit = ui.interact(front, ui.id().with("deck-drag"), egui::Sense::drag());
        if hit.drag_started() {
            self.stack.drag = Some(0.);
        }
        if self.stack.drag.is_some()
            && let Some((start, end)) =
                ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
        {
            self.stack.drag = Some(end.x - start.x);
        }
        let reduced = motion::reduced(ui, app);
        let dx = self.stack.motion.offset(ui, self.stack.drag, reduced);
        if hit.drag_stopped() {
            if ui.input(|i| {
                i.focused && i.pointer.primary_released() && i.pointer.interact_pos().is_some()
            }) {
                action = swipe(dx);
            }
            if action.is_none() && !reduced {
                self.stack.motion.snap_back(ui.input(|i| i.time), dx);
                ui.ctx().request_repaint();
            }
            self.stack.drag = None;
        }
        self.stack.motion.track(self.queue[0], front, dx);
        let card = front.translate(vec2(dx, 0.));
        let fill = match swipe(dx) {
            Some(Drop) => Color32::from_rgb(83, 40, 45),
            Some(Paste(_)) if can_paste => Color32::from_rgb(32, 70, 62),
            _ => Color32::from_gray(39),
        };
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(card, 12., fill);
        let id = self.queue[0];
        let first = &self.history.items[id];
        let inside = card.shrink(12.);
        if first.kind == Kind::Image {
            let (previous, result) = self
                .stack
                .image
                .get_or_insert_with(|| (id, Image::load(ui.ctx(), first)));
            if *previous != id {
                *previous = id;
                *result = Image::load(ui.ctx(), first);
            }
            match result {
                Ok(image) => {
                    let size = image.texture.size_vec2();
                    let scale = (inside.width() / size.x)
                        .min(inside.height() / size.y)
                        .clamp(0., 1.);
                    painter.image(
                        image.texture.id(),
                        egui::Rect::from_center_size(inside.center(), scale * size),
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                Err(error) => {
                    painter.text(
                        inside.center(),
                        egui::Align2::CENTER_CENTER,
                        error.as_str(),
                        egui::FontId::proportional(14.),
                        Color32::WHITE,
                    );
                }
            }
        } else {
            self.stack.image = None;
            let text = first.text.chars().take(512).collect::<String>();
            let galley = painter.layout(
                text,
                egui::FontId::monospace(14.),
                Color32::WHITE,
                inside.width().max(1.),
            );
            painter
                .with_clip_rect(inside.intersect(painter.clip_rect()))
                .galley(inside.min, galley, Color32::WHITE);
        }
        ui.weak(if can_paste {
            "Drag left to drop · Down to rotate · Drag right to paste"
        } else {
            "Drag left to drop · Down to rotate"
        });
        egui::ScrollArea::vertical().show_rows(ui, 22., len, |ui, rows| {
            for i in rows {
                let item = &self.history.items[self.queue[i]];
                let summary = if item.kind == Kind::Image {
                    format!("Image · {} × {}", item.width, item.height)
                } else {
                    item.text
                        .chars()
                        .take(120)
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let label = format!(
                    "{}    {}",
                    i + 1,
                    summary.chars().take(80).collect::<String>()
                );
                if ui
                    .add(egui::Button::new(label).truncate())
                    .on_hover_text(if can_paste {
                        "Bring to top · Command/Ctrl-click to paste in 3s"
                    } else {
                        "Bring to top"
                    })
                    .clicked()
                {
                    action = Some(if ui.input(|i| i.modifiers.command) {
                        Paste(i)
                    } else {
                        Rotate(i)
                    });
                }
            }
        });
        action
    }

    fn stack_menu(&mut self, ui: &egui::Ui, app: &Launcher) -> Option<Command> {
        use Command::*;
        let mut index = self.stack.menu?;
        let paste = app.demo || crate::clipboard_os::SUPPORTED;
        let mut entries = Vec::new();
        if self.stack.together {
            if paste {
                entries.push((
                    Send,
                    if app.demo {
                        "Simulate combined paste"
                    } else {
                        "Paste combined text in 3s"
                    },
                ));
            }
            if !app.demo {
                entries.push((Copy, "Copy combined text"));
            }
            entries.push((
                Format(!self.markdown),
                if self.markdown {
                    "Switch to lines"
                } else {
                    "Switch to Markdown list"
                },
            ));
            entries.push((Cancel, "Cancel preview"));
        } else if !self.queue.is_empty() {
            if paste {
                entries.push((
                    Paste(0),
                    if app.demo {
                        "Simulate paste"
                    } else {
                        "Paste top card in 3s"
                    },
                ));
            }
            if self.queue.len() > 1 {
                entries.extend([
                    (Rotate(1), "Sink card to bottom"),
                    (Together(false), "Paste Together…"),
                    (Together(true), "Paste as Markdown list…"),
                ]);
            }
            entries.extend([(Drop, "Drop top card"), (Clear, "Clear Paste Deck")]);
        } else if !self.candidates().is_empty() {
            entries.push((Fill, "Queue up to five clips"));
        }
        entries.push((Close, "Return to Clipboard list"));
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let count = entries.len();
        index = index.min(count - 1);
        if key(Key::ArrowDown) {
            index = (index + 1) % count;
        }
        if key(Key::ArrowUp) {
            index = (index + count - 1) % count;
        }
        self.stack.menu = Some(index);
        let mut action = key(Key::Enter).then_some(entries[index].0);
        let area = egui::Area::new("deck-menu".into())
            .order(egui::Order::Foreground)
            .movable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-14., -42.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(220.);
                    for (i, (command, label)) in entries.into_iter().enumerate() {
                        if ui.selectable_label(i == index, label).clicked() {
                            action = Some(command);
                        }
                    }
                });
            });
        if area.response.clicked_elsewhere() {
            self.stack.menu = None;
        }
        action
    }

    pub(in crate::deck) fn deck(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let menu = self.stack.menu.is_some();
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K))
            || ui.button("Actions…").clicked()
        {
            self.stack.menu = (!menu).then_some(0);
        }
        let key = if self.stack.menu.is_none() {
            self.stack_key(ui)
        } else {
            None
        };
        let clicked = if self.stack.together {
            self.together_view(ui, app)
        } else if self.queue.is_empty() {
            let count = self.candidates().len();
            if count == 0 {
                ui.weak("No matching text clips. Return to History to change filters.");
                None
            } else {
                let scope = if self.stack.direct {
                    "recent"
                } else {
                    "matching"
                };
                ui.button(format!("Queue {count} {scope} clips   Enter"))
                    .clicked()
                    .then_some(Command::Fill)
            }
        } else {
            self.top_card(ui, app)
        };
        let action = if self.stack.menu.is_some() {
            if menu { self.stack_menu(ui, app) } else { None }
        } else {
            clicked.or(key)
        };
        if let Some(action) = action {
            self.execute_stack(ui.ctx(), app, action);
        }
        self.paint_exit(ui, app);
    }
}
