//! A review owns a frozen snapshot of each mark. Only a new input event
//! after painting a focused review can request a native, reversible move.
use super::{Inspector, Value, egui, storage_size};
use egui::Key;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mark {
    path: String,
    id: String,
    bytes: u64,
    folder: bool,
}
#[derive(Default)]
pub(super) struct Cleanup {
    marks: Vec<Mark>,
    pub review: bool,
    selected: usize,
    painted: Option<u64>,
    moving: Option<Receiver<Vec<bool>>>,
    left_during_move: bool,
}

impl Cleanup {
    pub(super) fn moving(&self) -> bool {
        self.moving.is_some()
    }

    pub(super) fn leave(&mut self) {
        if self.moving() {
            self.left_during_move = true;
            self.painted = None;
        } else {
            *self = Self::default();
        }
    }

    pub fn count(&self) -> usize {
        self.marks.len()
    }
    pub fn marked(&self, path: &str) -> bool {
        self.marks.iter().any(|m| m.path == path)
    }
    pub fn back(&mut self) -> bool {
        if !self.review {
            return false;
        }
        if self.moving.is_none() {
            self.review = false;
            self.painted = None;
        }
        true
    }
    pub fn open(&mut self) {
        if !self.marks.is_empty() {
            self.review = true;
            self.selected = 0;
            self.painted = None;
        }
    }
    pub fn toggle(
        &mut self,
        path: String,
        item: &Value,
        home: &str,
        complete: bool,
    ) -> &'static str {
        if self.moving.is_some() {
            return "Move in progress";
        }
        if let Some(i) = self.marks.iter().position(|m| m.path == path) {
            self.marks.remove(i);
            return "Unmarked";
        }
        let Some(id) = item["identity"].as_str().filter(|v| !v.is_empty()) else {
            return "Item unavailable for Trash";
        };
        if !complete || !silex::system::storage_review::eligible(home, &path) {
            return "Protected item or incomplete scan";
        }
        if self
            .marks
            .iter()
            .any(|m| Path::new(&path).starts_with(&m.path))
        {
            return "Already covered by a marked folder";
        }
        self.marks
            .retain(|m| !Path::new(&m.path).starts_with(&path));
        if self.marks.len() >= 512 {
            return "Review the first 512 items";
        }
        self.marks.push(Mark {
            path,
            id: id.to_owned(),
            bytes: item["bytes"].as_u64().unwrap_or_default(),
            folder: item["folder"] == true,
        });
        "Marked for review"
    }
    fn finish(&mut self, bits: &[bool]) -> usize {
        self.painted = None;
        if bits.len() != self.marks.len() {
            return 0;
        }
        let mut items = bits.iter();
        self.marks.retain(|_| items.next() == Some(&false));
        self.selected = 0;
        self.review = !self.marks.is_empty();
        bits.len() - self.marks.len()
    }
    fn render(&mut self, ui: &mut egui::Ui, message: &str) -> bool {
        let moving = self.moving.is_some();
        let total = self
            .marks
            .iter()
            .fold(0u64, |n, m| n.saturating_add(m.bytes));
        ui.heading(format!(
            "Review {} marked · {}",
            self.marks.len(),
            storage_size(total)
        ));
        ui.label(
            "Review every path before moving items to Trash. Folders include all their contents.",
        );
        if !message.is_empty() {
            ui.label(message);
        }
        let mut remove = None;
        let ctx = ui.ctx().clone();
        let key = |key, cmd| {
            ctx.input(|i| {
                i.events.iter().any(|event| {
                    let egui::Event::Key {
                        key: k,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } = event
                    else {
                        return false;
                    };
                    *k == key && modifiers.command == cmd && !modifiers.shift && !modifiers.alt
                })
            })
        };
        let mut moved = false;
        if !moving {
            if key(Key::ArrowLeft, false) || key(Key::L, true) {
                self.back();
                return false;
            }
            moved = super::storage::navigate(&ctx, &mut self.selected, self.marks.len(), 7, false);
            if key(Key::Backspace, false) || key(Key::D, true) {
                remove = Some(self.selected);
            }
        }
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - 58.).max(60.))
            .show(ui, |ui| {
                for (i, m) in self.marks.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!moving, egui::Button::new("Unmark"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                        ui.label(if m.folder { "Folder" } else { "File" });
                        ui.label(storage_size(m.bytes));
                        let row = ui.selectable_label(i == self.selected, &m.path);
                        if row.clicked() {
                            self.selected = i;
                        }
                        if i == self.selected && moved {
                            row.scroll_to_me(None);
                        }
                    });
                }
            });
        if moving {
            ui.spinner();
            ui.label("Moving reviewed items…");
            return false;
        }
        if let Some(i) = remove.filter(|i| *i < self.marks.len()) {
            self.marks.remove(i);
            self.selected = self.selected.min(self.marks.len().saturating_sub(1));
            self.review = !self.marks.is_empty();
            self.painted = None;
            return false;
        }
        let frame = ui.ctx().cumulative_frame_nr();
        let mut confirmed = false;
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                self.back();
            }
            let button = ui.button("Move to Trash   ⌘↵");
            if ui.clip_rect().contains_rect(button.rect)
                && self.review
                && ui.is_enabled()
                && ui.input(|i| i.focused)
            {
                let armed = *self.painted.get_or_insert(frame) < frame;
                confirmed = armed
                    && !moved
                    && (button.clicked_by(egui::PointerButton::Primary) || key(Key::Enter, true));
            } else {
                self.painted = None;
            }
        });
        confirmed
    }
}

