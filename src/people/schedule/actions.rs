//! Resolve actions only against the selected event in the current snapshot.
use super::{Key, Launcher, People, egui, field, primary, target};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Join,
    Link,
    Details,
    Late,
    Create,
    Refresh,
    Calendar,
    Day(usize),
    Meetings,
    Share,
}

fn clock(item: &Value, key: &str) -> Option<String> {
    let when =
        chrono::NaiveDateTime::parse_from_str(field(item, key), "%Y-%m-%d %H:%M:%S%.f").ok()?;
    Some(when.format("%-I:%M %p").to_string())
}

fn payload(item: &Value, action: Action) -> Option<String> {
    let timed = item["all_day"] != true;
    match action {
        Action::Link => target(item, false).map(str::to_owned),
        Action::Details => {
            let time = if timed {
                format!("{} – {}", clock(item, "start")?, clock(item, "end")?)
            } else {
                "All Day".into()
            };
            Some(format!("{} ({time})", field(item, "title")))
        }
        Action::Late if timed => Some(format!(
            "I’m running a few minutes late for our {} meeting. Please go ahead without me.",
            clock(item, "start")?
        )),
        _ => None,
    }
}

pub(super) fn take_copy_link(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        let mut copy = false;
        let mods = input.modifiers;
        let chord = |m: egui::Modifiers| m.command && m.shift && !m.alt;
        input.events.retain(|event| {
            match event {
                egui::Event::Copy if chord(mods) => copy = true,
                egui::Event::Key {
                    key: Key::C,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if chord(*modifiers) => copy |= !*repeat,
                _ => return true,
            }
            false
        });
        copy
    })
}

// These are app launch targets only. No event fields or calendar URLs
// supplied by an import may enter this command.
fn calendar_command(os: &str) -> Option<std::process::Command> {
    use std::process::{Command, Stdio};
    let (program, target) = match os {
        "macos" => ("/usr/bin/open", "ical://"),
        "windows" => ("explorer.exe", "outlookcal:"),
        _ => return None,
    };
    let mut command = Command::new(program);
    command
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Some(command)
}

pub(super) fn calendar_available(demo: bool) -> bool {
    demo || cfg!(any(windows, target_os = "macos"))
}

impl People {
    pub(super) fn open_calendar(&mut self, demo: bool) {
        if demo {
            self.notice = "Demo · no calendar opened".into();
            return;
        }
        if let Some(mut child) =
            calendar_command(std::env::consts::OS).and_then(|mut cmd| cmd.spawn().ok())
        {
            self.notice.clear();
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        } else {
            self.notice = "Could not open calendar".into();
        }
    }

    fn entries(&self, demo: bool) -> Vec<(Action, String)> {
        use Action::*;
        let mut choices = Vec::new();
        if let Some(item) = self.rows.get(self.selected) {
            if target(item, false).is_some() {
                choices.push((Join, primary(field(&item["meeting"], "provider"))));
                choices.push((Link, "Copy Meeting Link".into()));
            }
            choices.push((Details, "Copy Event Details".into()));
            if item["all_day"] != true {
                choices.push((Late, "Copy Running Late Message".into()));
            }
        }
        choices.extend([
            (Create, "Create Event".into()),
            (Refresh, "Refresh Schedule".into()),
        ]);
        if calendar_available(demo) {
            choices.push((
                Calendar,
                if cfg!(windows) {
                    "Open Outlook Calendar"
                } else {
                    "Open Calendar App"
                }
                .into(),
            ));
        }
        choices.extend([
            (Day(0), "Upcoming".into()),
            (Day(1), "Today".into()),
            (Day(2), "Tomorrow".into()),
            (
                Meetings,
                if self.meetings {
                    "Show all events"
                } else {
                    "Video meetings only"
                }
                .into(),
            ),
        ]);
        if !demo {
            choices.push((
                Share,
                if self.meeting_shared {
                    "Remove event from Root"
                } else {
                    "Share next on Root · 30m"
                }
                .into(),
            ));
        }
        let filter = self.action_filter.to_lowercase();
        choices.retain(|(action, title)| {
            let mut low = title.to_lowercase();
            if *action == Create {
                low.push_str(" new add meeting");
            }
            filter.split_whitespace().all(|term| low.contains(term))
        });
        choices
    }

