//! Switchblade weather profile formats. Parsing and unit changes are offline.
use super::places::Place;
use serde_json::{Value, json};
use std::{fs, io, path::Path};

#[derive(Default)]
pub struct Preferences {
    pub city: String,
    pub imperial: Option<bool>,
    pub place: Option<Place>,
}
fn clean(text: &str) -> bool {
    text.chars().count() <= 128 && !text.chars().any(char::is_control)
}
pub fn preferences(raw: &str) -> Option<Preferences> {
    let mut lines = raw.lines();
    let city = lines.next()?.trim();
    if !clean(city) {
        return None;
    }
    let mut prefs = Preferences {
        city: city.to_owned(),
        ..Default::default()
    };
    for line in lines {
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["units", u @ ("C" | "F")] => prefs.imperial = Some(*u == "F"),
            ["coords", lat, lon, label @ ..] if label.len() <= 1 && !city.is_empty() => {
                let name = label
                    .first()
                    .copied()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(city);
                if !clean(name) {
                    return None;
                }
                prefs.place = Some(Place::new(
                    name,
                    "",
                    "",
                    "",
                    lat.parse().ok()?,
                    lon.parse().ok()?,
                )?);
            }
            [""] => (),
            _ => return None,
        }
    }
    Some(prefs)
}
fn number(s: &str, max: u64) -> Option<u64> {
    s.parse().ok().filter(|&n| n <= max)
}
fn tenths(s: &str) -> Option<f64> {
    s.parse::<i32>()
        .ok()
        .filter(|v| (-2000..=4000).contains(v))
        .map(|v| v as f64 / 10.)
}
fn flag(s: &str) -> Option<bool> {
    match s {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}
pub fn decode(raw: &str, expected: Option<&str>) -> Option<Value> {
    if raw.len() > 65536 {
        return None;
    }
    let mut now = None;
    let mut hourly = Vec::new();
    let mut daily = Vec::new();
    for (i, line) in raw.lines().enumerate() {
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["CITY", name]
                if i == 0 && clean(name) && expected.is_none_or(|city| city == *name) => {}
            [
                "NOW",
                name,
                temp,
                feels,
                code,
                day,
                humidity,
                wind,
                dir,
                units,
                fetched,
            ] if now.is_none() && clean(name) => {
                let imperial = flag(units)?;
                let ts = fetched.parse::<i64>().ok().filter(|ts| *ts > 0)?;
                let temp = tenths(temp).filter(|n| *n <= 200.)?;
                now = Some(
                    json!({"location":name,"source":"Open-Meteo","fetched_s":ts,"cached":true,
                    "temperature_unit":if imperial{"°F"}else{"°C"},"wind_unit":if imperial{"mph"}else{"km/h"},
                    "current":{"temperature":temp,"apparent_temperature":tenths(feels)?,
                    "weather_code":number(code,255)?,"humidity_percent":number(humidity,100)?,
                    "wind_speed":tenths(wind)?,"wind_direction":number(dir,360)?,"is_day":flag(day)?}}),
                );
            }
            ["HR", time, temp, code, rain, more @ ..] if hourly.len() < 168 && more.len() <= 8 => {
                chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").ok()?;
                hourly.push(
                    json!({"time":time,"temperature":tenths(temp)?,"weather_code":number(code,255)?,
                    "rain_percent":number(rain,100)?,"is_day":more.first().and_then(|v|flag(v)),
                    "apparent_temperature":more.get(1).and_then(|v|tenths(v)),
                    "humidity_percent":more.get(2).and_then(|v|number(v,100)),
                    "wind_speed":more.get(3).and_then(|v|tenths(v)),
                    "wind_direction":more.get(4).and_then(|v|number(v,360))}),
                );
            }
            ["DAY", date, max, min, code, rain] if daily.len() < 16 => {
                chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
                daily.push(json!({"date":date,"max":tenths(max)?,"min":tenths(min)?,"weather_code":number(code,255)?,"rain_percent":number(rain,100)?}));
            }
            [""] => (),
            _ => return None,
        }
    }
    let mut data = now?;
    if let Some(first) = hourly.first_mut() {
        data["current"]["time"] = first["time"].clone();
        for key in ["temperature", "is_day", "weather_code"] {
            first[key] = data["current"][key].clone();
        }
    }
    data["hourly"] = Value::Array(hourly);
    data["daily"] = Value::Array(daily);
    Some(data)
}
pub fn convert(data: &mut Value, imperial: bool) {
    if (data["temperature_unit"] == "°F") == imperial {
        return;
    }
    data["temperature_unit"] = json!(if imperial { "°F" } else { "°C" });
    data["wind_unit"] = json!(if imperial { "mph" } else { "km/h" });
    fn apply(row: &mut Value, imperial: bool) {
        for k in ["temperature", "apparent_temperature", "max", "min"] {
            if let Some(n) = row[k].as_f64() {
                row[k] = json!(if imperial {
                    n * 1.8 + 32.
                } else {
                    (n - 32.) / 1.8
                });
            }
        }
        if let Some(n) = row["wind_speed"].as_f64() {
            row["wind_speed"] = json!(if imperial { n / 1.609344 } else { n * 1.609344 });
        }
    }
    apply(&mut data["current"], imperial);
    for k in ["hourly", "daily"] {
        if let Some(rows) = data[k].as_array_mut() {
            for row in rows {
                apply(row, imperial);
            }
        }
    }
}
fn read(path: &Path) -> Option<String> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > 65536 {
        return None;
    }
    fs::read_to_string(path).ok()
}
pub fn load(home: &Path) -> (Preferences, Option<Value>) {
    let prefs = read(&home.join("config/weather.tsv"))
        .and_then(|raw| preferences(&raw))
        .unwrap_or_default();
    let data =
        read(&home.join("share/weather-cache.tsv")).and_then(|raw| decode(&raw, Some(&prefs.city)));
    (prefs, data)
}
pub fn save(home: &Path, city: &str, place: Option<&Place>, data: &Value) -> io::Result<()> {
    let invalid = io::ErrorKind::InvalidData;
    let f = data["temperature_unit"] == "°F";
    let mut prefs = format!("{city}\nunits\t{}\n", if f { "F" } else { "C" });
    if let Some(p) = place {
        prefs.push_str(&format!(
            "coords\t{:.4}\t{:.4}\t{}\n",
            p.lat, p.lon, p.label
        ));
    }
    preferences(&prefs).ok_or(invalid)?;
    let n = |v: &Value| v.as_u64().unwrap_or_default();
    let t = |v: &Value| (v.as_f64().unwrap_or_default() * 10.).round() as i64;
    let b = |v: &Value| u8::from(v.as_bool().unwrap_or(true));
    let c = &data["current"];
    let mut raw = format!(
        "CITY\t{city}\nNOW\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        data["location"]
            .as_str()
            .filter(|s| clean(s))
            .ok_or(invalid)?,
        t(&c["temperature"]),
        t(&c["apparent_temperature"]),
        n(&c["weather_code"]),
        b(&c["is_day"]),
        n(&c["humidity_percent"]),
        t(&c["wind_speed"]),
        n(&c["wind_direction"]),
        u8::from(f),
        data["fetched_s"]
    );
    for h in data["hourly"].as_array().ok_or(invalid)? {
        raw.push_str(&format!(
            "HR\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            h["time"].as_str().ok_or(invalid)?,
            t(&h["temperature"]),
            n(&h["weather_code"]),
            n(&h["rain_percent"]),
            b(&h["is_day"]),
            t(&h["apparent_temperature"]),
            n(&h["humidity_percent"]),
            t(&h["wind_speed"]),
            n(&h["wind_direction"])
        ));
    }
    for d in data["daily"].as_array().ok_or(invalid)? {
        raw.push_str(&format!(
            "DAY\t{}\t{}\t{}\t{}\t{}\n",
            d["date"].as_str().ok_or(invalid)?,
            t(&d["max"]),
            t(&d["min"]),
            n(&d["weather_code"]),
            n(&d["rain_percent"])
        ));
    }
    decode(&raw, Some(city)).ok_or(invalid)?;
    for dir in ["config", "share"] {
        crate::private_dir(&home.join(dir))?;
    }
    crate::save(&home.join("share/weather-cache.tsv"), &raw)?;
    crate::save(&home.join("config/weather.tsv"), &prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "CITY\tSample\nNOW\tSample\t742\t735\t0\t1\t48\t85\t180\t1\t1795608000\nHR\t2026-11-26T14:00\t730\t3\t5\nHR\t2026-11-26T15:00\t760\t1\t5\t1\t750\t45\t90\t180\nDAY\t2026-11-26\t780\t560\t0\t0\n";
    #[test]
    fn keyed_forecast_roundtrip_and_conversion() {
        let dir = std::env::temp_dir().join(format!("offline-weather-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let prefs =
            preferences("Sample\nunits\tF\ncoords\t1.2345\t2.3456\tSample, Region\n").unwrap();
        let mut data = decode(SAMPLE, Some("Sample")).unwrap();
        assert_eq!(data["hourly"][0]["temperature"], 74.2);
        assert_eq!(data["hourly"][1]["wind_speed"], 9.);
        convert(&mut data, false);
        assert_eq!(data["daily"][0]["min"].as_f64().unwrap().round(), 13.);
        convert(&mut data, true);
        save(&dir, &prefs.city, prefs.place.as_ref(), &data).unwrap();
        let (saved, reading) = load(&dir);
        assert_eq!(saved.place.unwrap().label, "Sample, Region");
        assert_eq!(saved.imperial, Some(true));
        assert_eq!(reading.unwrap()["current"]["temperature"], 74.2);
        assert!(decode(SAMPLE, Some("Elsewhere")).is_none());
        assert!(decode(&SAMPLE.replace("742", "5000"), None).is_none());
        assert!(preferences("City\ncoords\t92\t2").is_none());
        assert!(save(&dir, "bad\tcity", None, &data).is_err());
        assert_eq!(load(&dir).0.city, "Sample");
        fs::remove_dir_all(dir).unwrap();
    }
}
