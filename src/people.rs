//! Calendar, meeting and contact panels. Creating an event requires explicit activation.
mod appointment;
mod contacts;
pub(crate) use contacts::root::RootContacts;
mod preview;
mod schedule;
pub(crate) mod upcoming;
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use silex::{
    Launcher,
    agenda::source::{Kind, Snapshot},
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
struct Source {
    pending: Option<Receiver<Result<Snapshot, String>>>,
    loaded: Option<std::sync::Arc<Snapshot>>,
    export: String,
    editing: bool,
    error: String,
    name: String,
    next_name: String,
}

impl Source {
    fn start(&mut self, ctx: &egui::Context, kind: Kind, demo: bool, file: bool) {
        if demo || self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let path = file.then(|| std::path::PathBuf::from(self.export.trim()));
        self.next_name = if file { "File".into() } else { "System".into() };
        self.pending = Some(rx);
        self.error.clear();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(kind.read(demo, path.as_deref()));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(data) => data,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Read interrupted".into()),
        };
        self.pending = None;
        match result {
            Ok(snapshot) => {
                self.name = std::mem::take(&mut self.next_name);
                self.loaded = Some(std::sync::Arc::new(snapshot));
                self.editing = false;
                self.export.clear();
                true
            }
            Err(error) => {
                self.error = error;
                false
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, kind: Kind, demo: bool) -> bool {
        if demo {
            return false;
        }
        let mut changed = self.poll();
        ui.horizontal_wrapped(|ui| {
            if self.pending.is_some() {
                ui.spinner();
                ui.label("Reading a local snapshot…");
                return;
            }
            if self.loaded.is_some() {
                ui.strong(format!("{} snapshot", self.name));
                if ui.button("Use profile").clicked() {
                    *self = Self::default();
                    changed = true;
                }
            }
            if let Some(label) = kind.label()
                && ui
                    .button(label)
                    .on_hover_text(
                        "Read once into memory. The system may ask for access or open the app.",
                    )
                    .clicked()
            {
                self.start(ui.ctx(), kind, demo, false);
            }
            ui.toggle_value(&mut self.editing, "Choose export…");
        });
        if self.editing {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.export)
                        .char_limit(4096)
                        .desired_width((ui.available_width() - 90.).max(120.))
                        .hint_text(if kind == Kind::Contacts {
                            "Absolute .vcf path"
                        } else {
                            "Absolute .ics path"
                        }),
                );
                if ui
                    .add_enabled(
                        !self.export.is_empty() && self.pending.is_none(),
                        egui::Button::new("Read file"),
                    )
                    .clicked()
                {
                    self.start(ui.ctx(), kind, demo, true);
                }
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        changed
    }
}

#[derive(Default)]
pub struct People {
    navigation_filter: Option<String>,
    pub back: bool,
    opening_contact: Option<Receiver<bool>>,
    from_root: bool,
    meeting_request: Option<bool>,
    meeting_shared: bool,
    pub create_event: bool,
    pub return_schedule: bool,
    actions: bool,
    action_index: usize,
    action_filter: String,
    resume: Option<(String, usize, usize, bool)>,
    saved_demo: Vec<Value>,
    demo_clock: Option<chrono::NaiveDateTime>,
    source: Source,
    mode: String,
    location: String,
    created: Option<std::path::PathBuf>,
    appointment: appointment::Save,
    demo: bool,
    query: String,
    filter: usize,
    meetings: bool,
    rows: Vec<Value>,
    notice: String,
    focus: bool,
    selected: usize,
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

fn contact_values(item: &Value) -> Vec<(String, &str)> {
    let mut values = Vec::new();
    for (label, key) in [
        ("Name", "name"),
        ("Email", "emails"),
        ("Phone", "phones"),
        ("Address", "addresses"),
        ("Birthday", "birthday"),
    ] {
        let value = &item[key];
        for (index, s) in value
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(value))
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.as_str()?)))
            .filter(|(_, s)| !s.is_empty())
        {
            let caption = item["labels"][key][index]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(|| label.to_owned(), |detail| format!("{label} ({detail})"));
            values.push((caption, s));
        }
    }
    values
}

