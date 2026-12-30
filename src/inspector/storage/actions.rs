//! Shared keyboard and pointer menu. Dispatch stays with the caller so a
//! synthetic result can never enter the native action path.
use super::super::browser::Action;
use super::{Key, egui};

#[derive(Clone, Copy)]
pub(in crate::inspector) struct Target {
    pub index: usize,
    pub folder: bool,
    pub marked: bool,
}

#[derive(Default)]
pub(in crate::inspector) struct Menu {
    pub open: bool,
    filter: String,
    cursor: usize,
}

struct Item {
    title: &'static str,
    action: Action,
    shortcut: Option<Key>,
}

fn items(target: Option<Target>, review: bool, demo: bool, query: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut push = |title, action, shortcut| {
        items.push(Item {
            title,
            action,
            shortcut,
        })
    };
    if let Some(Target {
        index,
        folder,
        marked,
    }) = target
    {
        if folder {
            push("Explore Folder", Action::Explore(index), None);
        }
        let title = if demo {
            "Reveal in Demo"
        } else if cfg!(target_os = "macos") {
            "Reveal in Finder"
        } else {
            "Show in File Manager"
        };
        push(title, Action::Reveal(index), Some(Key::Enter));
        if demo || cfg!(target_os = "macos") {
            push(
                if marked { "Unmark" } else { "Mark for Trash" },
                Action::Mark(index),
                Some(Key::D),
            );
        }
        push("Copy Path", Action::Copy(index), Some(Key::C));
    }
    if review {
        push("Review Marked Items", Action::Review, Some(Key::L));
    }
    push("Rescan", Action::Rescan, Some(Key::R));
    push("Scan Home Folder", Action::Home, None);
    if demo || cfg!(target_os = "macos") {
        push("Scan Data Volume", Action::Disk, None);
    }
    if query.trim().is_empty() {
        return items;
    }
    let query = query.to_lowercase();
    let mut ranked = items
        .into_iter()
        .filter_map(|item| {
            let title = silex::search::Field::new(item.title);
            let score = query.split_whitespace().try_fold(0i64, |acc, term| {
                Some(acc + title.full(term, false, false)?.score)
            })?;
            Some((std::cmp::Reverse(score), item))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|entry| entry.0);
    ranked.into_iter().map(|(_, item)| item).collect()
}

pub(in crate::inspector) fn copy_key(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        let mut copied = false;
        let modifiers = input.modifiers;
        let matched = |m: egui::Modifiers| m.command && m.shift && !m.alt;
        input.events.retain(|event| {
            match event {
                egui::Event::Copy if matched(modifiers) => copied = true,
                egui::Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } if matched(*modifiers) => copied |= !*repeat,
                _ => return true,
            }
            false
        });
        copied
    })
}

