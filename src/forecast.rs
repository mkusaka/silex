//! Weather stays offline until the user explicitly requests a forecast.
use eframe::egui::{self, Color32, RichText};
use serde_json::{Value, json};
use std::sync::mpsc::{self, Receiver, TryRecvError};
const ACCENT: Color32 = Color32::from_rgb(155, 220, 204);
const WARM: Color32 = Color32::from_rgb(255, 200, 115);
const COOL: Color32 = Color32::from_rgb(142, 194, 242);

#[derive(Default)]
pub struct Forecast {
    city: String,
    imperial: bool,
    pending: Option<Receiver<Result<Value, String>>>,
    data: Option<Value>,
    error: Option<String>,
}
fn condition(code: &Value) -> &'static str {
    match code.as_u64() {
        Some(0) => "Clear",
        Some(1) => "Mostly clear",
        Some(2) => "Partly cloudy",
        Some(3) => "Overcast",
        Some(45 | 48) => "Fog",
        Some(51 | 53 | 55) => "Drizzle",
        Some(56 | 57) => "Freezing drizzle",
        Some(61 | 63 | 65) => "Rain",
        Some(66 | 67) => "Freezing rain",
        Some(71 | 73 | 75 | 77) => "Snow",
        Some(80..=82) => "Showers",
        Some(85 | 86) => "Snow showers",
        Some(95 | 96 | 99) => "Thunderstorms",
        _ => "Unavailable",
    }
}
fn measure(v: &Value, suffix: &str) -> String {
    v.as_f64()
        .map_or_else(|| "—".into(), |n| format!("{n:.0}{suffix}"))
}
fn demo(imperial: bool) -> Value {
    let temp = |c: f64| if imperial { c * 1.8 + 32. } else { c };
    let hourly = (0..8)
        .map(|i| {
            json!({"time":format!("2026-12-29T{:02}:00",10+i),
            "temperature":temp([14.,15.,16.,17.,18.,18.,17.,16.][i]),
            "weather_code":([1,1,2,2,2,3,3,3][i]),"rain_percent":([0,0,5,5,10,15,20,20][i])})
        })
        .collect::<Vec<_>>();
    let daily = (0..5)
        .map(|i| {
            json!({"date":(["2026-12-29","2026-12-30","2026-12-31","2027-01-01","2027-01-02"][i]),
            "min":temp([9.,10.,8.,7.,9.][i]),"max":temp([18.,17.,14.,15.,17.][i]),
            "rain_percent":([20,35,80,15,5][i]),"weather_code":([2,3,61,1,0][i])})
        })
        .collect::<Vec<_>>();
    json!({
        "location":"San Francisco","temperature_unit":if imperial{"°F"}else{"°C"},
        "wind_unit":if imperial{"mph"}else{"km/h"},
        "current":{"time":"2026-12-29T10:15","temperature":temp(14.),"apparent_temperature":temp(13.),
        "weather_code":1,"humidity_percent":64,"wind_speed":if imperial{7.5}else{12.}},
        "hourly":hourly,"daily":daily
    })
}

