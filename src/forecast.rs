//! Weather stays offline until the user explicitly requests a forecast.
mod footer;
mod graphics;
use eframe::egui::{self, Color32};
use graphics::icon;
use serde_json::{Value, json};
use silex::online::places::{self, Place, Suggestions};
use silex::online::weather_cache;
type SearchResult = Receiver<Result<Vec<Place>, String>>;
use std::sync::mpsc::{self, Receiver, TryRecvError};
const WARM: Color32 = Color32::from_rgb(255, 200, 115);

#[derive(Default)]
pub struct Forecast {
    pub back: bool,
    actions: bool,
    city: String,
    home: Option<std::path::PathBuf>,
    saved: bool,
    widget_refresh: bool,
    last_request: Option<i64>,
    hour: usize,
    week: bool,
    suggestions: Suggestions,
    searching: Option<SearchResult>,
    editing: bool,
    selected: Option<Place>,
    imperial: bool,
    demo: bool,
    demo_code: Option<u8>,
    pending: Option<Receiver<Result<Value, String>>>,
    data: Option<Value>,
    error: Option<String>,
}
pub(crate) fn condition(code: &Value) -> &'static str {
    match code.as_u64() {
        Some(0) => "Sunny",
        Some(1) => "Mostly Sunny",
        Some(2) => "Partly Cloudy",
        Some(3) => "Overcast",
        Some(45 | 48) => "Fog",
        Some(51 | 53 | 55) => "Drizzle",
        Some(56 | 57 | 66 | 67) => "Freezing Rain",
        Some(61 | 63 | 65) => "Rain",
        Some(71 | 73 | 75 | 77 | 85 | 86) => "Snow",
        Some(80..=82) => "Showers",
        Some(95 | 96 | 99) => "Thunderstorm",
        _ => "Unavailable",
    }
}
fn description(reading: &Value) -> &'static str {
    match (reading["weather_code"].as_u64(), reading["is_day"] == false) {
        (Some(0), true) => "Clear",
        (Some(1), true) => "Mostly Clear",
        _ => condition(&reading["weather_code"]),
    }
}
fn measure(v: &Value, suffix: &str) -> String {
    v.as_f64()
        .map_or_else(|| "—".into(), |n| format!("{n:.0}{suffix}"))
}
fn demo(imperial: bool) -> Value {
    let temp = |f: f64| if imperial { f } else { (f - 32.) / 1.8 };
    let hourly=(0..10).map(|i|json!({
        "time":format!("2026-11-26T{:02}:00",12+i),
        "temperature":temp([64.2,66.,67.5,67.,65.2,62.4,59.8,57.6,55.8,54.2][i]),
        "weather_code":([2,1,0,0,2,2,3,2,1,0][i]),"rain_percent":([5,5,0,0,10,10,15,15,10,5][i]),
        "is_day":i<7,
    })).collect::<Vec<_>>();
    let daily=(0..7).map(|i|json!({
        "date":(["2026-11-26","2026-11-27","2026-11-28","2026-11-29","2026-11-30","2026-12-01","2026-12-02"][i]),
        "min":temp([52.,50.,49.,48.,51.,53.,52.][i]),"max":temp([68.,66.,63.,61.,65.,69.,67.][i]),
        "weather_code":([2,0,61,80,1,0,2][i]),"rain_percent":([10,0,65,40,5,0,15][i])
    })).collect::<Vec<_>>();
    json!({"location":"San Francisco","temperature_unit":if imperial{"°F"}else{"°C"},
        "wind_unit":if imperial{"mph"}else{"km/h"},"current":{"time":"2026-11-26T12:00",
        "temperature":temp(64.2),"apparent_temperature":temp(62.8),"weather_code":2,"humidity_percent":62,
        "wind_speed":if imperial{11.4}else{18.35},"wind_direction":295},"hourly":hourly,"daily":daily})
}