    pub(super) fn choose_schedule(&mut self, ctx: &egui::Context, app: &Launcher, choice: Action) {
        use Action::*;
        self.set_actions(false);
        match choice {
            Join => self.open_selected(app),
            Calendar => self.open_calendar(app.demo),
            Link | Details | Late => {
                let Some(text) = self
                    .rows
                    .get(self.selected)
                    .and_then(|row| payload(row, choice))
                else {
                    return;
                };
                let label = match choice {
                    Link => "meeting link",
                    Details => "event details",
                    _ => "message",
                };
                if app.demo {
                    self.notice = format!("Demo · Copy {label}");
                } else {
                    ctx.copy_text(text);
                    self.notice = format!("Copied {label}");
                }
            }
            Create => self.start_draft(),
            Share => self.request_meeting(app.demo),
            Refresh | Day(_) | Meetings => {
                if let Day(index) = choice {
                    self.filter = index;
                    self.selected = 0;
                }
                if choice == Meetings {
                    self.meetings = !self.meetings;
                    self.selected = 0;
                }
                self.refresh(app);
                self.selected = self.selected.min(self.rows.len().saturating_sub(1));
            }
        }
    }

    pub(super) fn schedule_menu(&mut self, ctx: &egui::Context, app: &Launcher, was_open: bool) {
        use crate::desktop::navigation::{Page, Step};
        let step = Step::filtered_list(ctx, !self.action_filter.is_empty());
        let copy = take_copy_link(ctx);
        let key = ctx.input(|i| {
            if !i.focused
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Ime(_)
                    )
                })
            {
                return None;
            }
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !modifiers.shift && !modifiers.alt => Some((*key, modifiers.command)),
                _ => None,
            })
        });
        let mut choice = None;
        let mut close = false;
        let menu = egui::Area::new("schedule-actions".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -42.))
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(252.);
                    let id = ui.make_persistent_id("schedule-menu-query");
                    ui.memory_mut(|m| m.request_focus(id));
                    let changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.action_filter)
                                .id(id)
                                .desired_width(f32::INFINITY)
                                .hint_text("Search actions…"),
                        )
                        .changed();
                    let entries = self.entries(app.demo);
                    if changed {
                        self.action_index = 0;
                    }
                    if let Some(step) = step {
                        self.action_index = Page::fixed(self.action_index.saturating_sub(5), 6)
                            .advance(step, self.action_index, entries.len());
                    }
                    self.action_index = self.action_index.min(entries.len().saturating_sub(1));
                    if !changed && step.is_none() {
                        if copy {
                            choice = Some(Action::Link);
                        } else if key == Some((Key::Enter, false)) {
                            close = true;
                            choice = entries.get(self.action_index).map(|entry| entry.0);
                        } else if let Some((key, true)) = key {
                            choice = entries
                                .iter()
                                .find(|(action, _)| {
                                    matches!(
                                        (key, action),
                                        (Key::N, Action::Create)
                                            | (Key::R, Action::Refresh)
                                            | (Key::O, Action::Calendar)
                                    )
                                })
                                .map(|entry| entry.0);
                        }
                    }
                    if entries.is_empty() {
                        ui.weak("No matching actions");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(225.)
                        .show(ui, |ui| {
                            let modifier = if cfg!(target_os = "macos") {
                                "Cmd"
                            } else {
                                "Ctrl"
                            };
                            for (index, (action, title)) in entries.into_iter().enumerate() {
                                let label = match action {
                                    Action::Join => format!("{title}    Enter"),
                                    Action::Link => format!("{title}    {modifier}+Shift+C"),
                                    Action::Calendar => format!("{title}    {modifier}+O"),
                                    Action::Refresh => format!("{title}    {modifier}+R"),
                                    Action::Create => format!("{title}    {modifier}+N"),
                                    _ => title,
                                };
                                let row = ui.selectable_label(index == self.action_index, label);
                                if (changed || step.is_some()) && index == self.action_index {
                                    row.scroll_to_me(None);
                                }
                                if !changed && row.clicked_by(egui::PointerButton::Primary) {
                                    choice = Some(action);
                                }
                            }
                        });
                });
            });
        if let Some(action) = choice {
            self.choose_schedule(ctx, app, action);
        } else if close || was_open && menu.response.clicked_elsewhere() {
            self.set_actions(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    use serde_json::json;

    fn meeting() -> Value {
        json!({"title":"Example","location":"Do not copy","start":"2030-01-01 03:00:00","end":"2030-01-01 04:00:00","meeting":{"provider":"Google Meet","url":"https://meet.google.com/example"}})
    }

    #[test]
    fn calendar_launch_uses_a_fixed_handler_with_no_event_arguments() {
        for (os, launcher, uri) in [
            ("macos", "/usr/bin/open", "ical://"),
            ("windows", "explorer.exe", "outlookcal:"),
        ] {
            let plan = calendar_command(os).unwrap();
            assert_eq!(plan.get_program(), launcher);
            assert_eq!(plan.get_args().collect::<Vec<_>>(), [uri]);
        }
        assert!(calendar_command("linux").is_none());
    }

    #[test]
    fn selected_event_controls_action_order_and_private_payloads() {
        let mut people = People {
            rows: vec![meeting()],
            ..Default::default()
        };
        let entries = people.entries(true);
        assert_eq!(
            entries[..4].iter().map(|e| e.0).collect::<Vec<_>>(),
            [Action::Join, Action::Link, Action::Details, Action::Late]
        );
        assert_eq!(
            payload(&meeting(), Action::Details).unwrap(),
            "Example (3:00 AM – 4:00 AM)"
        );
        assert_eq!(
            payload(&meeting(), Action::Late).unwrap(),
            "I’m running a few minutes late for our 3:00 AM meeting. Please go ahead without me."
        );
        assert_eq!(
            payload(&meeting(), Action::Link).unwrap(),
            "https://meet.google.com/example"
        );
        people.rows[0] = json!({"title":"Holiday","all_day":true});
        assert_eq!(people.entries(true)[0].0, Action::Details);
        assert_eq!(people.entries(true)[1].0, Action::Create);
        assert_eq!(
            payload(&people.rows[0], Action::Details).unwrap(),
            "Holiday (All Day)"
        );
        assert!(payload(&people.rows[0], Action::Late).is_none());
        people.rows.clear();
        assert_eq!(people.entries(true)[0].0, Action::Create);
    }

    #[test]
    fn action_filter_stays_separate_and_demo_copy_has_no_platform_commands() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "schedule".into();
        let mut people = People {
            mode: "schedule".into(),
            demo: true,
            rows: vec![meeting()],
            query: "example".into(),
            ..Default::default()
        };
        let press = |k, m| {
            [true, false].map(|pressed| egui::Event::Key {
                key: k,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: m,
            })
        };
        let step = |p: &mut People, events, modifiers| {
            let out = ctx.run(
                egui::RawInput {
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| p.show(ui, &app));
                },
            );
            assert!(out.platform_output.commands.is_empty());
        };
        let cmd = Modifiers::COMMAND;
        let plain = Modifiers::NONE;
        step(&mut people, press(Key::K, cmd).into(), cmd);
        step(
            &mut people,
            vec![egui::Event::Text("details".into())],
            plain,
        );
        assert!(people.actions);
        assert!(people.dismiss_actions());
        assert!(people.actions);
        let mut events = vec![egui::Event::Text("running late".into())];
        events.extend(press(Key::Enter, plain));
        step(&mut people, events, plain);
        assert_eq!(people.query, "example");
        assert!(people.actions && people.notice.is_empty());
        step(&mut people, press(Key::Enter, plain).into(), plain);
        assert_eq!(people.notice, "Demo · Copy message");
        assert!(!people.actions);
        step(&mut people, vec![egui::Event::Copy], cmd | Modifiers::SHIFT);
        assert_eq!(people.notice, "Demo · Copy meeting link");
        step(&mut people, press(Key::O, cmd).into(), cmd);
        assert_eq!(people.notice, "Demo · no calendar opened");
    }
}
