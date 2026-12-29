//! Calendar, meeting and contact panels. Creating an event requires explicit activation.
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use silex::Launcher;

#[derive(Default)]
pub struct People {
    mode: String,
    location: String,
    created: Option<std::path::PathBuf>,
    demo: bool,
    query: String,
    filter: usize,
    meetings: bool,
    rows: Vec<Value>,
    notice: String,
    focus: bool,
}

fn field<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default()
}

fn target(item: &Value, demo: bool) -> Option<&str> {
    let s = field(&item["meeting"], "url");
    if demo {
        return None;
    }
    let u = url::Url::parse(s).ok()?;
    (u.scheme() == "https" && u.has_host() && u.username().is_empty() && u.password().is_none())
        .then_some(s)
}

impl People {
    pub fn prefill(&mut self, text: &str, demo: bool) {
        *self = Self {
            mode: "create-event".into(),
            demo,
            query: text.to_owned(),
            focus: true,
            ..Default::default()
        }
    }
    fn creator(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.heading("Create Event");
            ui.weak("Local time · one-time appointment");
            ui.add_space(10.);
            ui.label("Event, date and time");
            let input=ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(f32::INFINITY).char_limit(2048).hint_text("Design review tomorrow 10am for 45m"));
            if self.focus{input.request_focus();self.focus=false;}
            ui.label("Location or meeting URL");
            let location=ui.add(egui::TextEdit::singleline(&mut self.location).desired_width(f32::INFINITY).char_limit(2048).hint_text("Optional"));
            if input.changed()||location.changed(){self.created=None; self.notice.clear();}
            ui.add_space(12.);
            ui.separator();
            match silex::agenda::draft(&self.query){
                Ok(event)=>{
                    ui.label(RichText::new(&event.title).strong().color(Color32::from_rgb(155,220,204)));
                    if event.all_day{
                        ui.label(format!("{} · All day",event.start.date()));
                    }else{
                        ui.label(format!("{} – {}",event.start.format("%Y-%m-%d %H:%M"),event.end.format("%Y-%m-%d %H:%M")));
                    }
                    ui.weak("Creates one .ics file in your Silex profile. Your original calendar stays unchanged.");
                    if ui.add_enabled(!app.demo&&self.created.is_none(),egui::Button::new("Create event")).clicked(){
                        match silex::agenda::create(&app.home.join("config"),&event,&self.location){
                            Ok(path)=>{self.created=Some(path);self.notice="Saved in Schedule".into();}
                            Err(e)=>self.notice=e
                        }
                    }
                    if let Some(path)=&self.created && !app.demo && ui.button("Open in calendar app").clicked() && !path.to_str().is_some_and(|p|silex::platform::open(p).is_ok()){
                        self.notice="Cannot open this event in the system calendar".into();
                    }
                }
                Err(e)=>{ui.weak(e);}
            }
            if app.demo{ui.weak("Demo · saving disabled");}
            if !self.notice.is_empty(){ui.label(&self.notice);}
        });
    }

    fn refresh(&mut self, app: &Launcher) {
        self.rows.clear();
        self.notice.clear();
        let mut args = vec![app.mode.clone()];
        if app.mode == "join-meeting" {
            args = vec!["schedule".into(), "upcoming".into(), "meetings".into()];
        } else if app.mode == "schedule" {
            args.push(["upcoming", "today", "tomorrow"][self.filter].into());
            if self.meetings {
                args.push("meetings".into());
            }
        }
        // Keep the search field a single argument so it cannot set command options.
        if !self.query.trim().is_empty() {
            args.push(self.query.trim().to_owned());
        }
        let res = if app.demo {
            silex::agenda::demo(&args)
        } else {
            silex::agenda::cli(&args, &app.home.join("config"))
        };
        match res.and_then(|s| {
            serde_json::from_str::<Value>(&s).map_err(|_| "Could not read records".to_owned())
        }) {
            Ok(mut data) => {
                let key = if app.mode != "contacts" {
                    "events"
                } else {
                    "contacts"
                };
                if let Value::Array(rows) = data[key].take() {
                    self.rows = if app.mode == "join-meeting" {
                        silex::agenda::join_choices(rows)
                    } else {
                        rows
                    };
                }
                if let Some(n) = data["skipped"].as_u64().filter(|&n| n > 0) {
                    self.notice = format!("Skipped {n} canceled or unsupported events");
                }
            }
            Err(e) => self.notice = e,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let contacts = app.mode == "contacts";
        let first = self.mode != app.mode || self.demo != app.demo;
        if first {
            *self = Self {
                mode: app.mode.clone(),
                demo: app.demo,
                focus: true,
                ..Self::default()
            };
        }
        if app.mode == "create-event" {
            if first && app.demo {
                self.query = "Design review tomorrow 10am for 45m".into();
                self.location = "Studio".into();
            }
            self.creator(ui, app);
            return;
        }
        let joining = app.mode == "join-meeting";
        let mut refresh = first;
        ui.horizontal(|ui| {
            ui.heading(if contacts {
                "Contacts"
            } else if joining {
                "Join Next Meeting"
            } else {
                "Schedule"
            });
            if app.demo {
                ui.weak("Demo");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                refresh |= ui.button("Refresh").clicked();
                ui.weak(if contacts {
                    "contacts.vcf"
                } else {
                    "calendar.ics"
                });
            });
        });
        ui.add_space(6.);
        if !joining {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .hint_text(if contacts {
                        "Search name, email or phone"
                    } else {
                        "Search event or location"
                    }),
            );
            if self.focus {
                search.request_focus();
                self.focus = false;
            }
            refresh |= search.changed();
            if !contacts {
                ui.horizontal_wrapped(|ui| {
                    for (i, label) in ["Upcoming", "Today", "Tomorrow"].iter().enumerate() {
                        refresh |= ui.selectable_value(&mut self.filter, i, *label).changed();
                    }
                    ui.separator();
                    refresh |= ui.checkbox(&mut self.meetings, "Video meetings").changed();
                });
            }
        }
        if refresh {
            self.refresh(app);
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if joining && self.rows.len() > 1 {
            ui.label("Meetings overlap · Choose one to join");
        }
        ui.separator();
        if self.rows.is_empty() {
            ui.weak(if joining {
                "No upcoming meetings with a link"
            } else {
                "No matches"
            });
            return;
        }
        let accent = Color32::from_rgb(155, 220, 204);
        let mut open = None;
        egui::ScrollArea::vertical().show_rows(ui, 65., self.rows.len(), |ui, range| {
            for i in range {
                let item = &self.rows[i];
                ui.push_id(i, |ui| {
                    if contacts {
                        let name = field(item, "name");
                        ui.label(
                            RichText::new(if name.is_empty() { "Contact" } else { name })
                                .strong()
                                .color(accent),
                        );
                        ui.label(
                            [field(item, "organization"), field(item, "title")]
                                .into_iter()
                                .filter(|v| !v.is_empty())
                                .collect::<Vec<_>>()
                                .join(" · "),
                        );
                        let details = ["emails", "phones"]
                            .into_iter()
                            .filter_map(|k| item[k].as_array())
                            .flatten()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("   ");
                        ui.add(egui::Label::new(details).truncate());
                    } else {
                        let title = field(item, "title");
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if title.is_empty() {
                                    "Untitled event"
                                } else {
                                    title
                                })
                                .strong()
                                .color(accent),
                            );
                            if item["ongoing"] == true {
                                ui.weak("Now");
                            }
                            let provider = field(&item["meeting"], "provider");
                            if !provider.is_empty() {
                                let url = target(item, app.demo);
                                if ui
                                    .add_enabled(
                                        url.is_some(),
                                        egui::Button::new(format!("Join {provider}")),
                                    )
                                    .clicked()
                                {
                                    open = url;
                                }
                            }
                        });
                        let start = field(item, "start");
                        if item["all_day"] == true {
                            ui.label(format!(
                                "{} · All day",
                                start.split_whitespace().next().unwrap_or_default()
                            ));
                        } else {
                            ui.label(format!("{start} – {}", field(item, "end")));
                        }
                        ui.add(egui::Label::new(field(item, "location")).truncate());
                    }
                    ui.separator();
                });
            }
        });
        if let Some(url) = open
            && silex::platform::open(url).is_err()
        {
            self.notice = "Could not open the meeting link".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_external_activation_in_demo() {
        let row = serde_json::json!({"meeting":{"url":"https://meet.google.com/example"}});
        assert!(target(&row, true).is_none());
        assert!(target(&row, false).is_some());
        let file = serde_json::json!({"meeting":{"url":"file:///example"}});
        assert!(target(&file, false).is_none());
    }

    #[test]
    fn synthetic_people_panel() {
        let mut app = Launcher::new(std::path::PathBuf::new(), true);
        let mut people = People::default();
        let context = egui::Context::default();
        for mode in ["contacts", "schedule"] {
            app.mode = mode.into();
            let _ = context.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| people.show(ui, &app));
            });
            assert_eq!(people.rows.len(), 2);
        }
        app.mode = "join-meeting".into();
        people.refresh(&app);
        assert_eq!(people.rows.len(), 1);
        assert_eq!(people.rows[0]["title"], "Design review");
        app.mode = "create-event".into();
        people.prefill("Lunch tomorrow 1pm", true);
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| people.show(ui, &app));
        });
        assert_eq!(people.query, "Lunch tomorrow 1pm");
        assert!(people.created.is_none());
    }
}