fn selected_demo(imperial: bool, index: usize, week: bool) -> Value {
    let mut weather = demo(imperial);
    let i = index.min(7);
    let hour = weather["hourly"][i].clone();
    let wind = 11.4 - i as f64 * 0.6;
    weather["selected_hour"] = json!(i);
    weather["week"] = json!(week);
    weather["current"]["temperature"] = hour["temperature"].clone();
    weather["current"]["weather_code"] = hour["weather_code"].clone();
    weather["current"]["is_day"] = hour["is_day"].clone();
    weather["current"]["humidity_percent"] = json!(62 + 2 * i);
    weather["current"]["apparent_temperature"] =
        json!(hour["temperature"].as_f64().unwrap() - if imperial { 1.4 } else { 1.4 / 1.8 });
    weather["current"]["wind_speed"] = json!(if imperial { wind } else { wind * 1.609344 });
    weather
}
fn local_city(city: &str, imperial: bool, index: usize, week: bool) -> Option<Value> {
    let query = city.trim().to_lowercase();
    let (name, offset) = [
        ("San Francisco", 0.),
        ("Tokyo", -6.),
        ("London", -14.),
        ("Sydney", 12.),
    ]
    .into_iter()
    .find(|(name, _)| name.to_lowercase().starts_with(&query))?;
    let mut weather = selected_demo(imperial, index, week);
    if name == "San Francisco" {
        return Some(weather);
    }
    weather["location"] = json!(format!("{name} · Demo"));
    let offset = if imperial { offset } else { offset / 1.8 };
    let adjust = |n: &mut Value| {
        if let Some(v) = n.as_f64() {
            *n = json!(v + offset);
        }
    };
    adjust(&mut weather["current"]["temperature"]);
    adjust(&mut weather["current"]["apparent_temperature"]);
    for hour in weather["hourly"].as_array_mut()? {
        adjust(&mut hour["temperature"]);
    }
    for day in weather["daily"].as_array_mut()? {
        adjust(&mut day["min"]);
        adjust(&mut day["max"]);
    }
    Some(weather)
}
fn sky(ui: &egui::Ui) {
    let area = ui.ctx().content_rect();
    ui.painter().rect_filled(area, 0., Color32::from_gray(15));
    let mut mesh = egui::Mesh::default();
    for (row, colors) in [
        [[36, 43, 52], [56, 57, 60], [43, 48, 56]],
        [[33, 40, 50], [51, 53, 56], [39, 44, 51]],
        [[28, 34, 41], [40, 42, 46], [32, 36, 42]],
        [[21, 24, 29], [27, 29, 32], [23, 26, 30]],
        [[16, 18, 20], [18, 19, 21], [17, 18, 20]],
        [[15, 15, 15], [15, 15, 15], [15, 15, 15]],
    ]
    .into_iter()
    .enumerate()
    {
        for (col, [r, g, b]) in colors.into_iter().enumerate() {
            let pos = egui::pos2(
                area.left() + area.width() * col as f32 / 2.,
                area.top() + row as f32 * 41.,
            );
            mesh.colored_vertex(pos, Color32::from_rgb(r, g, b));
            if row > 0 && col > 0 {
                let n = (row * 3 + col) as u32;
                mesh.add_triangle(n - 4, n - 3, n);
                mesh.add_triangle(n - 4, n, n - 1)
            }
        }
    }
    ui.painter().add(mesh);
}

