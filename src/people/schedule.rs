//! Schedule navigation shares the visible rows with the mouse and keyboard.
use super::{Launcher, People, egui, field, target};
use egui::{Align2, FontId, Key, Modifiers, vec2};

pub(super) fn relative(
    start: chrono::NaiveDateTime,
    end: chrono::NaiveDateTime,
    now: chrono::NaiveDateTime,
    all_day: bool,
) -> String {
    let duration = |seconds: i64| {
        let minutes = (seconds + 59) / 60;
        if minutes < 60 {
            format!("{minutes}m")
        } else if minutes % 60 == 0 {
            format!("{}h", minutes / 60)
        } else {
            format!("{}h {}m", minutes / 60, minutes % 60)
        }
    };
    if all_day {
        return String::new();
    }
    let wait = (start - now).num_seconds();
    if start <= now && now < end {
        format!("Now · {} left", duration((end - now).num_seconds()))
    } else if (1..=14400).contains(&wait) {
        format!("In {}", duration(wait))
    } else {
        String::new()
    }
}

fn primary(provider: &str) -> String {
    match provider {
        "" => "Open".into(),
        "Google Meet" => "Join Meet".into(),
        name => format!("Join {name}"),
    }
}

pub(super) fn join_label(painter: &egui::Painter, button: egui::Rect, provider: &str) {
    let color = egui::Color32::from_gray(225);
    let text = painter.layout_no_wrap(primary(provider), FontId::proportional(12.5), color);
    let center = button.center() - vec2(text.size().x / 2. + 3., 0.);
    let stroke = egui::Stroke::new(1_f32, color);
    painter.rect_stroke(
        egui::Rect::from_center_size(center, vec2(7., 6.)),
        1.,
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.line_segment([center + vec2(5., -2.), center + vec2(5., 2.)], stroke);
    painter.galley(center + vec2(11., -text.size().y / 2.), text, color);
}

impl People {
    fn start_draft(&mut self) {
        self.resume = Some((
            self.query.clone(),
            self.selected,
            self.filter,
            self.meetings,
        ));
        self.actions = false;
        self.create_event = true;
    }

    pub(super) fn open_selected(&mut self, app: &Launcher) {
        let Some(item) = self.rows.get(self.selected) else {
            return;
        };
        if let Some(url) = target(item, app.demo) {
            if silex::platform::open(url).is_err() {
                self.notice = "Could not open the meeting link".into();
            }
        } else {
            self.notice = if app.demo && item["meeting"]["url"].is_string() {
                "Demo · no meeting opened".into()
            } else {
                let location = field(item, "location");
                format!("{}  {}", field(item, "title"), location)
            };
        }
    }

    pub(super) fn schedule_header(
        &mut self,
        ui: &mut egui::Ui,
        app: &Launcher,
        first: bool,
    ) -> (bool, bool) {
        let mut refresh = first;
        let mut moved = false;
        let mut activate = false;
        let cmd = Modifiers::COMMAND;
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        if !self.source.editing {
            if key(cmd, Key::K) {
                self.actions = !self.actions;
                self.action_index = 0;
            }
            if key(cmd, Key::N) {
                self.start_draft();
            }
            if key(cmd, Key::R) {
                refresh = true;
                self.actions = false;
            }
            let down = key(Modifiers::NONE, Key::ArrowDown);
            let up = key(Modifiers::NONE, Key::ArrowUp);
            if down || up {
                let cursor = if self.actions {
                    &mut self.action_index
                } else {
                    &mut self.selected
                };
                *cursor = (*cursor + usize::from(down)).saturating_sub(usize::from(up));
                self.action_index = self.action_index.min(if app.demo { 5 } else { 6 });
                moved = !self.actions;
            }
            if key(Modifiers::NONE, Key::Enter) {
                if self.actions {
                    self.choose(app, self.action_index);
                } else {
                    activate = true;
                }
            }
        }
        if app.demo {
            ui.add_space(6.);
        }
        ui.horizontal(|ui| {
            if app.demo {
                let (r, back) = ui.allocate_exact_size(vec2(32., 28.), egui::Sense::click());
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "‹",
                    FontId::proportional(23.),
                    ui.visuals().text_color(),
                );
                if back.clicked() && !self.dismiss_actions() {
                    self.back = true;
                }
            }
            let width = if app.demo {
                ui.available_width()
            } else {
                (ui.available_width() - 165.).max(100.)
            };
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(width)
                    .hint_text("Filter upcoming events…")
                    .frame(false)
                    .font(FontId::proportional(19.))
                    .char_limit(512),
            );
            if self.focus && !self.source.editing {
                response.request_focus();
                self.focus = false;
            }
            if response.changed() {
                self.selected = 0;
                refresh = true;
                self.actions = false;
                activate = false;
            }
            if !app.demo {
                ui.menu_button(["Upcoming", "Today", "Tomorrow"][self.filter], |ui| {
                    for (i, label) in ["Upcoming", "Today", "Tomorrow"].iter().enumerate() {
                        if ui.selectable_value(&mut self.filter, i, *label).changed() {
                            refresh = true;
                            ui.close();
                        }
                    }
                    refresh |= ui.checkbox(&mut self.meetings, "Video meetings").changed();
                    if ui.button("Refresh").clicked() {
                        refresh = true;
                        ui.close();
                    }
                });
            }
        });
        if app.demo {
            ui.add_space(19.);
        }
        if refresh {
            self.refresh(app);
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        (moved, activate)
    }

    fn choose(&mut self, app: &Launcher, index: usize) {
        self.actions = false;
        match index {
            0 => {
                self.start_draft();
                return;
            }
            1 => {}
            2..=4 => {
                self.filter = index - 2;
                self.selected = 0;
            }
            5 => {
                self.meetings = !self.meetings;
                self.selected = 0;
            }
            6 => {
                self.request_meeting(app.demo);
                return;
            }
            _ => return,
        }
        self.refresh(app);
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
    }

    pub(super) fn schedule_footer(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let open = self.actions;
        ui.horizontal(|ui| {
            ui.set_min_height(30.);
            ui.weak(if self.meetings {
                "  Schedule · Video"
            } else {
                ["  Schedule", "  Schedule · Today", "  Schedule · Tomorrow"][self.filter]
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let modifier = if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Ctrl"
                };
                use crate::desktop::results::shortcut;
                ui.visuals_mut().override_text_color = Some(egui::Color32::from_gray(180));
                if shortcut(ui, "Actions", &[modifier, "K"]).clicked() {
                    self.actions = !self.actions;
                    self.action_index = 0;
                }
                if (!app.demo || self.rows.is_empty())
                    && shortcut(ui, "Create Event", &[modifier, "N"]).clicked()
                {
                    self.start_draft();
                }
                if let Some(item) = self.rows.get(self.selected) {
                    let label = primary(field(&item["meeting"], "provider"));
                    if shortcut(ui, &label, &["Enter"]).clicked() {
                        self.open_selected(app);
                    }
                }
            });
        });
        if self.actions {
            let popup = egui::Area::new("schedule-actions".into())
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-10., -42.))
                .movable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(215.);
                        for (n, label) in [
                            "Create Event",
                            "Refresh",
                            "Upcoming",
                            "Today",
                            "Tomorrow",
                            if self.meetings {
                                "Show all events"
                            } else {
                                "Video meetings only"
                            },
                            if self.meeting_shared {
                                "Remove event from Root"
                            } else {
                                "Share next on Root · 30m"
                            },
                        ]
                        .into_iter()
                        .take(if app.demo { 6 } else { 7 })
                        .enumerate()
                        {
                            if ui.selectable_label(self.action_index == n, label).clicked() {
                                self.choose(app, n);
                            }
                        }
                    });
                });
            if open && popup.response.clicked_elsewhere() {
                self.actions = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(
        app: &Launcher,
        people: &mut People,
        ctx: &egui::Context,
        key: Option<(Key, Modifiers)>,
    ) {
        let events = key
            .into_iter()
            .map(|(key, modifiers)| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .collect();
        let frame = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| people.show(ui, app));
            },
        );
        assert!(frame.platform_output.commands.is_empty());
    }

    #[test]
    fn schedule_badges_follow_the_four_hour_horizon_and_round_up() {
        let at = silex::agenda::demo_time();
        let after = |seconds| at + chrono::Duration::seconds(seconds);
        assert_eq!(relative(after(61), after(3600), at, false), "In 2m");
        assert_eq!(relative(after(14400), after(16200), at, false), "In 4h");
        assert_eq!(relative(after(14401), after(16200), at, false), "");
        assert_eq!(relative(after(-901), after(61), at, false), "Now · 2m left");
        assert_eq!(relative(after(-901), after(61), at, true), "");
        assert_eq!(relative(after(-901), at, at, false), "");
        assert_eq!(primary("Google Meet"), "Join Meet");
    }

    #[test]
    fn draft_cancel_restores_filter_and_selection_and_empty_search_can_create() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "schedule".into();
        let mut people = People::default();
        let ctx = egui::Context::default();
        draw(&app, &mut people, &ctx, None);
        people.query = "engineering".into();
        draw(&app, &mut people, &ctx, Some((Key::R, Modifiers::COMMAND)));
        assert_eq!(people.rows.len(), 2);
        draw(
            &app,
            &mut people,
            &ctx,
            Some((Key::ArrowDown, Modifiers::NONE)),
        );
        assert_eq!(people.selected, 1);
        draw(&app, &mut people, &ctx, Some((Key::N, Modifiers::COMMAND)));
        assert!(people.create_event);
        app.mode = "create-event".into();
        draw(&app, &mut people, &ctx, None);
        assert!(people.started_in_schedule() && people.query.is_empty());
        draw(
            &app,
            &mut people,
            &ctx,
            Some((Key::Backspace, Modifiers::NONE)),
        );
        assert!(people.return_schedule);
        app.mode = "schedule".into();
        draw(&app, &mut people, &ctx, None);
        assert_eq!(people.query, "engineering");
        assert_eq!(people.selected, 1);
        people.query = "no such title".into();
        people.refresh(&app);
        assert!(people.rows.is_empty());
        draw(&app, &mut people, &ctx, Some((Key::K, Modifiers::COMMAND)));
        assert!(people.actions);
        draw(&app, &mut people, &ctx, Some((Key::Enter, Modifiers::NONE)));
        assert!(people.create_event && !people.actions);
    }

    #[test]
    fn demo_preview_inserts_a_sorted_searchable_event_in_memory_only() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "create-event".into();
        let mut people = People::default();
        let ctx = egui::Context::default();
        people.prefill("Lunch tomorrow 1pm", true);
        draw(&app, &mut people, &ctx, None);
        assert!(people.saved_demo.is_empty());
        draw(&app, &mut people, &ctx, Some((Key::Enter, Modifiers::NONE)));
        assert!(people.return_schedule && people.created.is_none());
        assert_eq!(people.saved_demo.len(), 1);
        app.mode = "schedule".into();
        draw(&app, &mut people, &ctx, None);
        assert_eq!(people.rows.len(), 6);
        assert!(
            people
                .rows
                .windows(2)
                .all(|p| field(&p[0], "start") <= field(&p[1], "start"))
        );
        people.query = "lunch".into();
        people.refresh(&app);
        assert_eq!(people.rows.len(), 1);
        assert_eq!(people.rows[0]["title"], "Lunch");
        people.filter = 1;
        people.refresh(&app);
        assert!(people.rows.is_empty());
        people.filter = 2;
        people.refresh(&app);
        assert_eq!(people.rows.len(), 1);
    }
}