impl Forecast {
    fn request(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() || self.city.trim().is_empty() {
            return;
        }
        let mut args = vec!["weather".into(), self.city.trim().to_owned()];
        if self.imperial {
            args.push("--fahrenheit".into())
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        self.error = None;
        self.data = None;
        match std::thread::Builder::new()
            .name("silex-weather".into())
            .spawn(move || {
                let data = silex::online::cli(&args).and_then(|s| {
                    serde_json::from_str(&s).map_err(|_| "Unexpected forecast response.".to_owned())
                });
                let _ = tx.send(data);
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.error = Some("Could not start the forecast worker.".into()),
        }
    }
    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        let response = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Forecast worker stopped. Try again.".into()),
            Ok(result) => result,
        };
        self.pending = None;
        match response {
            Ok(data) => {
                self.data = Some(data);
                self.error = None
            }
            Err(error) => {
                self.data = None;
                self.error = Some(error)
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, app: &silex::Launcher) {
        self.draw(ui, app.demo)
    }
    fn draw(&mut self, ui: &mut egui::Ui, is_demo: bool) {
        if !is_demo {
            self.poll()
        }
        let busy = !is_demo && self.pending.is_some();
        let mut fetch = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Weather");
            if is_demo {
                ui.colored_label(WARM, "Demo · offline sample");
            }
            ui.add_enabled_ui(!busy, |ui| {
                if !is_demo {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.city)
                            .hint_text("City name")
                            .char_limit(128)
                            .desired_width(185.),
                    );
                }
                ui.selectable_value(&mut self.imperial, false, "°C");
                ui.selectable_value(&mut self.imperial, true, "°F");
                if !is_demo {
                    fetch = ui
                        .add_enabled(
                            !self.city.trim().is_empty(),
                            egui::Button::new("Get forecast"),
                        )
                        .clicked();
                }
            });
        });
        if is_demo {
            render(ui, &demo(self.imperial));
            return;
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
        if let Some(data) = &self.data {
            render(ui, data);
        } else {
            ui.add_space(8.);
            ui.weak(
                "Get forecast sends this city to Open-Meteo. The first matching location is used.",
            );
        }
    }
}
fn render(ui: &mut egui::Ui, data: &Value) {
    let current = &data["current"];
    let unit = data["temperature_unit"].as_str().unwrap_or("°");
    let wind = data["wind_unit"].as_str().unwrap_or("");
    ui.add_space(6.);
    egui::ScrollArea::vertical()
        .id_salt("forecast-body")
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(29, 46, 63))
                .corner_radius(9)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(measure(&current["temperature"], unit))
                                .size(36.)
                                .strong()
                                .color(ACCENT),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(data["location"].as_str().unwrap_or("Forecast"))
                                    .strong()
                                    .size(17.),
                            );
                            ui.label(condition(&current["weather_code"]));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(current["time"].as_str().unwrap_or("").replace('T', "  "));
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!(
                            "Feels like {}",
                            measure(&current["apparent_temperature"], unit)
                        ));
                        ui.label(format!(
                            "Humidity {}",
                            measure(&current["humidity_percent"], "%")
                        ));
                        ui.label(format!(
                            "Wind {} {wind}",
                            measure(&current["wind_speed"], "")
                        ));
                    });
                });
            ui.add_space(10.);
            ui.label(RichText::new("Hourly").strong());
            egui::ScrollArea::horizontal()
                .id_salt("hour-strip")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for hour in data["hourly"].as_array().into_iter().flatten() {
                            let stamp = hour["time"]
                                .as_str()
                                .and_then(|s| s.split_once('T'))
                                .map_or("—", |p| p.1);
                            egui::Frame::new()
                                .fill(Color32::from_rgb(37, 42, 50))
                                .corner_radius(6)
                                .inner_margin(7)
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_width(57.);
                                        ui.weak(stamp);
                                        ui.label(
                                            RichText::new(measure(&hour["temperature"], unit))
                                                .size(18.)
                                                .strong(),
                                        )
                                        .on_hover_text(condition(&hour["weather_code"]));
                                        ui.colored_label(COOL, measure(&hour["rain_percent"], "%"));
                                    });
                                });
                        }
                    });
                });
            ui.add_space(10.);
            ui.label(RichText::new("Daily").strong());
            egui::Grid::new("forecast-days")
                .min_col_width(42.)
                .spacing([15., 5.])
                .striped(true)
                .show(ui, |ui| {
                    for title in ["Day", "Conditions", "Low", "High", "Rain"] {
                        ui.weak(title);
                    }
                    ui.end_row();
                    for day in data["daily"].as_array().into_iter().flatten() {
                        let date = day["date"].as_str().unwrap_or("");
                        let name = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                            .map_or_else(|_| date.to_owned(), |d| d.format("%a %e").to_string());
                        ui.label(name).on_hover_text(date);
                        ui.label(condition(&day["weather_code"]));
                        ui.colored_label(COOL, measure(&day["min"], unit));
                        ui.colored_label(WARM, measure(&day["max"], unit));
                        ui.monospace(measure(&day["rain_percent"], "%"));
                        ui.end_row();
                    }
                });
            if data.get("source").is_some() {
                ui.weak("Weather data from Open-Meteo · Local forecast times");
            }
        });
}
#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(demo(false)["hourly"].as_array().unwrap().len(), 8);
        assert_eq!(demo(true)["daily"].as_array().unwrap().len(), 5);
        assert_eq!(measure(&demo(true)["current"]["temperature"], "°F"), "57°F");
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
            assert_eq!(panel.data.is_some(), success);
            assert_eq!(panel.error.is_some(), !success);
        }
        let (tx, rx) = mpsc::sync_channel(1);
        panel.pending = Some(rx);
        drop(tx);
        panel.poll();
        assert!(panel.error.unwrap().contains("stopped"));
    }
}