fn direction(v: &Value) -> &'static str {
    let Some(angle) = v.as_u64().filter(|&n| n <= 360) else {
        return "";
    };
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((angle * 2 + 45) / 90 % 8) as usize]
}
impl Forecast {
    fn find(&mut self, ctx: &egui::Context) {
        let city = self.city.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        self.searching = Some(rx);
        self.error = None;
        std::thread::spawn(move || {
            let _ = tx.send(places::search(&city));
            ctx.request_repaint();
        });
    }
    fn request(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() || self.city.trim().is_empty() {
            return;
        }
        let place = self
            .selected
            .clone()
            .or_else(|| self.suggestions.exact(&self.city));
        let unit = self.imperial;
        self.editing = false;
        let mut args = vec!["weather".into(), self.city.trim().to_owned()];
        if self.imperial {
            args.push("--fahrenheit".into())
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        self.error = None;
        self.last_request = Some(chrono::Utc::now().timestamp());
        self.selected = place.clone();
        match std::thread::Builder::new()
            .name("silex-weather".into())
            .spawn(move || {
                let data = if let Some(place) = place {
                    place.forecast(unit)
                } else {
                    silex::online::cli(&args).and_then(|s| {
                        serde_json::from_str(&s)
                            .map_err(|_| "Unexpected forecast response.".to_owned())
                    })
                };
                let _ = tx.send(data);
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.error = Some("Could not start the forecast worker.".into()),
        }
    }
    fn poll(&mut self) {
        if let Some(rx) = &self.searching {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.error = Some("City worker stopped.".into()),
                Ok(Err(e)) => self.error = Some(e),
                Ok(Ok(items)) => {
                    if items.is_empty() {
                        self.error = Some("No matching cities.".into());
                    }
                    self.suggestions.put(&self.city, items);
                    self.editing = true;
                }
            }
            self.searching = None;
        }
        let Some(rx) = &self.pending else { return };
        let response = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Forecast worker stopped. Try again.".into()),
            Ok(result) => result,
        };
        self.pending = None;
        match response {
            Ok(mut data) => {
                self.saved = false;
                self.hour = 0;
                data["fetched_s"] = json!(chrono::Utc::now().timestamp());
                self.data = Some(data);
                self.error = None
            }
            Err(error) => self.error = Some(error),
        }
    }
    fn widget_due(&self, now: i64) -> bool {
        self.widget_refresh
            && !self.demo
            && !self.city.trim().is_empty()
            && !self.editing
            && self.searching.is_none()
            && self.pending.is_none()
            && self
                .last_request
                .is_none_or(|at| now.saturating_sub(at) >= 120)
            && (self.error.is_some()
                || self
                    .data
                    .as_ref()
                    .and_then(|d| d["fetched_s"].as_i64())
                    .is_none_or(|at| now.saturating_sub(at) >= 900))
    }
    /// Poll only a saved city shown in an active Root widget. The checkbox
    /// lives in memory and is cleared when the user changes the location.
    pub(crate) fn widget_reading(
        &mut self,
        app: &silex::Launcher,
        ctx: &egui::Context,
        saved_city: &str,
    ) -> Option<&Value> {
        if app.demo
            || self.demo
            || self.home.as_ref() != Some(&app.home)
            || saved_city.is_empty()
            || self.city.trim() != saved_city
        {
            return None;
        }
        self.poll();
        if self.widget_due(chrono::Utc::now().timestamp()) {
            self.request(ctx);
        }
        self.data.as_ref()
    }
    fn demo_reading(&self) -> Option<Value> {
        let mut view = local_city(&self.city, self.imperial, self.hour, self.week)?;
        // A proof changes the initial observation and hour zero only.
        if let Some(code) = self.demo_code
            && self.city.trim().is_empty()
        {
            view["hourly"][0]["weather_code"] = json!(code);
            if self.hour == 0 {
                view["current"]["weather_code"] = json!(code);
            }
        }
        Some(view)
    }
    fn load_profile(&mut self, app: &silex::Launcher) {
        if app.demo && !self.demo {
            let arg = app
                .options
                .get("_weather")
                .and_then(Value::as_str)
                .unwrap_or_default();
            *self = Self {
                demo: true,
                imperial: app.options.get("_weather_units").and_then(Value::as_str) != Some("c"),
                hour: arg
                    .parse::<usize>()
                    .ok()
                    .filter(|i| *i < 8)
                    .unwrap_or_default(),
                week: arg == "week",
                demo_code: match arg {
                    "clear" => Some(0),
                    "overcast" => Some(3),
                    "rain" => Some(63),
                    "storm" => Some(95),
                    "snow" => Some(73),
                    _ => None,
                },
                ..Default::default()
            };
        }
        if !app.demo && self.home.as_ref() != Some(&app.home) {
            let (prefs, data) = weather_cache::load(&app.home);
            *self = Self {
                home: Some(app.home.clone()),
                city: prefs.city,
                selected: prefs.place,
                imperial: prefs.imperial.unwrap_or_else(|| {
                    data.as_ref().is_some_and(|d| d["temperature_unit"] == "°F")
                }),
                saved: data.is_some(),
                data,
                ..Default::default()
            };
        }
    }

