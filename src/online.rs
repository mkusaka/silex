//! Explicit lookups. Search only reads fresh local rate snapshots.
pub mod places;
pub mod quotes;
pub mod weather_cache;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
const GEO: &str = "https://geocoding-api.open-meteo.com/v1/search";
const WEATHER: &str = "https://api.open-meteo.com/v1/forecast";
const RATES: &str = "https://open.er-api.com/v6/latest/USD";
const MAX: u64 = 512 * 1024;
const TTL: i64 = 86400;
const FX_SOURCE: &str = "https://www.exchangerate-api.com/";
const WX_SOURCE: &str = "https://open-meteo.com/";

fn decode_http(data: &[u8]) -> Result<Value, String> {
    if data.len() as u64 > MAX + 4 {
        return Err("response exceeded size limit".into());
    }
    let body = data
        .strip_suffix(b"\n200")
        .ok_or("provider did not return HTTP 200")?;
    serde_json::from_slice(body).map_err(|_| "invalid provider response".into())
}
fn fetch(endpoint: &str) -> Result<Value, String> {
    let (base, _) = endpoint.split_once('?').unwrap_or((endpoint, ""));
    if !matches!(base, GEO | WEATHER | RATES) {
        return Err("unsupported provider".into());
    }
    request(endpoint)
}
fn request(endpoint: &str) -> Result<Value, String> {
    let mut command = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    let mut child = command
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--globoff",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "4",
            "--max-time",
            "10",
            "--max-filesize",
            "524288",
            "--user-agent",
            "Silex/0.1 (+https://github.com/mkusaka/silex)",
            "--write-out",
            "\n%{http_code}",
            "--url",
            endpoint,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "curl unavailable")?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("missing provider response")?
        .take(MAX + 5)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > MAX + 4 {
        let _ = child.kill();
        let _ = child.wait();
        return Err("provider response unreadable or too large".into());
    }
    if !child.wait().is_ok_and(|s| s.success()) {
        return Err("provider request failed or timed out".into());
    }
    decode_http(&bytes)
}

fn field(s: &Value) -> Option<&str> {
    s.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
}
fn location(data: &Value) -> Option<(String, f64, f64)> {
    let place = &data["results"][0];
    let name = field(&place["name"])?;
    let lat = place["latitude"].as_f64()?;
    let lon = place["longitude"].as_f64()?;
    if !(-90.0..=90.).contains(&lat) || !(-180.0..=180.).contains(&lon) {
        return None;
    }
    let region = field(&place["admin1"]).or_else(|| field(&place["country"]));
    let label = region
        .filter(|s| *s != name)
        .map_or_else(|| name.to_owned(), |s| format!("{name}, {s}"));
    Some((label, lat, lon))
}
fn weather_url(lat: f64, lon: f64, imperial: bool) -> String {
    let (temp, wind) = if imperial {
        ("fahrenheit", "mph")
    } else {
        ("celsius", "kmh")
    };
    format!(
        "{WEATHER}?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m,wind_direction_10m&hourly=temperature_2m,weather_code,precipitation_probability,is_day,apparent_temperature,relative_humidity_2m,wind_speed_10m,wind_direction_10m&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset&temperature_unit={temp}&wind_speed_unit={wind}&forecast_days=7&timezone=auto"
    )
}
fn forecast(data: &Value, name: &str, imperial: bool) -> Option<Value> {
    let current = &data["current"];
    let at = field(&current["time"])?;
    let time = chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%dT%H:%M").ok()?;
    let temp = current["temperature_2m"].as_f64()?;
    let code = current["weather_code"].as_u64()?;
    let hours = &data["hourly"];
    let hourly = hours["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let timestamp = field(t)?;
            let hour = chrono::NaiveDateTime::parse_from_str(timestamp, "%Y-%m-%dT%H:%M").ok()?;
            if hour < time - duration_minutes(time) {
                return None;
            }
            let temp = hours["temperature_2m"][i].as_f64()?;
            let code = hours["weather_code"][i].as_u64()?;
            Some(json!({
                "time": timestamp, "temperature": temp, "weather_code": code,
                "is_day": hours["is_day"][i].as_u64().map(|v| v!=0),
                "apparent_temperature":hours["apparent_temperature"][i].as_f64(),
                "humidity_percent":hours["relative_humidity_2m"][i].as_u64(),
                "wind_speed":hours["wind_speed_10m"][i].as_f64(),
                "wind_direction":hours["wind_direction_10m"][i].as_u64(),
                "rain_percent": hours["precipitation_probability"][i].as_u64()
            }))
        })
        .take(10)
        .collect::<Vec<_>>();
    let days = &data["daily"];
    let daily = days["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let stamp = field(t)?;
            let day = chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok()?;
            if day < time.date() {
                return None;
            }
            let max = days["temperature_2m_max"][i].as_f64()?;
            let min = days["temperature_2m_min"][i].as_f64()?;
            let code = days["weather_code"][i].as_u64()?;
            Some(json!({
                "date": stamp, "min": min, "max": max, "weather_code": code,
                "rain_percent": days["precipitation_probability_max"][i].as_u64(),
                "sunrise": field(&days["sunrise"][i]),
                "sunset": field(&days["sunset"][i])
            }))
        })
        .take(7)
        .collect::<Vec<_>>();
    if hourly.is_empty() || daily.is_empty() {
        return None;
    }
    Some(
        json!({"location":name,"source":WX_SOURCE,"temperature_unit":if imperial{"°F"}else{"°C"},"wind_unit":if imperial{"mph"}else{"km/h"},
        "current":{"time":at,"is_day":current["is_day"].as_u64().map(|v|v!=0),"temperature":temp,"weather_code":code,"apparent_temperature":current["apparent_temperature"].as_f64(),"humidity_percent":current["relative_humidity_2m"].as_u64(),"wind_speed":current["wind_speed_10m"].as_f64(),"wind_direction":current["wind_direction_10m"].as_u64()},
        "hourly":hourly,"daily":daily}),
    )
}
fn duration_minutes(t: chrono::NaiveDateTime) -> chrono::Duration {
    use chrono::Timelike;
    chrono::Duration::minutes(i64::from(t.minute()))
}
fn weather(
    city: &str,
    imperial: bool,
    get: impl Fn(&str) -> Result<Value, String>,
) -> Result<Value, String> {
    let city = city.trim();
    if city.is_empty() || city.len() > 128 || city.chars().any(char::is_control) {
        return Err("specify a city name".into());
    }
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("name", city);
    let encoded = params.finish().replace('+', "%20");
    let geodata = get(&format!("{GEO}?{encoded}&count=1&language=en&format=json"))?;
    let (label, lat, lon) = location(&geodata).ok_or("no matching city")?;
    let response = get(&weather_url(lat, lon, imperial))?;
    forecast(&response, &label, imperial).ok_or_else(|| "unavailable forecast".into())
}

