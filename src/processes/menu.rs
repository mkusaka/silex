use super::*;
use egui::{Event, Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Refresh,
    Pid,
    Name,
    OpenPort,
    Curl,
    Sort(Sort),
    Reverse,
    Quit(bool),
}

// winit may translate a shortcut to Copy before it reaches the focused TextEdit.
pub(super) fn take_copy_pid(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| {
        let shortcut = |m: Modifiers| m.command && m.shift && !m.alt;
        let mut copy = false;
        let modifiers = i.modifiers;
        i.events.retain(|event| {
            match event {
                Event::Copy if shortcut(modifiers) => copy = true,
                Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } if shortcut(*modifiers) => copy |= !repeat,
                _ => return true,
            }
            false
        });
        copy
    })
}

impl Processes {
    pub(super) fn set_menu(&mut self, open: bool) {
        self.menu = open;
        self.menu_row = 0;
        self.menu_filter.clear();
    }
    pub(super) fn copy(&mut self, ctx: &egui::Context, text: String) {
        if self.demo == Some(true) {
            self.notice = Some(format!("Demo · {text}"));
        } else {
            ctx.copy_text(text);
            self.notice = Some("Copied.".into());
        }
    }

    pub(super) fn refresh_visible(&self) -> bool {
        !self.menu || self.entries().iter().any(|item| item.1 == Action::Refresh)
    }

    fn entries(&self) -> Vec<(String, Action)> {
        let cmd = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let mut items = Vec::new();
        let selected = self.rows.iter().find(|r| Some(r.pid) == self.selected);
        if let Some(row) = selected {
            if self.demo == Some(true)
                && let Some(port) = row.port.filter(|&p| p > 0)
            {
                items.push((format!("Open http://localhost:{port}"), Action::OpenPort));
                items.push((format!("Copy curl localhost:{port}"), Action::Curl));
            }
            if (cfg!(target_os = "linux") || self.demo == Some(true))
                && self.pending.is_none()
                && self.error.is_none()
            {
                items.push((
                    "Quit Process (SIGTERM)     Enter".into(),
                    Action::Quit(false),
                ));
                items.push((
                    format!("Force Kill (SIGKILL)     {cmd} Enter"),
                    Action::Quit(true),
                ));
            }
            items.push((format!("Copy PID     {cmd} Shift C"), Action::Pid));
        }
        items.push((format!("Refresh Processes     {cmd} R"), Action::Refresh));
        if self.filter.is_empty() && self.rows.len() > 1 {
            if self.sort == Sort::Memory && self.has_cpu() {
                items.push(("Sort by CPU     Tab".into(), Action::Sort(Sort::Cpu)));
            } else if self.sort != Sort::Memory {
                items.push(("Sort by Memory     Tab".into(), Action::Sort(Sort::Memory)));
            }
            if self.sort != Sort::Pid {
                items.push(("Sort by PID".into(), Action::Sort(Sort::Pid)));
            }
            items.push(("Reverse order".into(), Action::Reverse));
        }
        if selected.is_some() {
            items.push(("Copy process name".into(), Action::Name));
        }
        let query = self.menu_filter.to_lowercase();
        if query.trim().is_empty() {
            return items;
        }
        let mut scored = items
            .into_iter()
            .filter_map(|(label, action)| {
                let title = label.split("     ").next().unwrap_or_default();
                let field = silex::search::Field::new(title);
                let score = query.split_whitespace().try_fold(0i64, |sum, term| {
                    Some(sum + field.full(term, false, false)?.score)
                })?;
                Some((std::cmp::Reverse(score), (label, action)))
            })
            .collect::<Vec<_>>();
        scored.sort_by_key(|entry| entry.0);
        scored.into_iter().map(|(_, item)| item).collect()
    }