    pub(crate) fn navigation_query(&mut self, app: &silex::Launcher, query: String) {
        self.load_profile(app);
        // A draft is never the saved city. Drop stale receivers and widget
        // refresh consent before painting it, even if the names coincide.
        *self = Self {
            city: query.chars().take(128).collect(),
            demo: app.demo,
            home: self.home.take(),
            imperial: self.imperial,
            editing: true,
            ..Default::default()
        };
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &silex::Launcher) {
        self.load_profile(app);
        self.draw(ui, app.demo)
    }
    fn draw(&mut self, ui: &mut egui::Ui, is_demo: bool) {
        if self.demo != is_demo {
            *self = Self {
                demo: is_demo,
                imperial: is_demo,
                ..Default::default()
            };
        }
        if !is_demo {
            self.poll()
        }
        sky(ui);
        ui.visuals_mut().weak_text_color = Some(Color32::from_gray(180));
        let busy = !is_demo && (self.pending.is_some() || self.searching.is_some());
        let mut fetch = false;
        if is_demo
            && !self.actions
            && self.city.is_empty()
            && let Some(advance) = ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowRight) {
                    Some(true)
                } else if i.key_pressed(egui::Key::ArrowLeft) {
                    Some(false)
                } else {
                    None
                }
            })
        {
            self.hour = if advance {
                (self.hour + 1).min(7)
            } else {
                self.hour.saturating_sub(1)
            };
            self.week = false;
        }
        ui.add_enabled_ui(!busy, |ui| self.header(ui));
        if is_demo {
            self.forecast_actions(ui);
        }
        if !is_demo {
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.city.trim().chars().count() >= 2,
                            egui::Button::new("Find cities"),
                        )
                        .on_hover_text("Search Open-Meteo for this name")
                        .clicked()
                    {
                        self.find(ui.ctx());
                    }
                    fetch = ui
                        .add_enabled(
                            !self.city.trim().is_empty(),
                            egui::Button::new("Get forecast"),
                        )
                        .clicked();
                });
            });
        }
        if is_demo {
            let Some(data) = self.demo_reading() else {
                ui.label("Offline samples · San Francisco, Tokyo, London or Sydney");
                return;
            };
            if let Some(hour) = render(ui, &data, self.city.trim().is_empty()) {
                self.hour = hour.min(7);
                self.week = false;
            }
            return;
        }
        if self.searching.is_some() {
            ui.spinner();
            ui.label("Finding cities…");
            return;
        }
        if self.editing && self.pending.is_none() && !fetch {
            ui.horizontal_wrapped(|ui| {
                for place in self.suggestions.matching(&self.city) {
                    if ui.button(&place.label).clicked() {
                        self.city = place.label.clone();
                        self.data = None;
                        self.saved = false;
                        self.selected = Some(place);
                        self.editing = false;
                        self.error = None;
                    }
                }
            });
        }
        if fetch {
            self.request(ui.ctx())
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading forecast…");
            });
            return;
        }
        if let Some(error) = &self.error {
            ui.colored_label(WARM, error);
        }
        if let Some(data) = &mut self.data {
            weather_cache::convert(data, self.imperial);
            let mut view = data.clone();
            if self.hour > 0
                && let Some(hour) = data["hourly"][self.hour].as_object()
            {
                view["current"] = Value::Object(hour.clone());
                view["selected_hour"] = json!(self.hour);
            }
            ui.horizontal(|ui| {
                if let Some(home) = &self.home
                    && ui
                        .add_enabled(
                            !self.saved,
                            egui::Button::new(if self.saved { "Saved" } else { "Save offline" }),
                        )
                        .on_hover_text(
                            "Keep this city, coordinates, units and forecast in this profile",
                        )
                        .clicked()
                {
                    match weather_cache::save(home, self.city.trim(), self.selected.as_ref(), data)
                    {
                        Ok(()) => self.saved = true,
                        Err(_) => self.error = Some("Could not save this forecast.".into()),
                    }
                }
                if self.saved || self.widget_refresh {
                    ui.checkbox(&mut self.widget_refresh,"Refresh on Root · 15 min")
                        .on_hover_text("While the weather widget is visible, send this saved location to Open-Meteo every 15 minutes for this session. Retry failures after two minutes.");
                }
                if data["cached"] == true {
                    let age = chrono::Utc::now()
                        .timestamp()
                        .saturating_sub(data["fetched_s"].as_i64().unwrap_or_default())
                        .max(0);
                    ui.weak(format!("Cached {} min ago", age / 60));
                }
                if ui.button("Copy summary").clicked() {
                    let c = &view["current"];
                    ui.ctx().copy_text(format!(
                        "{}: {} {} (Feels like {}, Humidity {}, Wind {} {})",
                        data["location"].as_str().unwrap_or_default(),
                        measure(
                            &c["temperature"],
                            data["temperature_unit"].as_str().unwrap_or("°")
                        ),
                        description(c),
                        measure(&c["apparent_temperature"], "°"),
                        measure(&c["humidity_percent"], "%"),
                        measure(&c["wind_speed"], data["wind_unit"].as_str().unwrap_or("")),
                        direction(&c["wind_direction"])
                    ));
                }
                ui.toggle_value(&mut self.week, "Week");
            });
            view["week"] = json!(self.week);
            if let Some(hour) = render(ui, &view, false) {
                self.hour = hour;
            }
        } else {
            ui.add_space(8.);
            ui.weak(
                "Find cities sends a name to Open-Meteo. Get forecast sends known coordinates or looks up the name first.",
            );
        }
    }
}
fn render(ui: &mut egui::Ui, data: &Value, current_city: bool) -> Option<usize> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 0.;
    let current = &data["current"];
    let wind = data["wind_unit"].as_str().unwrap_or("");
    let today = &data["daily"][0];
    let muted = Color32::from_rgb(177, 184, 191);
    let white = Color32::from_rgb(245, 247, 251);
    let (head, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.), egui::Sense::hover());
    response.on_hover_text(format!(
        "{}  {}",
        current["time"].as_str().unwrap_or("").replace('T', "  "),
        data["temperature_unit"].as_str().unwrap_or("")
    ));
    let painter = ui.painter_at(head);
    let text = |pos, align, value: String, font, color| {
        painter.text(pos, align, value, egui::FontId::proportional(font), color);
    };
    let temp = measure(&current["temperature"], "°");
    let big = painter.text(
        head.left_center() + egui::vec2(10., 0.),
        egui::Align2::LEFT_CENTER,
        &temp,
        egui::FontId::proportional(if temp.len() > 4 { 43. } else { 62. }),
        white,
    );
    let details = big.right_center() + egui::vec2(36., 1.);
    let place = ui.painter_at(egui::Rect::from_min_max(
        egui::pos2(details.x, head.top()),
        head.max - egui::vec2(210., 0.),
    ));
    let city = place.text(
        details - egui::vec2(0., 20.),
        egui::Align2::LEFT_CENTER,
        data["location"].as_str().unwrap_or("Forecast"),
        egui::FontId::proportional(17.),
        white,
    );
    if current_city {
        let tip = city.right_center() + egui::vec2(13., -4.);
        for corner in [egui::vec2(-7., 3.), egui::vec2(-3., 7.)] {
            place.add(egui::Shape::convex_polygon(
                vec![tip, tip + corner, tip + egui::vec2(-4., 4.)],
                muted,
                egui::Stroke::NONE,
            ));
        }
    }
    text(
        details,
        egui::Align2::LEFT_CENTER,
        description(current).to_owned(),
        14.,
        white,
    );
    text(
        details + egui::vec2(0., 20.),
        egui::Align2::LEFT_CENTER,
        format!(
            "H {}   L {}",
            measure(&today["max"], "°"),
            measure(&today["min"], "°")
        ),
        14.,
        muted,
    );
    for (i, (name, val)) in [
        ("Feels like", measure(&current["apparent_temperature"], "°")),
        ("Humidity", measure(&current["humidity_percent"], "%")),
        (
            "Wind",
            format!(
                "{} {wind} {}",
                measure(&current["wind_speed"], ""),
                direction(&current["wind_direction"])
            ),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let pos = head.right_center() + egui::vec2(-10., 1. + (i as f32 - 1.) * 21.);
        text(
            pos - egui::vec2(180., 0.),
            egui::Align2::LEFT_CENTER,
            name.into(),
            14.,
            muted,
        );
        text(pos, egui::Align2::RIGHT_CENTER, val, 14., white);
    }
    let rule = |ui: &mut egui::Ui, height: f32, y: f32| {
        let (r, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        ui.painter().line_segment(
            [
                r.left_top() + egui::vec2(11., y),
                r.right_top() + egui::vec2(-11., y),
            ],
            egui::Stroke::new(1_f32, Color32::from_gray(40)),
        );
    };
    rule(ui, 17., 5.5);
    let width = ui.available_width();
    egui::ScrollArea::horizontal()
        .id_salt("hour-strip")
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.horizontal(|ui| {
                for (i, hour) in data["hourly"].as_array().into_iter().flatten().enumerate() {
                    let (rect, hover) = ui.allocate_exact_size(
                        egui::vec2((width / 8.).max(60.), 74.),
                        egui::Sense::click(),
                    );
                    if hover.clicked() {
                        chosen = Some(i);
                    }
                    let center = rect.center()
                        + egui::vec2(
                            (i.min(7) as f32 - 3.5) * (width / 8. - 82.).clamp(0., 10.) / 7.,
                            0.,
                        );
                    let rect = egui::Rect::from_center_size(center, egui::vec2(60., 74.));
                    let p = ui.painter_at(rect);
                    let focused = i == data["selected_hour"].as_u64().unwrap_or(0) as usize;
                    if focused || hover.hovered() {
                        p.rect_filled(rect, 10., Color32::from_white_alpha(35));
                    }
                    let n = hour["time"]
                        .as_str()
                        .and_then(|s| s.split_once('T'))
                        .and_then(|(_, v)| v.get(..2))
                        .and_then(|s| s.parse::<usize>().ok());
                    let stamp = if i == 0 {
                        "Now".into()
                    } else if let Some(n) = n {
                        format!("{}{}", (n + 11) % 12 + 1, if n < 12 { "a" } else { "p" })
                    } else {
                        "—".into()
                    };
                    p.text(
                        center - egui::vec2(0., 21.),
                        egui::Align2::CENTER_CENTER,
                        stamp,
                        egui::FontId::proportional(13.),
                        if focused { white } else { muted },
                    );
                    icon(
                        &p,
                        center + egui::vec2(0., 1.),
                        &hour["weather_code"],
                        hour["is_day"] == false,
                        1.,
                        white,
                    );
                    p.text(
                        center + egui::vec2(0., 23.),
                        egui::Align2::CENTER_CENTER,
                        measure(&hour["temperature"], "°"),
                        egui::FontId::proportional(15.),
                        white,
                    );
                    hover.on_hover_text(format!(
                        "{}   ·   Rain {}",
                        description(hour),
                        measure(&hour["rain_percent"], "%")
                    ));
                }
            })
        });
    rule(ui, 22., 12.5);
    let days = data["daily"].as_array()?;
    let count = if data["week"] == true { 7 } else { 5 };
    let low = days
        .iter()
        .take(count)
        .filter_map(|d| d["min"].as_f64())
        .reduce(f64::min)
        .unwrap_or_default();
    let high = days
        .iter()
        .take(count)
        .filter_map(|d| d["max"].as_f64())
        .reduce(f64::max)
        .unwrap_or_default();
    let limit = (ui.available_height() - 42.).max(45.);
    let row_height = if data["week"] == true {
        (limit / 7. - ui.spacing().item_spacing.y).max(17.)
    } else {
        30.
    };
    egui::ScrollArea::vertical()
        .id_salt("week")
        .max_height(limit)
        .show(ui, |ui| {
            for (i, d) in days.iter().take(count).enumerate() {
                let (rect, hover) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_height),
                    egui::Sense::hover(),
                );
                let p = ui.painter_at(rect);
                let x =
                    |fraction: f32| rect.left_center() + egui::vec2(rect.width() * fraction, 0.);
                let date = d["date"].as_str().unwrap_or_default();
                let name = if i == 0 {
                    "Today".into()
                } else {
                    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                        .map_or_else(|_| date.into(), |day| day.format("%a").to_string())
                };
                let font = egui::FontId::proportional(14.);
                p.text(
                    x(0.016),
                    egui::Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    white,
                );
                icon(&p, x(0.116), &d["weather_code"], false, 0.9, white);
                p.text(
                    x(0.14),
                    egui::Align2::LEFT_CENTER,
                    condition(&d["weather_code"]),
                    egui::FontId::proportional(13.),
                    muted,
                );
                if d["rain_percent"].as_u64().is_some_and(|v| v >= 20) {
                    p.text(
                        x(0.524),
                        egui::Align2::RIGHT_CENTER,
                        measure(&d["rain_percent"], "%"),
                        font.clone(),
                        Color32::from_rgb(180, 207, 240),
                    );
                }
                p.text(
                    x(0.594),
                    egui::Align2::RIGHT_CENTER,
                    measure(&d["min"], "°"),
                    font.clone(),
                    muted,
                );
                p.text(
                    x(0.984),
                    egui::Align2::RIGHT_CENTER,
                    measure(&d["max"], "°"),
                    font,
                    white,
                );
                let at = graphics::range(
                    &p,
                    x(0.61),
                    x(0.938),
                    d,
                    low,
                    high,
                    data["temperature_unit"] == "°F",
                );
                if i == 0
                    && let Some(temp) = current["temperature"].as_f64()
                {
                    p.circle(
                        at(temp),
                        3.,
                        white,
                        egui::Stroke::new(1.2_f32, Color32::BLACK),
                    );
                }
                hover.on_hover_text(format!(
                    "{date}   ·   Rain {}",
                    measure(&d["rain_percent"], "%")
                ));
            }
        });
    if data.get("source").is_some() {
        ui.weak(format!(
            "Open-Meteo   ·   {}    {}",
            current["time"].as_str().unwrap_or("").replace('T', "  "),
            data["temperature_unit"].as_str().unwrap_or("")
        ));
    }
    chosen
}
#[test]
fn navigation_city_is_a_draft_without_saved_coordinates_or_refresh() {
    let app = silex::Launcher::new(Default::default(), true);
    let mut view = Forecast {
        demo: true,
        imperial: true,
        saved: true,
        widget_refresh: true,
        pending: Some(mpsc::channel().1),
        searching: Some(mpsc::channel().1),
        data: Some(json!({"name":"Old"})),
        ..Default::default()
    };
    view.navigation_query(&app, "東京".into());
    view.load_profile(&app);
    assert_eq!(view.city, "東京");
    assert!(view.editing && view.imperial);
    assert!(!view.saved && !view.widget_refresh);
    assert!(view.pending.is_none() && view.searching.is_none());
    assert!(view.data.is_none() && view.selected.is_none());
    assert!(view.last_request.is_none());
    view.navigation_query(&app, "海".repeat(140));
    assert_eq!(view.city.chars().count(), 128);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widget_requests_need_consent_and_obey_both_intervals() {
        let mut weather = Forecast {
            city: "Synthetic".into(),
            data: Some(json!({"fetched_s":1000})),
            ..Default::default()
        };
        assert!(!weather.widget_due(1900));
        weather.widget_refresh = true;
        assert!(!weather.widget_due(1899));
        assert!(weather.widget_due(1900));
        weather.error = Some("offline".into());
        weather.last_request = Some(1500);
        assert!(!weather.widget_due(1619));
        assert!(weather.widget_due(1620));
        weather.demo = true;
        assert!(!weather.widget_due(3000));
        weather.demo = false;
        weather.city.clear();
        assert!(!weather.widget_due(3000));
    }

    #[test]
    fn demo_and_live_entry_do_not_request_network() {
        let ctx = egui::Context::default();
        let mut forecast = Forecast {
            city: "Example".into(),
            ..Default::default()
        };
        for is_demo in [true, false] {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| forecast.draw(ui, is_demo));
            });
            assert!(!output.shapes.is_empty());
            assert!(forecast.pending.is_none() && forecast.data.is_none());
        }
        assert_eq!(demo(false)["hourly"].as_array().unwrap().len(), 10);
        assert_eq!(demo(true)["daily"].as_array().unwrap().len(), 7);
        assert_eq!(measure(&demo(true)["current"]["temperature"], "°F"), "64°F");
    }
    #[test]
    fn weather_proofs_override_only_the_first_synthetic_hour() {
        let ctx = egui::Context::default();
        let mut app = silex::Launcher::new(Default::default(), true);
        for (scene, code) in [
            ("clear", 0),
            ("overcast", 3),
            ("rain", 63),
            ("storm", 95),
            ("snow", 73),
        ] {
            let mut forecast = Forecast::default();
            app.options.insert("_weather".into(), json!(scene));
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| forecast.show(ui, &app));
            });
            let now = forecast.demo_reading().unwrap();
            assert_eq!(now["current"]["weather_code"], code);
            assert_eq!(now["hourly"][0]["weather_code"], code);
            forecast.hour = 1;
            let next = forecast.demo_reading().unwrap();
            assert_eq!(next["current"]["weather_code"], 1);
            assert_eq!(next["hourly"][0]["weather_code"], code);
            assert!(forecast.pending.is_none() && forecast.data.is_none());
        }
    }

    #[test]
    fn selected_hour_changes_all_header_metrics() {
        let view = selected_demo(true, 3, false);
        assert_eq!(view["current"]["temperature"], 67.);
        assert_eq!(view["current"]["humidity_percent"], 68);
        assert_eq!(view["current"]["weather_code"], 0);
        let week = selected_demo(false, 0, true);
        assert_eq!(week["temperature_unit"], "°C");
        assert_eq!(week["week"], true);
    }
    #[test]
    fn demo_navigation_has_no_network_side_effects() {
        let ctx = egui::Context::default();
        let mut panel = Forecast::default();
        for (key, modifiers) in [
            (egui::Key::ArrowRight, egui::Modifiers::NONE),
            (egui::Key::K, egui::Modifiers::COMMAND),
        ] {
            let input = egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    modifiers,
                    pressed: true,
                    repeat: false,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui, true));
            });
        }
        assert_eq!(panel.hour, 1);
        assert!(panel.dismiss_menu());
        assert!(!panel.dismiss_menu());
        assert!(panel.searching.is_none() && panel.pending.is_none());
    }
    #[test]
    fn demo_city_edits_are_local() {
        let ctx = egui::Context::default();
        let mut panel = Forecast::default();
        for events in [vec![], vec![egui::Event::Text("toK".into())]] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui, true));
                },
            );
        }
        assert_eq!(panel.city, "toK");
        let data = local_city(&panel.city, true, 0, false).unwrap();
        assert_eq!(data["location"], "Tokyo · Demo");
        assert_eq!(measure(&data["current"]["temperature"], "°F"), "58°F");
        assert!(panel.searching.is_none() && panel.pending.is_none());
        assert!(local_city("unknown", true, 0, false).is_none());
        assert_eq!(
            local_city("", false, 0, false).unwrap(),
            selected_demo(false, 0, false)
        );
    }
    #[test]
    fn successful_failed_and_disconnected_jobs() {
        let mut panel = Forecast::default();
        for value in [Ok(demo(false)), Err("Offline".into())] {
            let (tx, rx) = mpsc::sync_channel(1);
            panel.pending = Some(rx);
            panel.poll();
            assert!(panel.pending.is_some());
            let success = value.is_ok();
            tx.send(value).unwrap();
            panel.poll();
            assert!(panel.data.is_some());
            assert_eq!(panel.error.is_some(), !success);
        }
        let (tx, rx) = mpsc::sync_channel(1);
        panel.pending = Some(rx);
        drop(tx);
        panel.poll();
        assert!(panel.error.unwrap().contains("stopped"));
    }
}

#[test]
fn night_labels_and_precipitation_match_the_weather_symbols() {
    for (code, expected) in [
        (0, "Clear"),
        (1, "Mostly Clear"),
        (2, "Partly Cloudy"),
        (57, "Freezing Rain"),
        (86, "Snow"),
        (96, "Thunderstorm"),
    ] {
        assert_eq!(
            description(&json!({"weather_code":code,"is_day":false})),
            expected
        );
    }
}
