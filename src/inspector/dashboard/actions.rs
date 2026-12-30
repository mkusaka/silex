//! Keep selection on the same action if a new monitor sample changes availability.
use crate::desktop::navigation::{Page, Step};
use eframe::egui::{self, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) enum Action {
    Processes,
    Copy,
    Refresh,
    Pause,
}

#[derive(Default)]
pub(in crate::inspector) struct Menu {
    query: String,
    selected: Option<Action>,
}

impl Menu {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        ready: bool,
        demo: bool,
        paused: bool,
        shortcut: &str,
    ) -> Option<Action> {
        use Action::*;
        let id = ui.make_persistent_id("monitor-action-search");
        let step = Step::filtered_list(
            ui.ctx(),
            ui.memory(|m| m.has_focus(id)) && !self.query.is_empty(),
        );
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text("Filter actions"),
        );
        edit.request_focus();
        if edit.changed() {
            self.selected = None;
        }
        let needle = self.query.trim().to_lowercase();
        let commands = [
            (Processes, "Open Processes", "O", true),
            (Copy, "Copy Summary", "C", ready),
            (Refresh, "Refresh", "R", true),
            (
                Pause,
                if paused {
                    "Resume sampling"
                } else {
                    "Pause sampling"
                },
                "",
                !demo,
            ),
        ];
        let rows = commands
            .iter()
            .filter(|(_, name, _, available)| *available && name.to_lowercase().contains(&needle))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            ui.weak("No matching actions");
            self.selected = None;
            return None;
        }
        let previous = rows.iter().position(|r| Some(r.0) == self.selected);
        let mut index = previous.unwrap_or_default();
        if let Some(step) = step {
            index = Page::fixed(0, rows.len()).advance(step, index, rows.len());
        }
        self.selected = Some(rows[index].0);
        for (i, &&(action, name, key, _)) in rows.iter().enumerate() {
            let label = if key.is_empty() {
                name.to_owned()
            } else {
                format!("{name}  {shortcut}+{key}")
            };
            if ui.selectable_label(i == index, label).clicked() {
                return Some(action);
            }
        }
        // Never act on a replacement row during a filter or sample transition.
        if enter && previous.is_some() && !edit.changed() {
            self.selected
        } else {
            None
        }
    }
}

#[test]
fn filter_and_live_availability_never_submit_an_unseen_replacement() {
    use egui::Event;
    let mut menu = Menu::default();
    let ctx = egui::Context::default();
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut frame = |ready, events| {
        let mut chosen = None;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    chosen = menu.show(ui, ready, true, false, "Ctrl");
                });
            },
        );
        (menu.selected, chosen)
    };
    use Action::*;
    assert_eq!(frame(true, vec![]), (Some(Processes), None));
    assert_eq!(frame(true, vec![key(Key::ArrowDown)]), (Some(Copy), None));
    assert_eq!(frame(false, vec![key(Key::Enter)]), (Some(Processes), None));
    assert_eq!(
        frame(true, vec![Event::Text("ReFr".into()), key(Key::Enter)]),
        (Some(Refresh), None)
    );
    assert_eq!(
        frame(true, vec![key(Key::Enter)]),
        (Some(Refresh), Some(Refresh))
    );
    assert_eq!(frame(true, vec![Event::Text("zzz".into())]), (None, None));
}
