//! Paste Deck owns a session-local FIFO over the current history snapshot.
use super::{Deck, Kind, Launcher, egui, media::Image};
use egui::{Key, Modifiers};
use std::sync::mpsc::{Receiver, TryRecvError};

mod menu;

pub(super) fn together_keywords(markdown: bool) -> &'static str {
    if markdown {
        "combine join merge all queue stack together markdown bullet list plain"
    } else {
        "combine join merge all queue stack together lines newline plain"
    }
}

#[derive(Default)]
pub(super) struct Stack {
    menu: Option<menu::Menu>,
    image: Option<(usize, Result<Image, String>)>,
    direct: bool,
    together: bool,
    total: usize,
    drag: Option<f32>,
    motion: motion::Motion,
    pending: Option<(Delivery, Receiver<()>)>,
}

impl Stack {
    pub(super) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn back(&mut self) -> bool {
        if self.pending.is_some() {
            return true;
        }
        if let Some(menu) = &mut self.menu {
            if menu.query.is_empty() {
                self.menu = None;
            } else {
                *menu = menu::Menu::default();
            }
            return true;
        }
        self.drag.take().is_some() || std::mem::take(&mut self.together)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Delivery {
    Unqueued,
    One(usize),
    All,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Fill,
    Paste(usize),
    Drop,
    Rotate(usize),
    Clear,
    Together(bool),
    Format(bool),
    Send,
    Close,
    Cancel,
    Copy,
    CopyImage,
}

// consume_key also accepts extra Shift/Alt. Queue mutations require
// an exact chord, including when the combined preview is active.
fn exact_key(ui: &egui::Ui, expected: Modifiers, wanted: Key) -> bool {
    ui.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|event| {
            !matches!(event, egui::Event::Key {
            key, modifiers, pressed: true, ..
        } if *key == wanted && modifiers.matches_exact(expected))
        });
        before != i.events.len()
    })
}

fn swipe(dx: f32) -> Option<Command> {
    if dx > 68. {
        Some(Command::Paste(0))
    } else if dx < -68. {
        Some(Command::Drop)
    } else {
        None
    }
}

impl Deck {
    pub(super) fn open_stack(&mut self, direct: bool) {
        if self.demo == Some(true)
            && self.queue.is_empty()
            && (direct || self.query.trim().is_empty() && self.category == 0)
        {
            self.queue.extend([0, 1, 5, 7].into_iter().filter(|&i| {
                self.history
                    .items
                    .get(i)
                    .is_some_and(|c| c.kind != Kind::Image)
            }));
        }
        self.reopen_stack(direct);
    }

