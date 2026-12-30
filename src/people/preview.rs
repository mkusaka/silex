//! Synthetic appointments live only within a demo Schedule session.
use super::{Launcher, People, egui, field};
use egui::{Align2, FontId, Key, Modifiers, vec2};
use serde_json::json;
use silex::agenda::{Draft, demo_time, draft_at};

impl People {
    pub(super) fn merge_demo(&mut self) {
        if self.meetings || self.saved_demo.is_empty() {
            return;
        }
        let day = demo_time().date();
        let date = match self.filter {
            1 => Some(day.to_string()),
            2 => day.succ_opt().map(|d| d.to_string()),
            _ => None,
        };
        let query = self.query.to_lowercase();
        for item in &self.saved_demo {
            if date
                .as_ref()
                .is_some_and(|d| !field(item, "start").starts_with(d))
            {
                continue;
            }
            let corpus = format!(
                "{} {} {}",
                field(item, "title"),
                field(item, "location"),
                field(item, "category")
            )
            .to_lowercase();
            if query.split_whitespace().all(|term| corpus.contains(term)) {
                self.rows.push(item.clone());
            }
        }
        self.rows
            .sort_by(|a, b| field(a, "start").cmp(field(b, "start")));
    }

    fn submit_demo(&mut self, event: &Draft) {
        if self.saved_demo.len() >= 100 {
            self.notice = "Demo calendar is full".into();
            return;
        }
        self.saved_demo.push(json!({
            "title":event.title,"start":event.start.to_string(),"end":event.end.to_string(),
            "all_day":event.all_day,"category":"Personal","location":self.location,
            "ongoing":event.start<=demo_time()&&event.end>demo_time(),
        }));
        self.resume = None;
        self.return_schedule = true;
    }

    pub(super) fn preview(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let mut cancel = false;
        let submit = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if self.query.is_empty()
            && self.started_in_schedule()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            self.return_schedule = true;
            return;
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            let (r, back) = ui.allocate_exact_size(vec2(32., 28.), egui::Sense::click());
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "‹",
                FontId::proportional(23.),
                ui.visuals().text_color(),
            );
            cancel = back.clicked() || ui.button("Create Event").clicked();
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .frame(false)
                    .char_limit(2048)
                    .font(FontId::proportional(18.))
                    .hint_text("Event title, date and time…")
                    .desired_width(f32::INFINITY),
            );
            if self.focus {
                response.request_focus();
                self.focus = false;
            }
            if response.changed() {
                self.notice.clear();
            }
        });
        let draft = draft_at(&self.query, demo_time());
        ui.add_space(18.);
        if let Ok(event) = &draft {
            let when = if event.all_day {
                format!("{} · All day", event.start.date())
            } else {
                format!(
                    "{} – {}",
                    event.start.format("%a, %b %-d · %-I:%M %p"),
                    event.end.format("%-I:%M %p")
                )
            };
            let (r, row) =
                ui.allocate_exact_size(vec2(ui.available_width(), 62.), egui::Sense::click());
            let hover = app
                .options
                .get("_card")
                .is_some_and(|v| v == "create-event-hover")
                || row.hovered();
            let ink = ui.visuals().text_color();
            let p = ui.painter_at(r);
            p.rect_filled(r, 8., ink.gamma_multiply(if hover { 0.19 } else { 0.11 }));
            p.text(
                r.min + vec2(15., 10.),
                Align2::LEFT_TOP,
                &event.title,
                FontId::proportional(16.),
                ink,
            );
            p.text(
                r.min + vec2(15., 34.),
                Align2::LEFT_TOP,
                when,
                FontId::proportional(13.),
                ui.visuals().weak_text_color(),
            );
            if row.clicked() {
                self.focus = true;
            }
            ui.add_space(12.);
            ui.horizontal(|ui| {
                ui.label("Location");
                ui.add(
                    egui::TextEdit::singleline(&mut self.location)
                        .desired_width(f32::INFINITY)
                        .char_limit(2048)
                        .hint_text("Optional"),
                );
            });
        } else if let Err(error) = &draft {
            ui.weak(error);
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        ui.add_space((ui.available_height() - 36.).max(0.));
        ui.horizontal(|ui| {
            ui.weak("  Demo · saved in memory only");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save = ui
                    .add_enabled(draft.is_ok(), egui::Button::new("Create Event  ↵"))
                    .clicked();
                cancel |= ui.button("Cancel").clicked();
                if !cancel
                    && (submit || save)
                    && let Ok(event) = draft
                {
                    self.submit_demo(&event);
                }
            });
        });
        if cancel {
            self.return_schedule = self.started_in_schedule();
            self.back = !self.return_schedule;
        }
    }
}
