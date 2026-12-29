//! The ordered widget slots use the Switchblade v1 profile format.
use std::path::Path;

pub const KINDS: [&str; 7] = [
    "schedule",
    "weather",
    "clipboard",
    "opencode",
    "timer",
    "now_playing",
    "price",
];
const HEADER: &str = "SWITCHBLADE_WIDGETS_V1";
fn canonical(input: &str) -> Option<&'static str> {
    Some(match input.trim().to_ascii_lowercase().as_str() {
        "calendar" | "schedule" => "schedule",
        "weather" => "weather",
        "clip" | "clipboard" => "clipboard",
        "opencode" | "chat" | "ask" => "opencode",
        "timer" | "timers" | "countdown" | "pomodoro" => "timer",
        "media" | "music" | "now_playing" | "nowplaying" => "now_playing",
        "price" => "price",
        _ => return None,
    })
}
pub fn symbol(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let s = trimmed
        .strip_prefix('$')
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    if s.len() > 12
        || !s.ends_with(|c: char| c.is_ascii_alphanumeric())
        || !s.bytes().any(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let mut previous = false;
    for (i, c) in s.bytes().enumerate() {
        if !(c.is_ascii_alphanumeric()
            || (i == 0 && c == b'^')
            || (previous && b".-=".contains(&c)))
        {
            return None;
        }
        previous = c.is_ascii_alphanumeric();
    }
    Some(s)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub slots: Vec<(&'static str, bool)>,
    pub price: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            slots: KINDS
                .into_iter()
                .map(|k| (k, matches!(k, "schedule" | "timer" | "now_playing")))
                .collect(),
            price: "AAPL".into(),
        }
    }
}
impl Config {
    fn ordered(entries: impl IntoIterator<Item = (&'static str, bool)>, price: String) -> Self {
        let mut slots = vec![];
        for (kind, enabled) in entries {
            if !slots.iter().any(|&(k, _)| k == kind) {
                slots.push((kind, enabled));
            }
        }
        if slots.is_empty() {
            return Self::default();
        }
        for kind in KINDS {
            if !slots.iter().any(|&(k, _)| k == kind) {
                slots.push((kind, false));
            }
        }
        Self { slots, price }
    }
    pub fn slugs(list: &str) -> Self {
        let mut price = "AAPL".into();
        let mut entries = Vec::new();
        for slug in list.split(',').map(str::trim) {
            if let Some(raw) = slug.strip_prefix("price:") {
                if let Some(s) = symbol(raw) {
                    price = s;
                    entries.push(("price", true));
                }
            } else if let Some(kind) = canonical(slug) {
                entries.push((kind, true));
            }
        }
        Self::ordered(entries, price)
    }
    pub fn decode(raw: &str) -> Option<Self> {
        if raw.len() > 16384 {
            return None;
        }
        let mut lines = raw.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut price = "AAPL".to_string();
        let mut entries = vec![];
        for line in lines.filter(|s| !s.trim().is_empty()) {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                ["PRICE", s] => price = symbol(s)?,
                ["SLOT", k, on @ ("1" | "0")] => entries.push((canonical(k)?, *on == "1")),
                _ => return None,
            }
        }
        Some(Self::ordered(entries, price))
    }
    pub fn encode(&self) -> String {
        let mut s = format!("{HEADER}\nPRICE\t{}\n", self.price);
        for &(kind, on) in &self.slots {
            s.push_str(&format!("SLOT\t{kind}\t{}\n", u8::from(on)));
        }
        s
    }
    pub fn load(home: &Path) -> Option<Self> {
        let path = home.join("config/widgets.tsv");
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 16384 {
            return None;
        }
        Self::decode(&std::fs::read_to_string(path).ok()?)
    }
    pub fn save(&self, home: &Path) -> std::io::Result<()> {
        let config = home.join("config");
        crate::private_dir(&config)?;
        crate::save(&config.join("widgets.tsv"), &self.encode())
    }
}
#[test]
fn old_slots_and_ordered_proofs_round_trip() {
    let old =
        Config::decode("SWITCHBLADE_WIDGETS_V1\nSLOT\tweather\t1\nSLOT\tschedule\t0\n").unwrap();
    assert_eq!(old.slots.len(), 7);
    assert_eq!(old.slots[0], ("weather", true));
    assert!(old.slots[1..].iter().all(|s| !s.1));
    let mut cfg = Config::slugs("Weather,price:eth,calendar,weather,timers,clip,music,ask");
    assert_eq!(cfg.price, "ETH");
    assert_eq!(
        &cfg.slots[..3],
        &[("weather", true), ("price", true), ("schedule", true)]
    );
    cfg.slots.swap(0, 1);
    cfg.slots[0].1 = false;
    assert_eq!(Config::decode(&cfg.encode()).unwrap(), cfg);
    assert_eq!(Config::slugs("unknown"), Config::default());
}
#[test]
fn invalid_quotes_never_become_profile_fields() {
    for invalid in [
        "",
        "$",
        "$12",
        "AA PL",
        "A..B",
        "A/",
        "ABC-",
        "ABC\tUSD",
        "ABCDEFGHIJKLM",
    ] {
        assert!(symbol(invalid).is_none());
    }
    assert_eq!(symbol("  brk-b ").as_deref(), Some("BRK-B"));
    assert_eq!(symbol("$btc").as_deref(), Some("BTC"));
    assert!(Config::decode("SWITCHBLADE_WIDGETS_V1\nPRICE\tbad\trow").is_none());
}

/// Decode a quote in integer minor units. The UI always labels local cached values.
pub fn quote(raw: &str) -> Option<(&str, &str, i64, i64)> {
    let fields = raw.trim().split('\t').collect::<Vec<_>>();
    let ["PRICE1", ticker, currency, cents, time] = fields.as_slice() else {
        return None;
    };
    let cents = cents.parse::<i64>().ok()?;
    let time = time.parse::<i64>().ok()?;
    (symbol(ticker)?.as_str() == *ticker
        && currency.len() == 3
        && currency.bytes().all(|c| c.is_ascii_alphabetic())
        && cents > 0
        && time > 0)
        .then_some((*ticker, *currency, cents, time))
}
pub fn cached_price(home: &Path, ticker: &str) -> Option<String> {
    if let Some(value) = crate::online::quotes::cached(home, ticker) {
        return Some(value);
    }
    let path = home.join("share/price-cache.tsv");
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 256 {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let (key, currency, amount, _) = quote(&text)?;
    (key == ticker).then(|| format!("{}.{:02} {currency} · cached", amount / 100, amount % 100))
}

#[test]
fn quote_rejects_unknown_units_and_nonpositive_values() {
    assert_eq!(
        quote("PRICE1\tAAPL\tUSD\t23890\t1000\n"),
        Some(("AAPL", "USD", 23890, 1000))
    );
    for raw in [
        "PRICE1\tAAPL\tUSD\t-1\t1000",
        "PRICE1\tAAPL\tUSD\t23890\t0",
        "PRICE1\tAAPL\tU1D\t23890\t1",
    ] {
        assert!(quote(raw).is_none());
    }
}