    pub(super) fn reopen_stack(&mut self, direct: bool) {
        self.preview = true;
        self.actions = false;
        self.confirm = None;
        self.links.confirming = None;
        self.notice.clear();
        self.stack = Stack {
            direct,
            total: self.queue.len(),
            ..Default::default()
        };
        self.prepared = None;
    }
    pub(super) fn close_stack(&mut self) {
        self.preview = false;
        self.stack = Stack::default();
        self.prepared = None;
    }
    pub(super) fn open_together(&mut self, markdown: bool) {
        self.stack.together = true;
        self.markdown = markdown;
        self.prepared = None;
    }
    fn candidates(&self) -> Vec<usize> {
        let items = &self.history.items;
        let order: Box<dyn Iterator<Item = usize> + '_> = if self.stack.direct {
            Box::new(0..items.len())
        } else {
            Box::new(self.visible.iter().copied())
        };
        order
            .filter(|&i| {
                (items[i].kind != Kind::Image || items[i].has_png()) && !items[i].text.is_empty()
            })
            .take(5)
            .collect()
    }
    pub(super) fn clear_stack(&mut self) {
        if self.stack.pending.is_none() {
            self.delivered(Delivery::All);
            self.notice.clear();
        }
    }
    fn delivered(&mut self, delivery: Delivery) {
        self.stack.image = None;
        match delivery {
            Delivery::Unqueued => return,
            Delivery::One(index) => {
                let id = self.queue.remove(index);
                if index == 0 && self.preview {
                    self.stack.motion.committed(id);
                }
            }
            Delivery::All => {
                self.queue.clear();
            }
        }
        if self.queue.is_empty() {
            self.stack.total = 0;
            self.stack.together = false;
        }
        self.prepared = None;
    }
    pub(super) fn awaiting_delivery(&mut self) -> bool {
        let Some((target, reply)) = &self.stack.pending else {
            return false;
        };
        match reply.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => {
                self.notice = "Paste not confirmed. Queue unchanged.".into()
            }
            Ok(()) => {
                self.delivered(*target);
                self.notice = "Paste requested".into();
            }
        }
        self.stack.pending = None;
        false
    }
    pub(super) fn send_image(
        &mut self,
        ctx: &egui::Context,
        app: &Launcher,
        id: usize,
        slot: Option<usize>,
        paste: bool,
    ) {
        if self.stack.pending.is_some() {
            return;
        }
        if !app.demo
            && app
                .options
                .get("clipboard.enabled")
                .and_then(|v| v.as_bool())
                == Some(false)
        {
            self.notice = "Clipboard disabled".into();
            return;
        }
        let image = match self.stack.image.take() {
            Some((i, value)) if i == id => value,
            _ => Image::load(ctx, &self.history.items[id]),
        };
        let image = match image {
            Ok(value) => value,
            Err(error) => {
                self.notice = error;
                return;
            }
        };
        let delivery = slot.map_or(Delivery::Unqueued, Delivery::One);
        if app.demo {
            if paste {
                self.delivered(delivery);
            }
            self.notice = "Demo · no clipboard changes".into();
        } else if paste && crate::clipboard_os::SUPPORTED {
            match crate::clipboard_os::paste_png(ctx, app, &image.png) {
                Ok(reply) => self.stack.pending = Some((delivery, reply)),
                Err(error) => self.notice = error,
            }
        } else {
            ctx.copy_image(image.pixels);
            self.notice = if paste {
                "Copied image. Queue unchanged."
            } else {
                "Copied image"
            }
            .into();
        }
    }

    fn deliver(&mut self, ctx: &egui::Context, app: &Launcher, target: Delivery) {
        if self.stack.pending.is_some() {
            return;
        }
        let text = match target {
            Delivery::Unqueued => return,
            Delivery::One(index) => {
                let Some(&id) = self.queue.get(index) else {
                    return;
                };
                if self.history.items[id].kind == Kind::Image {
                    self.send_image(ctx, app, id, Some(index), true);
                    return;
                }
                &self.history.items[id].text
            }
            Delivery::All => {
                let Some(Ok(text)) = &self.prepared else {
                    return;
                };
                text
            }
        };
        if app.demo {
            self.delivered(target);
            self.notice = "Demo · no clipboard changes".into();
        } else {
            match crate::clipboard_os::paste_queued(ctx, app, text) {
                Ok(reply) => self.stack.pending = Some((target, reply)),
                Err(e) => self.notice = e,
            }
        }
    }
    pub(super) fn paste_at(&mut self, ctx: &egui::Context, app: &Launcher, index: usize) {
        self.deliver(ctx, app, Delivery::One(index));
    }

    fn stack_key(&self, ui: &egui::Ui) -> Option<Command> {
        use Command::*;
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        let key = |m, k| exact_key(ui, m, k);
        if key(cmd, Key::D) {
            return Some(Close);
        }
        if self.stack.together {
            if key(Modifiers::SHIFT, Key::Tab) || key(plain, Key::Tab) {
                return Some(Format(!self.markdown));
            }
            if key(plain, Key::ArrowLeft) || key(Modifiers::SHIFT, Key::ArrowLeft) {
                return Some(Format(false));
            }
            if key(plain, Key::ArrowRight) || key(Modifiers::SHIFT, Key::ArrowRight) {
                return Some(Format(true));
            }
            if key(cmd, Key::Enter) || key(plain, Key::Enter) {
                return Some(Send);
            }
            return None;
        }
        for (i, k) in [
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
            if key(cmd, k) {
                return Some(Paste(i));
            }
        }
        if key(cmd, Key::Delete) || key(cmd, Key::Backspace) {
            return Some(Clear);
        }
        if key(cmd, Key::Enter) {
            return (self.queue.len() > 1).then_some(Together(false));
        }
        if key(Modifiers::ALT, Key::Enter) || key(plain, Key::ArrowDown) || key(plain, Key::Space) {
            return Some(Rotate(1));
        }
        if key(plain, Key::ArrowLeft) || key(plain, Key::Backspace) || key(plain, Key::Delete) {
            return Some(Drop);
        }
        if key(plain, Key::Enter) {
            return Some(if self.queue.is_empty() {
                Fill
            } else {
                Paste(0)
            });
        }
        key(plain, Key::ArrowRight).then_some(Paste(0))
    }

    fn execute_stack(&mut self, ctx: &egui::Context, app: &Launcher, action: Command) {
        use Command::*;
        self.notice.clear();
        self.stack.drag = None;
        self.stack.menu = None;
        match action {
            Close => self.close_stack(),
            Cancel => self.stack.together = false,
            Fill if self.queue.is_empty() => {
                self.queue = self.candidates();
                self.stack.total = self.queue.len();
                self.prepared = None;
            }
            Paste(i) => self.paste_at(ctx, app, i),
            Drop if !self.queue.is_empty() => {
                self.delivered(Delivery::One(0));
                self.stack.motion.dropping();
            }
            Clear => self.clear_stack(),
            Rotate(n) if n < self.queue.len() => {
                self.queue.rotate_left(n);
                self.prepared = None;
            }
            Together(md) | Format(md) => self.open_together(md),
            Send => self.deliver(ctx, app, Delivery::All),
            CopyImage if !self.queue.is_empty() => {
                self.send_image(ctx, app, self.queue[0], Some(0), false)
            }
            Copy if !app.demo => {
                if let Some(Ok(text)) = &self.prepared {
                    ctx.copy_text(text.clone());
                    self.notice = "Copied combined text".into();
                }
            }
            _ => {}
        }
    }
}
mod motion;
#[cfg(test)]
mod tests;
mod view;