impl People {
    pub(crate) fn navigation_filter(&mut self, text: String) {
        self.navigation_filter = Some(text);
        self.back = false;
        self.return_schedule = false;
        self.create_event = false;
        self.meeting_request = None;
    }

    pub fn started_in_schedule(&self) -> bool {
        self.resume.is_some()
    }
    fn set_actions(&mut self, open: bool) {
        self.focus = !open;
        self.actions = open;
        self.action_index = 0;
        self.action_filter.clear();
    }
    pub fn dismiss_actions(&mut self) -> bool {
        if !self.actions {
            return false;
        }
        self.set_actions(!self.action_filter.is_empty());
        true
    }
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
            let input=ui.add_enabled(!self.appointment.busy(),egui::TextEdit::singleline(&mut self.query).desired_width(f32::INFINITY).char_limit(2048).hint_text("Design review tomorrow 10am for 45m"));
            if self.focus{input.request_focus();self.focus=false;}
            ui.label("Location or meeting URL");
            let location=ui.add_enabled(!self.appointment.busy(),egui::TextEdit::singleline(&mut self.location).desired_width(f32::INFINITY).char_limit(2048).hint_text("Optional"));
            if input.changed()||location.changed(){self.created=None; self.notice.clear(); self.appointment.edited();}
            ui.add_space(12.);
            ui.separator();
            match silex::agenda::draft(&self.query){
                Ok(event)=>{
                    ui.label(RichText::new(&event.title).strong().color(Color32::from_rgb(155,220,204)));
                    let when=if event.all_day{
                        format!("{} · All day",event.start.date())
                    }else{
                        format!("{} – {}",event.start.format("%Y-%m-%d %H:%M"),event.end.format("%Y-%m-%d %H:%M"))
                    };
                    let hover=app.demo && app.options.get("_card").is_some_and(|v|v=="create-event-hover");
                    let button=egui::Button::selectable(hover,format!("When       {when}")).truncate();
                    if ui.add_sized([ui.available_width(),36.],button).on_hover_text("Edit in the event sentence").clicked(){
                        input.request_focus();
                    }
                    ui.weak("Creates one .ics file in your Silex profile. Your original calendar stays unchanged.");
                    if ui.add_enabled(!app.demo && self.created.is_none() && !self.appointment.blocks_local(),egui::Button::new("Create event")).clicked(){
                        match silex::agenda::create(&app.home.join("config"),&event,&self.location){
                            Ok(path)=>{self.created=Some(path);self.notice="Saved in Schedule".into();}
                            Err(e)=>self.notice=e
                        }
                    }
                    if self.created.is_none() {self.appointment.show(ui,app,&event,&self.location);}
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
            let clock = *self
                .demo_clock
                .get_or_insert_with(|| chrono::Local::now().naive_local());
            silex::agenda::desktop_demo(&args, clock)
        } else if let Some(snapshot) = &self.source.loaded {
            snapshot.search(&args)
        } else {
            silex::agenda::cli(&args, &app.home.join("config")).and_then(|s| {
                serde_json::from_str::<Value>(&s).map_err(|_| "Could not read records".to_owned())
            })
        };
        match res {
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
        if app.demo && app.mode == "schedule" {
            self.merge_demo();
        }
    }

    fn schedule(&mut self, ui: &mut egui::Ui, app: &Launcher, first: bool) {
        let mut background = ui.clip_rect();
        background.min.y = ui.cursor().min.y;
        ui.painter()
            .rect_filled(background, 0., Color32::from_gray(15));
        ui.visuals_mut().weak_text_color = Some(Color32::from_gray(155));
        let (moved, activate) = self.schedule_header(ui, app, first);
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if self.rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.36).max(0.));
                if self.query.is_empty() {
                    ui.heading("Clear schedule");
                    ui.weak("No upcoming events in this view");
                } else {
                    ui.heading("No matching events");
                    ui.weak("Try another title or calendar name");
                }
            });
            ui.add_space((ui.available_height() - 36.).max(0.));
            self.schedule_footer(ui, app);
            return;
        }
        let now = if app.demo {
            self.demo_clock.unwrap_or_else(silex::agenda::demo_time)
        } else {
            chrono::Local::now().naive_local()
        };
        let mut open = None;
        if activate {
            self.open_selected(app);
        }
        let height = (ui.available_height() - 31.).max(70.);
        let mut prior = None;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for (i, item) in self.rows.iter().enumerate() {
                    let (Ok(start), Ok(end)) = (
                        chrono::NaiveDateTime::parse_from_str(
                            field(item, "start"),
                            "%Y-%m-%d %H:%M:%S",
                        ),
                        chrono::NaiveDateTime::parse_from_str(
                            field(item, "end"),
                            "%Y-%m-%d %H:%M:%S",
                        ),
                    ) else {
                        continue;
                    };
                    if prior != Some(start.date()) {
                        let label = match (start.date() - now.date()).num_days() {
                            0 => "Today".to_owned(),
                            1 => "Tomorrow".to_owned(),
                            _ => start.format("%A, %b %-d").to_string(),
                        };
                        if prior.is_some() {
                            ui.add_space(13.);
                        }
                        ui.weak(RichText::new(format!("    {label}")).size(12.5));
                        prior = Some(start.date());
                    }
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 44.),
                        egui::Sense::click(),
                    );
                    if moved && self.selected == i {
                        response.scroll_to_me(None);
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let rect = rect.shrink2(egui::vec2(4., 0.));
                    let painter = ui.painter_at(rect);
                    if i == self.selected || response.hovered() {
                        painter.rect_filled(
                            rect,
                            7.,
                            Color32::from_gray(if i == self.selected { 37 } else { 29 }),
                        );
                    }
                    if response.clicked() && !self.actions {
                        self.selected = i;
                    }
                    let name = field(item, "title");
                    let location = field(item, "location");
                    let provider = field(&item["meeting"], "provider");
                    let countdown = schedule::relative(start, end, now, item["all_day"] == true);
                    let right = if !provider.is_empty() {
                        235.
                    } else if !countdown.is_empty() {
                        136.
                    } else {
                        0.
                    };
                    let label_rect = egui::Rect::from_min_max(
                        rect.min + egui::vec2(7., 0.),
                        rect.max - egui::vec2(right, 0.),
                    );
                    let text = ui.painter_at(label_rect);
                    text.text(
                        label_rect.min + egui::vec2(0., 5.),
                        egui::Align2::LEFT_TOP,
                        if name.is_empty() {
                            "Untitled event"
                        } else {
                            name
                        },
                        egui::FontId::proportional(14.),
                        Color32::from_gray(229),
                    );
                    let when = if item["all_day"] == true {
                        "All Day".to_owned()
                    } else if start == end {
                        start.format("%-I:%M %p").to_string()
                    } else {
                        format!(
                            "{} – {}",
                            start.format("%-I:%M %p"),
                            end.format("%-I:%M %p")
                        )
                    };
                    let font = egui::FontId::proportional(12.);
                    let muted = Color32::from_gray(if i == self.selected { 180 } else { 145 });
                    let stamp = text.text(
                        label_rect.left_bottom() - egui::vec2(0., 3.),
                        egui::Align2::LEFT_BOTTOM,
                        when,
                        font.clone(),
                        muted,
                    );
                    let category = field(item, "category");
                    let tag = if category.is_empty() {
                        location
                    } else {
                        category
                    };
                    if category == "Birthdays" {
                        text.text(
                            stamp.right_center() + egui::vec2(5., 0.),
                            egui::Align2::LEFT_CENTER,
                            "· Birthdays",
                            font.clone(),
                            muted,
                        );
                    } else if !tag.is_empty() {
                        let color = match category {
                            "Engineering" => Color32::from_rgb(27, 173, 248),
                            "Design" => Color32::from_rgb(204, 115, 225),
                            "Family" => Color32::from_rgb(99, 218, 56),
                            "Milestones" => Color32::from_rgb(255, 149, 0),
                            _ => Color32::from_gray(135),
                        };
                        let dot = stamp.right_center() + egui::vec2(10., 0.);
                        text.rect_filled(
                            egui::Rect::from_center_size(dot, egui::Vec2::splat(8.)),
                            1.,
                            color,
                        );
                        text.text(
                            dot + egui::vec2(8., 0.),
                            egui::Align2::LEFT_CENTER,
                            tag,
                            font.clone(),
                            muted,
                        );
                    }
                    if !location.is_empty() {
                        response.on_hover_text(location);
                    }
                    let button = egui::Rect::from_center_size(
                        rect.right_center() - egui::vec2(62., 0.),
                        egui::vec2(110., 24.),
                    );
                    if !countdown.is_empty() {
                        let anchor = if provider.is_empty() {
                            rect.right_center() - egui::vec2(7., 0.)
                        } else {
                            button.left_center() - egui::vec2(10., 0.)
                        };
                        painter.text(
                            anchor,
                            egui::Align2::RIGHT_CENTER,
                            countdown,
                            egui::FontId::proportional(12.5),
                            muted,
                        );
                    }
                    if !provider.is_empty() {
                        let url = target(item, app.demo);
                        let join =
                            ui.interact(button, ui.id().with(("join", i)), egui::Sense::click());
                        painter.rect_filled(
                            button,
                            5.,
                            Color32::from_gray(if join.hovered() {
                                95
                            } else if i == self.selected {
                                79
                            } else {
                                54
                            }),
                        );
                        schedule::join_label(&painter, button, provider);
                        if join.clicked() && !self.actions {
                            if app.demo {
                                self.notice = "Demo · no meeting opened".into();
                            } else {
                                open = url;
                            }
                        }
                    }
                }
            });
        if let Some(url) = open
            && silex::platform::open(url).is_err()
        {
            self.notice = "Could not open the meeting link".into();
        }
        self.schedule_footer(ui, app);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let navigation = self.navigation_filter.take();
        let contacts = app.mode == "contacts";
        let first = self.mode != app.mode || self.demo != app.demo;
        if first {
            let carry = self.demo == app.demo
                && matches!(
                    (self.mode.as_str(), app.mode.as_str()),
                    ("schedule", "create-event") | ("create-event", "schedule")
                );
            let saved_demo = if carry && app.demo {
                std::mem::take(&mut self.saved_demo)
            } else {
                vec![]
            };
            let resume = if carry { self.resume.take() } else { None };
            let source = if carry {
                std::mem::take(&mut self.source)
            } else {
                Source::default()
            };
            *self = Self {
                mode: app.mode.clone(),
                meeting_shared: self.meeting_shared,
                demo: app.demo,
                focus: true,
                saved_demo,
                demo_clock: if carry { self.demo_clock } else { None },
                resume,
                source,
                ..Self::default()
            };
            if app.mode == "schedule"
                && let Some((q, index, filter, meetings)) = self.resume.take()
            {
                self.query = q;
                self.selected = index;
                self.filter = filter;
                self.meetings = meetings;
            }
        }
        if app.mode == "create-event" {
            if first && app.demo && !self.started_in_schedule() {
                self.query = app
                    .options
                    .get("_event_query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Design review tomorrow 10am for 45m")
                    .into();
                self.location = "Studio".into();
            }
            if app.demo {
                self.preview(ui, app);
            } else {
                self.creator(ui, app);
            }
            return;
        }
        let kind = if contacts {
            Kind::Contacts
        } else {
            Kind::Schedule
        };
        let navigated = navigation.is_some();
        if let Some(filter) = navigation {
            self.query = filter;
            self.selected = 0;
            self.set_actions(false);
            self.resume = None;
            self.filter = 0;
            self.meetings = false;
            self.source.editing = false;
            self.focus = true;
        }
        let changed = self.source.show(ui, kind, app.demo);
        if app.mode == "schedule" {
            self.schedule(ui, app, first || changed || navigated);
            return;
        }
        if contacts {
            self.contacts_panel(ui, app, first || changed || navigated);
            return;
        }
        let mut refresh = first || changed;
        ui.horizontal(|ui| {
            ui.heading("Join Next Meeting");
            if app.demo {
                ui.weak("Demo");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                refresh |= ui.button("Refresh").clicked();
                ui.weak(if self.source.loaded.is_some() {
                    "Snapshot"
                } else {
                    "calendar.ics"
                });
            });
        });
        if refresh {
            self.refresh(app);
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if self.rows.len() > 1 {
            ui.label("Meetings overlap · Choose one to join");
        }
        ui.separator();
        if self.rows.is_empty() {
            ui.weak("No upcoming meetings with a link");
            return;
        }
        let accent = Color32::from_rgb(155, 220, 204);
        let mut open = None;
        egui::ScrollArea::vertical().show_rows(ui, 65., self.rows.len(), |ui, range| {
            for i in range {
                let item = &self.rows[i];
                ui.push_id(i, |ui| {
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
    fn navigation_searches_fresh_contacts_and_schedule_without_inheriting_actions() {
        let mut app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut people = People::default();
        let draw = |people: &mut People, app: &Launcher| {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| people.show(ui, app));
            });
        };
        for (mode, query) in [("contacts", "Ada"), ("schedule", "engineering")] {
            app.mode = mode.into();
            people.navigation_filter(query.into());
            draw(&mut people, &app);
            assert_eq!(people.query, query);
            if mode == "contacts" {
                assert_eq!(field(&people.rows[0], "name"), "Ada Example");
            }
            people.actions = true;
            people.meetings = true;
            people.create_event = true;
            people.filter = 2;
            people.meeting_request = Some(true);
            people.source.editing = true;
            people.navigation_filter("no-match-6938".into());
            draw(&mut people, &app);
            draw(&mut people, &app);
            assert!(people.rows.is_empty());
            assert_eq!(people.query, "no-match-6938");
            assert!(!people.meetings && !people.create_event && !people.actions);
            assert!(people.meeting_request.is_none() && people.opening_contact.is_none());
            assert!(!people.source.editing && people.source.pending.is_none());
            assert_eq!((people.filter, people.selected), (0, 0));
        }
    }

    #[test]
    fn no_external_activation_in_demo() {
        let row = serde_json::json!({"meeting":{"url":"https://meet.google.com/example"}});
        assert!(target(&row, true).is_none());
        assert!(target(&row, false).is_some());
        let file = serde_json::json!({"meeting":{"url":"file:///example"}});
        assert!(target(&file, false).is_none());
    }

    #[test]
    fn personal_reads_and_clipboard_dispatch_require_explicit_activation() {
        let mut source = Source::default();
        let ctx = egui::Context::default();
        source.start(&ctx, Kind::Contacts, true, false);
        source.start(&ctx, Kind::Schedule, true, true);
        assert!(source.pending.is_none());
        let card = serde_json::json!({"name":"Fixture","emails":["one@example.test","two@example.test"],"phones":["555-0123"],"addresses":["Example Ave"]});
        let entries = contact_values(&card);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[2], ("Email".into(), "two@example.test"));
        assert_eq!(entries[4], ("Address".into(), "Example Ave"));
        let labeled =
            serde_json::json!({"emails":["one@example.test"],"labels":{"emails":["Work"]}});
        assert_eq!(
            contact_values(&labeled)[0],
            ("Email (Work)".into(), "one@example.test")
        );
    }
    #[test]
    fn create_event_cards_keep_input_and_preview_without_writes() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "create-event".into();
        app.options
            .insert("_event_query".into(), "Lunch tomorrow 1pm".into());
        let mut scenes = std::collections::BTreeSet::new();
        for card in ["create-event", "create-event-hover"] {
            app.options.insert("_card".into(), card.into());
            let mut people = People::default();
            let context = egui::Context::default();
            let frame = context.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| people.show(ui, &app));
            });
            assert_eq!(people.query, "Lunch tomorrow 1pm");
            assert!(people.created.is_none());
            assert!(scenes.insert(format!("{:?}", frame.shapes)));
        }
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
            assert_eq!(people.rows.len(), if mode == "schedule" { 5 } else { 6 });
        }
        app.mode = "join-meeting".into();
        people.refresh(&app);
        assert_eq!(people.rows.len(), 1);
        assert_eq!(
            people.rows[0]["title"],
            "Switchblade Ranking & Motion Review"
        );
        app.mode = "create-event".into();
        people.prefill("Lunch tomorrow 1pm", true);
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| people.show(ui, &app));
        });
        assert_eq!(people.query, "Lunch tomorrow 1pm");
        assert!(people.created.is_none());
    }
}