fn fiat_refresh(now: i64, get: impl Fn(&str) -> Result<Value, String>) -> Result<Rates, String> {
    if let Ok(result) = get(RATES)
        && let Some(value) = Rates::from_json(&result, now)
    {
        return Ok(value);
    }
    let mut fallback = get("https://api.frankfurter.app/latest?from=USD")?;
    if fallback["base"] != "USD" || !fallback["rates"].is_object() {
        return Err("Invalid backup exchange-rate table".into());
    }
    let day = chrono::NaiveDate::parse_from_str(
        fallback["date"].as_str().unwrap_or_default(),
        "%Y-%m-%d",
    )
    .map_err(|_| "Invalid backup exchange-rate date")?;
    fallback["time_last_update_unix"] =
        json!(day.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp());
    fallback["rates"]["USD"] = json!(1.);
    fallback["result"] = json!("success");
    fallback["base_code"] = json!("USD");
    fallback["provider"] = json!("frankfurter");
    Rates::from_json(&fallback, now).ok_or_else(|| "Invalid backup exchange-rate response".into())
}
struct Rates {
    provider: &'static str,
    as_of: i64,
    values: BTreeMap<String, f64>,
}
fn code(s: &str) -> bool {
    s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase())
}
impl Rates {
    fn from_json(data: &Value, now: i64) -> Option<Self> {
        if data["result"] != "success" || data["base_code"] != "USD" {
            return None;
        }
        let as_of = data["time_last_update_unix"].as_i64()?;
        if as_of <= 0 || as_of > now.saturating_add(300) || now.saturating_sub(as_of) > 7 * TTL {
            return None;
        }
        let mut values = BTreeMap::new();
        for (key, rate) in data["rates"].as_object()? {
            if code(key)
                && let Some(rate) = rate.as_f64().filter(|x| (1e-12..=1e12).contains(x))
            {
                values.insert(key.clone(), rate);
            }
        }
        if values.len() < 2 || values.get("USD") != Some(&1.0) {
            return None;
        }
        Some(Self {
            as_of,
            values,
            provider: if data["provider"] == "switchblade" {
                "Imported Switchblade profile"
            } else if data["provider"] == "frankfurter" {
                "https://api.frankfurter.app/"
            } else {
                FX_SOURCE
            },
        })
    }
    fn date(&self) -> Option<String> {
        Some(
            chrono::DateTime::from_timestamp(self.as_of, 0)?
                .format("%Y-%m-%d")
                .to_string(),
        )
    }
    fn convert(&self, x: f64, from: &str, to: &str) -> Option<(String, String)> {
        let amount = x / *self.values.get(from)? * *self.values.get(to)?;
        if !amount.is_finite() {
            return None;
        }
        let title = crate::answers::money(amount, to);
        let plain = title
            .split_ascii_whitespace()
            .next()?
            .replace(['$', '€', '£', '¥', ','], "")
            .replace("Rp", "");
        let copy = if plain.contains('.') && !plain.contains('e') {
            plain.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            plain
        };
        Some((title, copy))
    }
    fn store(&self, home: &Path, now: i64) -> Result<(), String> {
        let directory = home.join("cache");
        crate::private_dir(&directory).map_err(|_| "unable to create rate cache")?;
        let record = json!({"provider":if self.provider==FX_SOURCE{"erapi"}else{"frankfurter"},"result":"success","base_code":"USD","time_last_update_unix":self.as_of,"fetched":now,"rates":self.values});
        crate::save(&directory.join("fiat.json"), &record.to_string())
            .map_err(|_| "unable to save rate cache".into())
    }
    fn load(home: &Path, now: i64) -> Option<Self> {
        let mut bytes = Vec::new();
        fs::File::open(home.join("cache/fiat.json"))
            .ok()?
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX {
            return None;
        }
        let record: Value = serde_json::from_slice(&bytes).ok()?;
        let age = now.checked_sub(record["fetched"].as_i64()?)?;
        if !(0..TTL).contains(&age) {
            return None;
        }
        Self::from_json(&record, now)
    }
}
fn ambiguous(s: &str) -> bool {
    matches!(
        s,
        "ALL"
            | "CUP"
            | "TOP"
            | "TRY"
            | "PEN"
            | "MAD"
            | "BAM"
            | "GEL"
            | "BOB"
            | "SOS"
            | "RON"
            | "ANG"
            | "MOP"
            | "STD"
            | "IMP"
            | "ERN"
            | "KID"
            | "MAN"
            | "GIP"
            | "BTN"
            | "YER"
            | "TON"
            | "BAR"
            | "BIT"
    )
}