impl Menu {
    pub fn toggle(&mut self) {
        *self = Self {
            open: !self.open,
            ..Default::default()
        };
    }
    pub fn back(&mut self) -> bool {
        if !self.open {
            return false;
        }
        if self.filter.is_empty() {
            self.toggle();
        } else {
            self.cursor = 0;
            self.filter.clear();
        }
        true
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        target: Option<Target>,
        review: bool,
        demo: bool,
    ) -> Option<Action> {
        let mut action = None;
        let mut dismiss = false;
        let copy = copy_key(ctx);
        let key = ctx.input(|i| {
            if !i.focused
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Ime(_) | egui::Event::Text(_) | egui::Event::Paste(_)
                    )
                })
            {
                return None;
            }
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } if !modifiers.shift && !modifiers.alt => Some((*key, modifiers.command)),
                _ => None,
            })
        });
        egui::Area::new(egui::Id::new(("storage-menu", demo)))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -40.))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(261.);
                    let id = ui.make_persistent_id("filter");
                    ui.memory_mut(|m| m.request_focus(id));
                    let changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .id(id)
                                .desired_width(f32::INFINITY)
                                .hint_text("Search actions…"),
                        )
                        .changed();
                    let entries = items(target, review, demo, &self.filter);
                    if changed {
                        self.cursor = 0;
                    }
                    let moved = super::navigate(
                        ctx,
                        &mut self.cursor,
                        entries.len(),
                        6,
                        !self.filter.is_empty(),
                    );
                    if !changed && !moved {
                        if copy {
                            action = target.map(|t| Action::Copy(t.index));
                        } else if let Some((key, true)) = key {
                            action = entries
                                .iter()
                                .find(|entry| entry.shortcut == Some(key) && key != Key::C)
                                .map(|entry| entry.action);
                        } else if key == Some((Key::Enter, false)) {
                            dismiss = true;
                            action = entries.get(self.cursor).map(|entry| entry.action);
                        }
                    }
                    if entries.is_empty() {
                        ui.weak("No matching actions");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(206.)
                        .show(ui, |ui| {
                            for (index, item) in entries.iter().enumerate() {
                                let label = if let Some(k) = item.shortcut {
                                    let modifier = if cfg!(target_os = "macos") {
                                        "Cmd"
                                    } else {
                                        "Ctrl"
                                    };
                                    let shift = if k == Key::C { "Shift+" } else { "" };
                                    format!("{}    {modifier}+{shift}{}", item.title, k.name())
                                } else {
                                    item.title.to_owned()
                                };
                                let row = ui.selectable_label(index == self.cursor, label);
                                if index == self.cursor && (moved || changed) {
                                    row.scroll_to_me(None);
                                }
                                if row.clicked_by(egui::PointerButton::Primary) && !changed {
                                    action = Some(item.action);
                                }
                            }
                        });
                });
            });
        if action.is_some() || dismiss {
            self.toggle();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_depends_on_selection_folder_platform_and_existing_marks() {
        let folder = Target {
            index: 3,
            folder: true,
            marked: true,
        };
        let list = items(Some(folder), true, true, "");
        assert!(matches!(list[0].action, Action::Explore(3)));
        assert!(matches!(list[1].action, Action::Reveal(3)));
        assert_eq!(list[2].title, "Unmark");
        assert!(matches!(list[3].action, Action::Copy(3)));
        assert!(matches!(list[4].action, Action::Review));
        let file = Target {
            folder: false,
            ..folder
        };
        let live = items(Some(file), false, false, "");
        assert!(matches!(live[0].action, Action::Reveal(3)));
        assert!(
            !live
                .iter()
                .any(|it| matches!(it.action, Action::Explore(_) | Action::Review))
        );
        assert_eq!(
            live.iter().any(|it| matches!(it.action, Action::Disk)),
            cfg!(target_os = "macos")
        );
        assert!(items(None, false, false, "copy path").is_empty());
        assert!(matches!(
            items(None, true, false, "review marked")[0].action,
            Action::Review
        ));
    }

    #[test]
    fn live_menu_returns_only_the_filtered_choice_after_a_separate_enter() {
        let ctx = egui::Context::default();
        let mut menu = Menu {
            open: true,
            ..Default::default()
        };
        let target = Target {
            index: 12,
            folder: true,
            marked: false,
        };
        let enter = || {
            [true, false].map(|pressed| egui::Event::Key {
                key: Key::Enter,
                pressed,
                repeat: false,
                physical_key: None,
                modifiers: egui::Modifiers::NONE,
            })
        };
        let mut step = |events| {
            let mut selected = None;
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    if menu.open {
                        selected = menu.show(ctx, Some(target), false, false);
                    }
                },
            );
            assert!(output.platform_output.commands.is_empty());
            selected
        };
        assert!(step(Vec::new()).is_none());
        let mut events = vec![egui::Event::Text("copy path".into())];
        events.extend(enter());
        assert!(step(events).is_none());
        assert!(matches!(step(enter().into()), Some(Action::Copy(12))));
        assert!(!menu.open);
    }
}