    pub(super) fn actions(&mut self, ctx: &egui::Context, anchor: egui::Rect, enter: Option<bool>) {
        let mut action = None;
        let mut dismiss = false;
        let step = Step::filtered_list(ctx, !self.menu_filter.is_empty());
        let menu = egui::Area::new("process-menu".into())
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -35.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(284.);
                    let id = ui.make_persistent_id("process-action-query");
                    ui.memory_mut(|m| m.request_focus(id));
                    let changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.menu_filter)
                                .id(id)
                                .hint_text("Search actions…")
                                .desired_width(f32::INFINITY),
                        )
                        .changed();
                    let items = self.entries();
                    let last = items.len().saturating_sub(1);
                    let old = self.menu_row;
                    if changed {
                        self.menu_row = 0;
                    } else {
                        self.menu_row = step.map_or(old.min(last), |step| {
                            Page::fixed(old.saturating_sub(5), 6).advance(step, old, items.len())
                        });
                        dismiss = enter == Some(false);
                        action = match enter {
                            Some(false) => items.get(self.menu_row).map(|item| item.1),
                            Some(true) => items
                                .iter()
                                .find(|item| item.1 == Action::Quit(true))
                                .map(|item| item.1),
                            None => None,
                        };
                    }
                    if items.is_empty() {
                        ui.weak("No matching actions");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(245.)
                        .show(ui, |ui| {
                            for (index, (label, item)) in items.into_iter().enumerate() {
                                let row = ui.selectable_label(self.menu_row == index, label);
                                if index == self.menu_row && (changed || old != index) {
                                    row.scroll_to_me(None);
                                }
                                if row.clicked_by(egui::PointerButton::Primary) {
                                    action = Some(item);
                                }
                            }
                        });
                });
            });
        if dismiss
            || action.is_some()
            || menu.response.clicked_elsewhere()
                && !anchor.contains(ctx.pointer_latest_pos().unwrap_or_default())
        {
            self.set_menu(false);
        }
        let selected = self.rows.iter().find(|r| Some(r.pid) == self.selected);
        match action {
            Some(Action::Refresh) => self.refresh(ctx),
            Some(Action::Quit(force)) => self.request(force),
            Some(Action::Pid) => {
                if let Some(pid) = self.selected {
                    self.copy(ctx, pid.to_string())
                }
            }
            Some(Action::Name) => {
                if let Some(row) = selected {
                    self.copy(ctx, row.name.clone())
                }
            }
            Some(Action::OpenPort | Action::Curl) => {
                if self.demo == Some(true)
                    && let Some(port) = selected.and_then(|r| r.port)
                {
                    let url = format!("http://localhost:{port}");
                    if action == Some(Action::OpenPort) {
                        self.notice = Some(format!("Demo · {url}"));
                    } else {
                        self.copy(ctx, format!("curl -s {url}"));
                    }
                }
            }
            Some(Action::Sort(mode)) => {
                self.sort = mode;
                self.ascending = mode == Sort::Pid;
                self.selected = None;
                self.reveal_selection = true;
            }
            Some(Action::Reverse) => {
                self.ascending = !self.ascending;
                self.selected = None;
                self.reveal_selection = true;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, state: &mut Processes, modifiers: Modifiers, events: Vec<Event>) {
        let mut app = silex::Launcher::new(Default::default(), true);
        let input = egui::RawInput {
            events,
            modifiers,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| state.show(ui, &mut app));
        });
        assert!(output.platform_output.commands.is_empty());
    }
    fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                pressed,
                modifiers,
                repeat: false,
                physical_key: None,
            })
            .into()
    }

    #[test]
    fn port_actions_are_first_and_filtering_never_changes_selected_process() {
        let ctx = egui::Context::default();
        let mut state = Processes::default();
        state.navigation_filter(":5173".to_owned());
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        frame(&ctx, &mut state, cmd, key(Key::K, cmd));
        assert_eq!(state.selected, Some(5104));
        frame(&ctx, &mut state, plain, key(Key::PageDown, plain));
        assert_eq!(state.menu_row, 6);
        frame(&ctx, &mut state, plain, key(Key::Home, plain));
        assert_eq!(state.menu_row, 0);
        let items = state.entries();
        assert_eq!(items[0].0, "Open http://localhost:5173");
        assert_eq!(items[1].0, "Copy curl localhost:5173");
        assert!(items[2].1 == Action::Quit(false) && items[3].1 == Action::Quit(true));
        assert!(items[4].1 == Action::Pid && items[5].1 == Action::Refresh);
        assert!(!items.iter().any(|item| matches!(item.1, Action::Sort(_))));
        frame(&ctx, &mut state, plain, key(Key::Enter, plain));
        assert_eq!(
            state.notice.as_deref(),
            Some("Demo · http://localhost:5173")
        );
        frame(&ctx, &mut state, cmd, key(Key::K, cmd));
        let mut events = vec![Event::Text("CURL 517".into())];
        events.extend(key(Key::Enter, plain));
        frame(&ctx, &mut state, plain, events);
        assert!(state.menu);
        assert_eq!(state.entries().len(), 1);
        frame(&ctx, &mut state, plain, key(Key::Enter, plain));
        assert_eq!(
            state.notice.as_deref(),
            Some("Demo · curl -s http://localhost:5173")
        );
        assert_eq!(state.filter, ":5173");
        assert_eq!(state.selected, Some(5104));
    }

    #[test]
    fn empty_menu_and_copy_event_do_not_submit_or_leak_to_the_filter() {
        let ctx = egui::Context::default();
        let mut state = Processes::default();
        let cmd = Modifiers::COMMAND;
        frame(&ctx, &mut state, cmd, key(Key::K, cmd));
        frame(
            &ctx,
            &mut state,
            Modifiers::NONE,
            vec![Event::Text("absent".into())],
        );
        frame(&ctx, &mut state, cmd, key(Key::Enter, cmd));
        assert!(state.menu && state.entries().is_empty() && state.review.is_none());
        frame(&ctx, &mut state, cmd, key(Key::R, cmd));
        assert!(state.menu && state.entries().is_empty());
        assert!(state.back());
        assert!(state.menu && state.menu_filter.is_empty());
        assert!(state.back());
        assert!(!state.menu && state.menu_filter.is_empty());
        frame(&ctx, &mut state, cmd | Modifiers::SHIFT, vec![Event::Copy]);
        assert_eq!(state.notice.as_deref(), Some("Demo · 4821"));
        assert!(state.filter.is_empty() && state.review.is_none());
    }
}