// Resolve physical units and core fiat before considering additional codes in a live table.
fn money_pair(q: &str, preferred: &str, rates: Option<&Rates>) -> Option<(f64, String, String)> {
    let q = q.trim();
    if q.len() > 128 {
        return None;
    }
    let q = q.replace("->", " = ").replace(['→', '='], " = ");
    let (symbol, rest) = match q.chars().next()? {
        '$' => ("USD", &q[1..]),
        '€' => ("EUR", &q['€'.len_utf8()..]),
        '¥' => ("JPY", &q['¥'.len_utf8()..]),
        '£' => ("GBP", &q['£'.len_utf8()..]),
        _ => ("", q.as_str()),
    };
    let rest = rest.trim_start();
    let n = rest
        .bytes()
        .take_while(|b| b.is_ascii_digit() || b"+-.,".contains(b))
        .count();
    let x = crate::answers::number(&rest[..n])?;
    let mut words = rest[n..].split_ascii_whitespace();
    let raw = if symbol.is_empty() {
        words.next()?
    } else {
        symbol
    };
    if crate::answers::physical(raw) {
        return None;
    }
    let known = |s: &str| rates.is_some_and(|r| r.values.contains_key(s));
    let resolve = |word: &str, partial: bool| {
        let upper = word.to_ascii_uppercase();
        crate::answers::fiat(word, false)
            .or_else(|| quotes::ticker(word))
            .map(str::to_owned)
            .or_else(|| (code(&upper) && known(&upper)).then_some(upper))
            .or_else(|| {
                if partial {
                    crate::answers::fiat(word, true).map(str::to_owned)
                } else {
                    None
                }
            })
    };
    let from = resolve(raw, false)?;
    let strict = ambiguous(&from) && raw != from;
    let dst = match words.next().map(str::to_ascii_lowercase).as_deref() {
        None | Some("i" | "int" | "t" | "a" | "-") => None,
        Some("to" | "into" | "in" | "as" | "=") => words.next(),
        _ => return None,
    };
    if words.next().is_some() {
        return None;
    }
    let to = match dst {
        Some(word) => resolve(word, !strict)?,
        None if strict => return None,
        None if from != preferred
            && (known(preferred) || crate::answers::fiat(preferred, false).is_some()) =>
        {
            preferred.to_owned()
        }
        None if from == "USD" => "EUR".into(),
        None => "USD".into(),
    };
    Some((x, from, to))
}

