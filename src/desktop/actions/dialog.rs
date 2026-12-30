//! Scoped to one summoned origin, one result and one explicit menu choice.
use super::{Action, Panel, egui};
use silex::native::open_dialog::{self, Origin};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub(crate) struct Dialog {
    key: Option<(Origin, String)>,
    observed: Option<open_dialog::Panel>,
    waiting: Option<Receiver<Option<open_dialog::Panel>>>,
    copying: bool,
}

impl Dialog {
    pub(super) fn ready(&self, path: &str) -> bool {
        self.observed.is_some()
            && !self.copying
            && self.key.as_ref().is_some_and(|(_, target)| target == path)
    }
    fn request(&mut self, ctx: &egui::Context) {
        let Some((origin, path)) = self.key.clone() else {
            return;
        };
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.waiting = Some(rx);
        std::thread::spawn(move || {
            let panel = if std::path::Path::new(&path).exists() {
                open_dialog::probe(&origin).filter(|_| std::path::Path::new(&path).exists())
            } else {
                None
            };
            let _ = tx.send(panel);
            ctx.request_repaint();
        });
    }
    pub(super) fn confirm(&mut self, ctx: &egui::Context, path: &str) {
        if self.ready(path) {
            self.copying = true;
            self.request(ctx);
        }
    }
}

impl Panel {
    pub(crate) fn poll_dialog(&mut self, ctx: &egui::Context, esc: bool) {
        let key = (|| {
            if esc
                || self.app.demo
                || (!self.actions && !self.dialog.copying)
                || !ctx.input(|i| i.focused)
            {
                return None;
            }
            let row = self.rows.get(self.selected)?;
            let Action::Open(path) = &row.action else {
                return None;
            };
            if row.kind != "file" || !open_dialog::valid_path(path) {
                return None;
            }
            let origin = self.shortcut.as_ref()?.dialog_origin()?;
            Some((origin, path.clone()))
        })();
        if key != self.dialog.key {
            let cancelled = self.dialog.copying;
            self.dialog = Dialog {
                key,
                ..Default::default()
            };
            if self.actions && !cancelled {
                self.dialog.request(ctx)
            }
            return;
        }
        let Some(rx) = &self.dialog.waiting else {
            return;
        };
        let received = match rx.try_recv() {
            Ok(panel) => panel,
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => return,
        };
        self.dialog.waiting = None;
        if self.dialog.copying {
            if let Some((_, path)) = &self.dialog.key
                && let Some(panel) = self.dialog.observed.take()
                && panel.copy_if_unchanged(received.as_ref(), path, |value| {
                    ctx.copy_text(value.to_owned())
                })
            {
                self.notice = "Path copied · Esc to return, then ⇧⌘G and ⌘V".into();
            } else {
                self.notice = "Open dialog changed · use Copy Path".into();
            }
            self.dialog = Dialog::default();
        } else {
            self.dialog.observed = received;
            if self.dialog.observed.is_some()
                && self.actions_query.is_empty()
                && self.menu_index >= 2
            {
                // A late insertion must not change the action under the keyboard.
                self.menu_index += 1;
            }
        }
    }
}
