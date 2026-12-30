//! Explicit crypto and equity lookups. The four chart fixtures are from the
//! Switchblade v0.1.3 demo in widgets/stocks.blood (MIT).
use super::*;
use crate::{Action, Launcher, Row};
const COINS: [(&str, &str, &str, f64); 14] = [
    ("BTC", "Bitcoin", "bitcoin", 98425.),
    ("ETH", "Ethereum", "ethereum", 3640.),
    ("SOL", "Solana", "solana", 215.),
    ("XRP", "XRP", "ripple", 2.38),
    ("BNB", "BNB", "binancecoin", 705.),
    ("ADA", "Cardano", "cardano", 1.08),
    ("DOGE", "Dogecoin", "dogecoin", 0.41),
    ("AVAX", "Avalanche", "avalanche-2", 48.5),
    ("DOT", "Polkadot", "polkadot", 8.90),
    ("LINK", "Chainlink", "chainlink", 24.20),
    ("LTC", "Litecoin", "litecoin", 118.),
    ("BCH", "Bitcoin Cash", "bitcoin-cash", 540.),
    ("USDC", "USD Coin", "usd-coin", 1.),
    ("USDT", "Tether", "tether", 1.),
];
const INTERVALS: [(&str, &str); 6] = [
    ("1d", "5m"),
    ("5d", "30m"),
    ("1mo", "1d"),
    ("3mo", "1d"),
    ("1y", "1wk"),
    ("5y", "1mo"),
];
const COINBASE: &str = "https://api.coinbase.com/v2/exchange-rates?currency=USD";
pub fn symbol(q: &str) -> Option<String> {
    let s = q.trim().strip_prefix('$')?;
    let b = s.as_bytes();
    if !(1..=12).contains(&s.len())
        || !(b[0].is_ascii_alphabetic() || b[0] == b'^' && b.len() > 1)
        || !b.last()?.is_ascii_alphanumeric()
        || !b
            .iter()
            .skip(1)
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
        || b.windows(2)
            .any(|v| !v[0].is_ascii_alphanumeric() && !v[1].is_ascii_alphanumeric())
    {
        return None;
    }
    Some(s.to_ascii_uppercase())
}
pub(super) fn ticker(word: &str) -> Option<&'static str> {
    COINS
        .iter()
        .find(|c| word.eq_ignore_ascii_case(c.0) || word.eq_ignore_ascii_case(c.1))
        .map(|c| c.0)
}
/// Local label for a normalized quote symbol. No cache or network lookup.
pub fn crypto_name(s: &str) -> Option<&'static str> {
    COINS.iter().find(|coin| coin.0 == s).map(|coin| coin.1)
}
pub fn crypto(s: &str) -> bool {
    crypto_name(s).is_some()
}
fn price(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|x| (1e-12..=1e12).contains(x))
}
fn load(home: &Path, file: &str) -> Option<Value> {
    let mut bytes = Vec::new();
    let path = home.join("cache").join(file);
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    fs::File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}
fn store(home: &Path, file: &str, data: &Value) -> Result<(), String> {
    let dir = home.join("cache");
    crate::private_dir(&dir)
        .and_then(|_| crate::save(&dir.join(file), &data.to_string()))
        .map_err(|_| "Could not save prices".into())
}
fn coins(
    home: &Path,
    now: i64,
    get: &impl Fn(&str) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut all = load(home, "crypto.json")
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    for primary in [true, false] {
        let url = if primary {
            COINBASE.to_owned()
        } else {
            let ids = COINS.map(|c| c.2).join(",");
            format!("https://api.coingecko.com/api/v3/simple/price?ids={ids}&vs_currencies=usd")
        };
        let Ok(response) = get(&url) else { continue };
        let mut count = 0;
        for (code, _, id, _) in COINS {
            let value = if primary {
                if response["data"]["currency"] != "USD" {
                    break;
                }
                price(&response["data"]["rates"][code]).map(f64::recip)
            } else {
                price(&response[id]["usd"])
            };
            if let Some(value) = value {
                all[code] = json!({"price":value,"fetched":now});
                count += 1;
            }
        }
        if count > 0 {
            store(home, "crypto.json", &all)?;
            return Ok(all);
        }
    }
    Err("No usable cryptocurrency prices".into())
}
pub fn refresh_coins(home: &Path) -> Result<Value, String> {
    coins(home, crate::now(), &request)
}
fn stock(data: &Value, s: &str, range: usize, now: i64) -> Option<Value> {
    let result = &data["chart"]["result"][0];
    let m = &result["meta"];
    if field(&m["symbol"])? != s {
        return None;
    }
    let currency = field(&m["currency"])?;
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut points = result["indicators"]["quote"][0]["close"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(price)
        .collect::<Vec<_>>();
    if points.len() > 48 {
        points = (0..48)
            .map(|i| points[i * (points.len() - 1) / 47])
            .collect();
    }
    let last = price(&m["regularMarketPrice"]).or_else(|| points.last().copied())?;
    let previous = if range == 0 {
        price(&m["chartPreviousClose"]).or_else(|| price(&m["previousClose"]))
    } else {
        points.first().copied()
    };
    Some(
        json!({"symbol":s,"currency":currency,"fetched":now,"range":range,
        "name":field(&m["longName"]).or_else(||field(&m["shortName"])).unwrap_or(s),
        "exchange":field(&m["fullExchangeName"]).or_else(||field(&m["exchangeName"])).unwrap_or(""),
        "price":last,"previous":previous,"points":points,"low":price(&m["regularMarketDayLow"]),
        "high":price(&m["regularMarketDayHigh"]),"year_low":price(&m["fiftyTwoWeekLow"]),
        "year_high":price(&m["fiftyTwoWeekHigh"]),"volume":m["regularMarketVolume"].as_u64()}),
    )
}
fn fetch_stock(
    s: &str,
    range: usize,
    get: &impl Fn(&str) -> Result<Value, String>,
) -> Result<Value, String> {
    let (period, step) = INTERVALS.get(range).ok_or("Unknown range")?;
    if symbol(&format!("${s}")).as_deref() != Some(s) {
        return Err("Invalid symbol".into());
    }
    let encoded = s.replace('^', "%5E");
    for host in ["query1", "query2"] {
        let url = format!(
            "https://{host}.finance.yahoo.com/v8/finance/chart/{encoded}?range={period}&interval={step}"
        );
        if let Ok(data) = get(&url)
            && let Some(value) = stock(&data, s, range, crate::now())
        {
            return Ok(value);
        }
    }
    Err("Quote unavailable".into())
}
pub fn refresh(home: &Path, s: &str, range: usize) -> Result<Value, String> {
    if crypto(s) {
        let data = refresh_coins(home)?;
        if data[s]["price"].is_null() {
            return Err("Price unavailable".into());
        }
        return Ok(coin_view(s, &data[s], false));
    }
    let data = fetch_stock(s, range, &request)?;
    if range == 0 {
        store(home, "stock.json", &data)?;
    }
    Ok(data)
}
fn coin_view(s: &str, data: &Value, loading: bool) -> Value {
    let name = COINS.iter().find(|c| c.0 == s).map_or(s, |c| c.1);
    let mut note = name.to_owned();
    let mut copy = String::new();
    let title = if let Some(usd) = price(&data["price"]) {
        let fetched = data["fetched"].as_i64().unwrap_or_default();
        let age = crate::now().saturating_sub(fetched);
        if fetched > 0
            && age >= 0
            && let Some(d) = chrono::DateTime::from_timestamp(fetched, 0)
        {
            let status = if age >= 300 { "Stale" } else { "Fetched" };
            note.push_str(&format!(" · {status} · {}", d.format("%Y-%m-%d %H:%M UTC")));
        } else {
            note.push_str(" · Cached · Time unknown");
        }
        let precise = usd < 100. && (usd * 100. - (usd * 100.).round()).abs() > 1e-9;
        let n = if precise { 10 } else { 2 };
        copy = format!("{usd:.n$}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned();
        if copy == "0" {
            copy = format!("{usd:e}");
        }
        if precise {
            format!("${copy} USD")
        } else {
            format!("{} USD", crate::answers::money(usd, "USD"))
        }
    } else if loading {
        "Fetching USD price".into()
    } else {
        "USD price unavailable".into()
    };
    json!({"symbol":s,"title":title,"copy":copy,"note":note,"price":data["price"]})
}
pub fn view(app: &Launcher, s: &str, range: usize) -> Value {
    let card = app
        .options
        .get("_card")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if crypto(s) {
        let data = if !app.demo {
            load(&app.home, "crypto.json").unwrap_or_default()[s].clone()
        } else if matches!(card, "quote-loading" | "quote-unavailable") {
            Value::Null
        } else {
            let usd = if card == "quote-mixed" && s == "BTC" {
                98425.37
            } else {
                COINS.iter().find(|c| c.0 == s).unwrap().3
            };
            json!({"price":usd,"fetched":if card=="quote-mixed"{crate::now()}else{1796990400}})
        };
        return coin_view(s, &data, app.demo && card == "quote-loading");
    }
    if app.demo {
        let mut demo: Value = serde_json::from_str(include_str!("quotes.json")).unwrap();
        let mut data = demo[s].take();
        if !data.is_null() && range < 6 {
            let sample = data["ranges"][range].take();
            data["points"] = sample["points"].clone();
            data["previous"] = sample["previous"].clone();
        }
        return data;
    }
    if range == 0
        && let Some(value) = load(&app.home, "stock.json")
        && value["symbol"] == s
        && price(&value["price"]).is_some()
    {
        return value;
    }
    Value::Null
}
/// Compact price for the widget strip. Never calls a provider.
pub fn cached(home: &Path, s: &str) -> Option<String> {
    let (reading, ttl) = if crypto(s) {
        (load(home, "crypto.json")?[s].clone(), 300)
    } else {
        let data = load(home, "stock.json")?;
        if data["symbol"] != s {
            return None;
        }
        (data, 60)
    };
    price(&reading["price"])?;
    let age = crate::now().saturating_sub(reading["fetched"].as_i64()?);
    let status = if !(0..ttl).contains(&age) {
        "Stale".into()
    } else if age < 60 {
        "Just now".into()
    } else {
        format!("{}m ago", age / 60)
    };
    let title = if crypto(s) {
        coin_view(s, &reading, false)["title"].as_str()?.to_owned()
    } else {
        let currency = field(&reading["currency"])?;
        format!("{} {currency}", format_price(&reading["price"], currency))
    };
    Some(format!("{title} · {status}"))
}
pub fn format_price(v: &Value, currency: &str) -> String {
    let Some(p) = price(v) else {
        return "—".into();
    };
    format_amount(p, currency)
}

// Delta magnitudes can be zero even when both prices are positive.
fn format_amount(p: f64, currency: &str) -> String {
    let digits = crate::answers::money(p, "USD");
    let prefix = match currency {
        "" | "CAD" | "AUD" | "USD" | "HKD" => "$",
        "EUR" => "€",
        "GBP" | "GBp" => "£",
        "CNY" | "JPY" => "¥",
        _ => return format!("{currency} {}", &digits[1..]),
    };
    format!("{prefix}{}", &digits[1..])
}

/// Change between two positive market prices, using the displayed cent values.
pub fn format_delta(current: f64, previous: f64, currency: &str) -> String {
    let base = (previous * 100.).round();
    let delta = (current * 100.).round() - base;
    let (arrow, sign) = if delta > 0. {
        ("▲ ", "+")
    } else if delta < 0. {
        ("▼ ", "-")
    } else {
        ("", "")
    };
    let percent = if base > 0. {
        (delta.abs() / base * 10000.).round() / 100.
    } else {
        0.
    };
    let amount = format_amount(delta.abs() / 100., currency);
    format!("{arrow}{sign}{amount} ({sign}{percent:.2}%)")
}

#[test]
fn change_labels_include_currency_and_show_no_arrow_for_a_flat_day() {
    assert_eq!(format_delta(262.47, 258.35, "USD"), "▲ +$4.12 (+1.59%)");
    assert_eq!(format_delta(141.82, 144.10, "USD"), "▼ -$2.28 (-1.58%)");
    assert_eq!(format_delta(100., 100., "USD"), "$0.00 (0.00%)");
    assert_eq!(format_delta(100.001, 100., "EUR"), "€0.00 (0.00%)");
    assert_eq!(format_delta(100.01, 100., "CHF"), "▲ +CHF 0.01 (+0.01%)");
}
fn conversion_row(app: &Launcher, q: &str) -> Option<Row> {
    if q.len() > 128 {
        return None;
    }
    let coin = |word: &str| {
        COINS.iter().find(|(ticker, name, _, _)| {
            word.eq_ignore_ascii_case(ticker) || word.eq_ignore_ascii_case(name)
        })
    };
    let (amount, from, to) = money_pair(q, preferred(app), None)?;
    let c = coin(&from).or_else(|| coin(&to))?;
    let price = (!app.demo)
        .then(|| conversion(&app.home, amount, &from, &to, crate::now()))
        .flatten();
    let (title, copy, detail) = match price {
        Some((title, copy, at)) => (title, copy, format!("Crypto · {at}")),
        None => ("USD price unavailable".into(), String::new(), c.1.into()),
    };
    Some(Row {
        kind: "convert",
        key: format!("crypto:{}", c.0),
        title,
        detail,
        action: Action::Copy(copy),
    })
}
#[test]
fn unavailable_conversion_has_no_clipboard_value() {
    let app = Launcher::new(Default::default(), true);
    for q in [
        "0.5 BTC to USD",
        "10 USD to BTC",
        "1 bitcoin to eur",
        "1 BTC to ETH",
        "0.5 BTC",
    ] {
        let row = conversion_row(&app, q).unwrap();
        assert_eq!(row.key, "crypto:BTC");
        assert_eq!(row.title, "USD price unavailable");
        assert_eq!(row.detail, "Bitcoin");
        assert_eq!(row.wire()["copy_text"], "");
    }
    assert!(conversion_row(&app, "BTC to EUR").is_none());
    assert!(conversion_row(&app, "5 ft in cm").is_none());
}
pub fn rows(app: &Launcher, q: &str) -> Option<Vec<Row>> {
    let Some(s) = symbol(q) else {
        return conversion_row(app, q).map(|row| vec![row]);
    };
    let data = view(app, &s, 0);
    let text = |k: &str| data[k].as_str().unwrap_or("").to_owned();
    let mut rows = Vec::new();
    if crypto(&s) {
        rows.push(Row {
            kind: "convert",
            title: text("title"),
            detail: text("note"),
            key: format!("crypto:{s}"),
            action: Action::Copy(text("copy")),
        });
        if app.demo && s == "BTC" && app.options.get("_card").is_some_and(|v| v == "quote-mixed") {
            rows.push(Row {
                kind: "clipboard",
                title: "$BTC watchlist".into(),
                detail: "Clipboard · 2m ago".into(),
                key: "clipboard:watchlist".into(),
                action: Action::Copy("$BTC watchlist".into()),
            });
        }
    } else {
        let title = if data.is_null() {
            "Quote unavailable".into()
        } else {
            format_price(&data["price"], &text("currency"))
        };
        rows.push(Row {
            kind: "stock",
            title: title.clone(),
            detail: if data.is_null() {
                s.clone()
            } else {
                text("name")
            },
            key: format!("stock:{s}"),
            action: Action::Copy(if data.is_null() { s } else { title }),
        });
    }
    Some(rows)
}

pub(super) fn conversion(
    home: &Path,
    x: f64,
    from: &str,
    to: &str,
    now: i64,
) -> Option<(String, String, String)> {
    let fiat = Rates::load(home, now);
    let cache = load(home, "crypto.json")?;
    let rate = |s: &str| -> Option<f64> {
        if crypto(s) {
            let ts = cache[s]["fetched"].as_i64()?;
            if !(0..300).contains(&now.checked_sub(ts)?) {
                return None;
            }
            price(&cache[s]["price"])
        } else if s == "USD" {
            Some(1.)
        } else {
            Some(fiat.as_ref()?.values.get(s)?.recip())
        }
    };
    let n = x * rate(from)? / rate(to)?;
    if !n.is_finite() {
        return None;
    }
    let (title, copy) = if crypto(to) {
        let mut copy = format!("{n:.10}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
        if n != 0. && copy.parse::<f64>().ok()? == 0. {
            copy = format!("{n:e}");
        }
        (format!("{copy} {to}"), copy)
    } else {
        let title = crate::answers::money(n, to);
        let copy = title
            .split_whitespace()
            .next()?
            .replace(['$', '€', '¥', '£', ','], "")
            .replace("Rp", "");
        let copy = if copy.contains('.') && !copy.contains('e') {
            copy.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            copy
        };
        (title, copy)
    };
    let ts = [from, to]
        .into_iter()
        .filter_map(|s| cache[s]["fetched"].as_i64())
        .min()?;
    Some((
        title,
        copy,
        chrono::DateTime::from_timestamp(ts, 0)?
            .format("%Y-%m-%d %H:%M UTC")
            .to_string(),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_symbols_and_demo_fixtures() {
        for bad in [
            "$",
            "$1",
            "$^",
            "$ABC/DEF",
            "$A..",
            "$A;B",
            "$$BTC",
            "$A B",
            "$0123456789012",
        ] {
            assert!(symbol(bad).is_none());
        }
        assert_eq!(symbol(" $brk.b ").as_deref(), Some("BRK.B"));
        assert_eq!(symbol("$^gspc").as_deref(), Some("^GSPC"));
        let mut app = Launcher::new(PathBuf::new(), true);
        for code in ["AMZN", "NVDA", "AAPL", "BTC-USD"] {
            for r in 0..6 {
                let data = view(&app, code, r);
                assert!(data["points"].as_array().unwrap().len() > 2);
            }
        }
        assert_eq!(rows(&app, "$amzn").unwrap()[0].title, "$262.47");
        app.options.insert("_card".into(), json!("quote-mixed"));
        let result = rows(&app, "$BTC").unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "$98,425.37 USD");
        for (card, text) in [
            ("quote-loading", "Fetching USD price"),
            ("quote-unavailable", "USD price unavailable"),
        ] {
            app.options.insert("_card".into(), json!(card));
            assert_eq!(rows(&app, "$ETH").unwrap()[0].title, text);
        }
    }
    #[test]
    fn fallback_prices_isolated_timestamps_and_expiry() {
        let home = std::env::temp_dir().join(format!("silex-demo-coins-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let now = 1798502551;
        let first = coins(&home, now, &|url| {
            assert_eq!(url, COINBASE);
            Ok(json!({"data":{"currency":"USD","rates":{"BTC":"0.00001","ETH":"0.00025"}}}))
        })
        .unwrap();
        assert_eq!(first["ETH"]["price"], 4000.);
        let second = coins(&home, now + 25, &|url| {
            if url == COINBASE {
                Err("unavailable".into())
            } else {
                assert!(url.starts_with("https://api.coingecko.com/"));
                Ok(json!({"ethereum":{"usd":4100.},"tether":{"usd":0.99968}}))
            }
        })
        .unwrap();
        assert_eq!(second["BTC"]["fetched"], now);
        assert_eq!(second["ETH"]["fetched"], now + 25);
        assert!(cached(&home, "ETH").unwrap().contains("$4,100.00 USD"));
        assert_eq!(coin_view("USDT", &second["USDT"], false)["copy"], "0.99968");
        assert_eq!(
            conversion(&home, 1., "USD", "BTC", now + 299).unwrap().1,
            "0.00001"
        );
        assert!(conversion(&home, 1., "USD", "BTC", now + 300).is_none());
        assert!(coins(&home, now + 100, &|_| Ok(json!({}))).is_err());
        assert_eq!(
            conversion(&home, 2., "ETH", "USD", now + 300).unwrap().0,
            "$8,200.00"
        );
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn chart_fallback_bounds_and_wrong_ticker() {
        let demo = json!({"chart":{"result":[{"meta":{"symbol":"TEST","currency":"USD","regularMarketPrice":74,"chartPreviousClose":72},"indicators":{"quote":[{"close":(1..100).collect::<Vec<_>>()}]}}]}});
        let value = fetch_stock("TEST", 0, &|url| {
            assert!(url.ends_with("/TEST?range=1d&interval=5m"));
            if url.contains("query1") {
                Err("offline".into())
            } else {
                Ok(demo.clone())
            }
        })
        .unwrap();
        assert_eq!(value["points"].as_array().unwrap().len(), 48);
        assert_eq!(value["points"][47], 99.);
        assert!(stock(&demo, "OTHER", 0, 42).is_none());
        assert!(fetch_stock("BAD/ID", 0, &|_| unreachable!()).is_err());
    }
}