pub(crate) fn preferred(app: &crate::Launcher) -> &str {
    app.options
        .get("default_currency")
        .and_then(Value::as_str)
        .filter(|s| code(s))
        .unwrap_or("USD")
}
pub fn cached_conversion(home: &Path, q: &str) -> Option<(&'static str, String, String, String)> {
    cached_for(home, q, "USD")
}
pub(crate) fn cached_for(
    home: &Path,
    q: &str,
    preferred: &str,
) -> Option<(&'static str, String, String, String)> {
    if q.len() > 128
        || !q
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit() || "+-.$€¥£".contains(c))
    {
        return None;
    }
    let rates = Rates::load(home, crate::now());
    let (x, from, to) = money_pair(q, preferred, rates.as_ref())?;
    if quotes::crypto(&from) || quotes::crypto(&to) {
        let (title, copy, at) = quotes::conversion(home, x, &from, &to, crate::now())?;
        return Some(("convert", title, format!("Crypto · {at}"), copy));
    }
    let rates = rates?;
    let (title, copy) = rates.convert(x, &from, &to)?;
    Some(("convert", title, format!("Rate · {}", rates.date()?), copy))
}

pub fn cli(args: &[String]) -> Result<String, String> {
    let home = std::env::var_os("SILEX_HOME")
        .or_else(|| std::env::var_os("SWITCHBLADE_HOME"))
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|p| PathBuf::from(p).join(".silex"))
        })
        .ok_or("missing home directory")?;
    let result = match args {
        [verb, city] if verb == "weather" => weather(city, false, fetch)?,
        [verb, city, flag] if verb == "weather" && flag == "--fahrenheit" => {
            weather(city, true, fetch)?
        }
        [verb, op] if verb == "rates" && op == "refresh" => {

            let now = crate::now();
            let rates = fiat_refresh(now,request)?;
            rates.store(&home, now)?;
            json!({"source":rates.provider,"as_of":rates.date(),"count":rates.values.len()})
        }
        [verb, op] if verb=="rates" && op=="crypto" => quotes::refresh_coins(&home)?,
        [verb,op,ticker] if verb=="rates" && op=="quote"=>{
            let s=quotes::symbol(&format!("${ticker}")).ok_or("Invalid symbol")?;
            quotes::refresh(&home,&s,0)?
        }
        [verb, op, n, from, to] if verb == "rates" && op == "convert" => {
            let x = crate::answers::number(n).ok_or("invalid amount")?;
            let a=from.to_ascii_uppercase();
            let b=to.to_ascii_uppercase();
            if quotes::crypto(&a)||quotes::crypto(&b){
                let (title,copy,date)=quotes::conversion(&home,x,&a,&b,crate::now()).ok_or("Refresh crypto and any non-USD fiat rates first")?;
                return Ok(json!({"title":title,"copy_text":copy,"as_of":date}).to_string());
            }
            let rates = Rates::load(&home, crate::now()).ok_or("use rates refresh first")?;
            let (title, copy) = rates
                .convert(x, &from.to_ascii_uppercase(), &to.to_ascii_uppercase())
                .ok_or("unknown currency or invalid amount")?;
            json!({"title":title,"copy_text":copy,"source":rates.provider,"as_of":rates.date()})
        }
        _ => return Err(
            "expected weather CITY [--fahrenheit], rates refresh, rates crypto, rates quote SYMBOL or rates convert AMOUNT FROM TO"
                .into(),
        ),
    };
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_requests() {
        assert!(fetch("https://example.test/").is_err());
        assert!(decode_http(b"{}\n302").is_err());
        assert!(decode_http(&vec![b' '; MAX as usize + 5]).is_err());
        assert_eq!(decode_http(b"{\"ok\":true}\n200").unwrap()["ok"], true);
    }
    #[test]
    fn fiat_fallback_and_bad_date() {
        let rates = fiat_refresh(1798502551, |u| {
            if u == RATES {
                Err("offline".into())
            } else {
                Ok(json!({"base":"USD","date":"2026-12-29","rates":{"EUR":0.85}}))
            }
        })
        .unwrap();
        assert_eq!(rates.provider, "https://api.frankfurter.app/");
        assert_eq!(rates.convert(10., "USD", "EUR").unwrap().0, "€8.50");
        assert!(
            fiat_refresh(1798502551, |_| Ok(
                json!({"base":"USD","date":"bad","rates":{"EUR":0.85}})
            ))
            .is_err()
        );
    }
    #[test]
    fn isolated_weather() {
        let result=weather("Austin & rain",true,|url|{
            if url.starts_with(GEO){
                assert!(url.contains("name=Austin%20%26%20rain&count=1"));
                return Ok(json!({"results":[{"name":"Austin","admin1":"Texas","latitude":30.2672,"longitude":-97.7431}]}))
            }
            assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=30.2672&longitude=-97.7431&"));
            assert!(url.contains("&temperature_unit=fahrenheit&"));
            Ok(json!({"current":{"time":"2026-12-20T14:15","temperature_2m":74.24,"weather_code":1},
                "hourly":{"time":["2026-12-20T13:00","2026-12-20T14:00","2026-12-20T15:00"],"temperature_2m":[70,74,76],"weather_code":[0,1,2]},
                "daily":{"time":["2026-12-20","2026-12-21"],"temperature_2m_max":[78,75],"temperature_2m_min":[56,54],"weather_code":[0,61]}}))
        }).unwrap();
        assert_eq!(result["location"], "Austin, Texas");
        assert_eq!(result["hourly"][0]["temperature"], 74.);
        assert_eq!(result["daily"][1]["weather_code"], 61);
        assert!(
            location(&json!({"results":[{"name":"invalid","latitude":130.0,"longitude":0}]}))
                .is_none()
        )
    }
    #[test]
    fn public_rate_sample_and_expiry() {
        // ExchangeRate-API USD response, 2026-12-29. Only four rates are needed.
        let now = 1798502551;
        let mut record = json!({"result":"success","base_code":"USD","time_last_update_unix":now,"rates":{"USD":1,"EUR":0.936437,"JPY":162.57374,"GBP":0.782833}});
        let rates = Rates::from_json(&record, now).unwrap();
        assert_eq!(rates.convert(100., "USD", "EUR").unwrap().1, "93.64");
        assert_eq!(rates.convert(100., "USD", "JPY").unwrap().0, "¥16,257");
        assert_eq!(rates.date().unwrap(), "2026-12-29");
        let root = std::env::temp_dir().join(format!("silex-rates-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        rates.store(&root, now).unwrap();
        assert!(Rates::load(&root, now + TTL - 1).is_some());
        assert!(Rates::load(&root, now + TTL).is_none());
        assert!(Rates::load(&root, now - 1).is_none());
        fs::remove_dir_all(&root).unwrap();
        record["base_code"] = json!("EUR");
        assert!(Rates::from_json(&record, now).is_none());
        assert_eq!(
            money_pair("$100 to eur", "USD", None),
            Some((100., "USD".into(), "EUR".into()))
        );
        assert_eq!(money_pair("1 km to mi", "USD", None), None);
    }
}

#[test]
fn currency_defaults_and_cache_only_codes() {
    let mut rates = Rates {
        as_of: 1,
        values: BTreeMap::new(),
        provider: FX_SOURCE,
    };
    for c in ["TRY", "ALL", "CUP", "DZD", "USD", "JPY", "EUR"] {
        rates.values.insert(c.into(), 1.);
    }
    let resolve = |s: &str| money_pair(s, "JPY", Some(&rates)).map(|(_, a, b)| format!("{a}/{b}"));
    for (query, expected) in [
        ("10 eur", "EUR/JPY"),
        ("$10", "USD/JPY"),
        ("1JPY", "JPY/USD"),
        ("100 DZD into", "DZD/JPY"),
        ("10 eur to dol", "EUR/USD"),
        ("10 eur->DZD", "EUR/DZD"),
        ("10 ALL", "ALL/JPY"),
        ("10 try in usd", "TRY/USD"),
        ("1 bitcoin", "BTC/JPY"),
        ("1USD→bitcoin", "USD/BTC"),
    ] {
        assert_eq!(resolve(query).as_deref(), Some(expected), "{query}");
    }
    for q in [
        "100 all",
        "10 try to u",
        "10 CUP",
        "5 cups",
        "1 km",
        "1 kg to USD",
        "1 usd to gbp extra",
        "10 usd in xyz",
    ] {
        assert_eq!(resolve(q), None, "{q}");
    }
    let mut app = crate::Launcher::new(Default::default(), true);
    app.options.insert("default_currency".into(), json!("JPY"));
    assert_eq!(app.answer("$10"), app.answer("10 usd to jpy"));
    assert_eq!(app.answer("10 yen"), app.answer("10 yen to usd"));
    assert_eq!(
        app.answer("1 usd to eur"),
        crate::answers::row("1 usd to eur")
    );
    app.options.insert("default_currency".into(), json!("DZD"));
    assert_eq!(app.answer("$10"), crate::answers::row("$10"));
}