impl Inspector {
    pub(super) fn review_storage(&mut self, ui: &mut egui::Ui) {
        if self.demo {
            return;
        }
        if let Some(rx) = &self.cleanup.moving {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    self.cleanup.moving = None;
                    let moved = self.cleanup.finish(&answer.unwrap_or_default());
                    self.browser.message = format!(
                        "Moved {moved} to Trash · {} remaining",
                        self.cleanup.count()
                    );
                    if moved > 0 {
                        self.storage = Default::default();
                        self.parents.clear();
                        self.storage_filter.clear();
                        self.scanned.clear();
                        self.browser.cursor = 0;
                        self.scan_started = None;
                    }
                    if self.cleanup.left_during_move {
                        self.cleanup.leave();
                    }
                    if !self.cleanup.review {
                        return;
                    }
                }
            }
        }
        if self.cleanup.render(ui, &self.browser.message) && cfg!(target_os = "macos") {
            let batch = self.cleanup.marks.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            self.cleanup.moving = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let receipt = batch.iter().map(move_one).collect();
                let _ = tx.send(receipt);
                ctx.request_repaint();
            });
        }
    }
}

#[cfg(all(target_os = "macos", not(test)))]
fn move_one(m: &Mark) -> bool {
    silex::system::storage_review::trash_confirmed(&m.path, &m.id)
}
#[cfg(any(test, not(target_os = "macos")))]
fn move_one(mark: &Mark) -> bool {
    debug_assert!(!mark.id.is_empty());
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_and_partial_receipts_are_scoped_to_one_batch() {
        let home = if cfg!(windows) { "C:/Home" } else { "/Home" };
        let mut c = Cleanup::default();
        let row = serde_json::json!({"identity":"old","bytes":200,"folder":true});
        let add =
            |c: &mut Cleanup, name: &str| c.toggle(format!("{home}/{name}"), &row, home, true);
        add(&mut c, "Folder/archive");
        add(&mut c, "Folder2");
        add(&mut c, "Folder");
        assert_eq!(c.count(), 2);
        assert_eq!(
            add(&mut c, "Folder/sub"),
            "Already covered by a marked folder"
        );
        c.open();
        assert_eq!(c.finish(&[true]), 0);
        assert_eq!(c.count(), 2);
        assert_eq!(c.finish(&[false, true]), 1);
        assert!(c.review && c.marked(&format!("{home}/Folder2")));
        assert_eq!(c.finish(&[true]), 1);
        assert!(!c.review);
        c.toggle(format!("{home}/Docs"), &row, home, false);
        assert_eq!(c.count(), 0);
    }
    #[test]
    fn successful_mock_receipt_discards_stale_measurements() {
        let ctx = egui::Context::default();
        let mut panel = Inspector {
            scanned: "Example".into(),
            ..Default::default()
        };
        panel.storage.data = Some(serde_json::json!({"rows":[]}));
        panel.cleanup.marks.push(Mark {
            path: "Example/child".into(),
            id: "old".into(),
            bytes: 10,
            folder: false,
        });
        panel.cleanup.open();
        let (tx, rx) = mpsc::sync_channel(1);
        panel.cleanup.moving = Some(rx);
        assert!(panel.storage_back() && panel.cleanup.review);
        panel.storage_visible = true;
        panel.retain_for_mode("root");
        assert!(panel.cleanup.moving());
        panel.navigation("storage", "after".into());
        panel.enter_storage();
        assert!(panel.navigation_filter.is_some());
        tx.send(vec![true]).unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.review_storage(ui));
        });
        assert!(panel.scanned.is_empty() && panel.storage.data.is_none());
        assert!(panel.cleanup.marks.is_empty() && !panel.cleanup.review);
        panel.enter_storage();
        assert_eq!(panel.storage_filter, "after");
    }
    #[test]
    fn review_navigation_never_confirms_and_clamps_after_removal() {
        let ctx = egui::Context::default();
        let mut c = Cleanup {
            review: true,
            marks: (0..12)
                .map(|i| Mark {
                    path: format!("Example {i}"),
                    id: "synthetic".into(),
                    bytes: 1,
                    folder: false,
                })
                .collect(),
            ..Default::default()
        };
        for (key, want) in [
            (Key::PageDown, 7),
            (Key::End, 11),
            (Key::Backspace, 10),
            (Key::PageUp, 3),
            (Key::Home, 0),
        ] {
            let input = egui::RawInput {
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        pressed,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                        physical_key: None,
                    })
                    .into(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| assert!(!c.render(ui, "")));
            });
            assert_eq!(c.selected, want);
            assert!(c.review && c.moving.is_none());
        }
        assert_eq!(c.count(), 11);
    }

    #[test]
    fn confirmation_needs_a_painted_review_and_fresh_chord() {
        let ctx = egui::Context::default();
        let mut c = Cleanup {
            review: true,
            marks: vec![Mark {
                path: "Example".into(),
                id: "fake".into(),
                bytes: 10,
                folder: false,
            }],
            ..Default::default()
        };
        let mut press = |command, repeat| {
            let modifiers = if command {
                egui::Modifiers::COMMAND
            } else {
                egui::Modifiers::NONE
            };
            let mut result = false;
            let input = egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    modifiers,
                    pressed: true,
                    repeat,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| result = c.render(ui, ""));
            });
            result
        };
        assert!(!press(true, false));
        assert!(!press(false, false));
        assert!(!press(true, true));
        // Key-up before the fresh confirming chord.
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    modifiers: egui::Modifiers::NONE,
                    pressed: false,
                    repeat: false,
                }],
                ..Default::default()
            },
            |_| {},
        );
        assert!(press(true, false));
    }
}
