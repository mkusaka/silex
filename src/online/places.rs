//! The 152 city rows and 51 US state labels are from Switchblade v0.1.3 (MIT).
use super::*;
use std::{collections::VecDeque, sync::OnceLock};
#[derive(Clone, Debug)]
pub struct Place {
    pub label: String,
    name: String,
    aliases: Vec<String>,
    pub(super) lat: f64,
    pub(super) lon: f64,
}
fn normalize(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'ã' | 'ä' => 'a',
            'é' => 'e',
            'í' | 'î' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            _ => c,
        })
        .collect()
}
impl Place {
    pub(super) fn new(
        name: &str,
        area: &str,
        country: &str,
        code: &str,
        lat: f64,
        lon: f64,
    ) -> Option<Self> {
        if name.is_empty() || !(-90.0..=90.).contains(&lat) || !(-180.0..=180.).contains(&lon) {
            return None;
        }
        let label = [area, country, code]
            .into_iter()
            .find(|s| !s.is_empty() && *s != name)
            .map_or_else(|| name.to_owned(), |r| format!("{name}, {r}"));
        let mut aliases = vec![normalize(area), normalize(country), normalize(code)];
        if code == "US"
            && let Some((abbr, _)) = include_str!("states.tsv")
                .lines()
                .filter_map(|v| v.split_once('\t'))
                .find(|(_, state)| *state == aliases[0])
        {
            aliases.push(abbr.into());
        }
        Some(Self {
            label,
            name: normalize(name),
            aliases,
            lat,
            lon,
        })
    }
    fn rank(&self, q: &str) -> u8 {
        if let Some((city, region)) = q.split_once(',') {
            let exact = self.name == city.trim();
            let region = region.trim();
            if exact && self.aliases.iter().any(|s| s == region) {
                return 0;
            }
            if self.name.starts_with(city.trim())
                && self.aliases.iter().any(|s| s.starts_with(region))
            {
                return 1;
            }
            return 5;
        }
        if self.name == q {
            return 0;
        }
        if self.name.starts_with(q) {
            return 1;
        }
        if self.name.split([' ', '-']).any(|s| s.starts_with(q)) {
            return 2;
        }
        if self.name.contains(q) {
            return 3;
        }
        if self.aliases.iter().any(|s| s.starts_with(q)) {
            return 4;
        }
        5
    }
    pub fn forecast(&self, imperial: bool) -> Result<Value, String> {
        forecast(
            &fetch(&weather_url(self.lat, self.lon, imperial))?,
            &self.label,
            imperial,
        )
        .ok_or_else(|| "Unavailable forecast.".into())
    }
}
fn builtin() -> &'static [Place] {
    static ROWS: OnceLock<Vec<Place>> = OnceLock::new();
    ROWS.get_or_init(|| {
        include_str!("cities.tsv")
            .lines()
            .filter_map(|row| {
                let mut it = row.split('\t');
                Place::new(
                    it.next()?,
                    it.next()?,
                    it.next()?,
                    it.next()?,
                    it.next()?.parse().ok()?,
                    it.next()?.parse().ok()?,
                )
            })
            .collect()
    })
}
fn parse(raw: &Value) -> Result<Vec<Place>, String> {
    if raw["error"] == true {
        return Err("City search unavailable.".into());
    }
    let Some(rows) = raw["results"].as_array() else {
        return Ok(Vec::new());
    };
    Ok(rows
        .iter()
        .filter_map(|row| {
            Place::new(
                field(&row["name"])?,
                field(&row["admin1"]).unwrap_or(""),
                field(&row["country"]).unwrap_or(""),
                field(&row["country_code"]).unwrap_or(""),
                row["latitude"].as_f64()?,
                row["longitude"].as_f64()?,
            )
        })
        .take(6)
        .collect())
}
pub fn search(query: &str) -> Result<Vec<Place>, String> {
    let q = query.trim();
    if q.chars().count() < 2 || q.len() > 128 || q.chars().any(char::is_control) {
        return Err("Specify a city name.".into());
    }
    let name = url::form_urlencoded::byte_serialize(q.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    parse(&fetch(&format!(
        "{GEO}?name={name}&count=6&language=en&format=json"
    ))?)
}
#[derive(Default)]
pub struct Suggestions(VecDeque<(String, Vec<Place>)>);
impl Suggestions {
    pub fn put(&mut self, query: &str, places: Vec<Place>) {
        let key = query.trim().to_lowercase();
        if key.chars().count() < 2 || key.len() > 128 {
            return;
        }
        self.0.retain(|(k, _)| k != &key);
        self.0
            .push_front((key, places.into_iter().take(6).collect()));
        self.0.truncate(48);
    }
    pub fn matching(&self, query: &str) -> Vec<Place> {
        let key = query.trim().to_lowercase();
        if key.chars().count() < 2 || key.len() > 128 {
            return vec![];
        }
        let q = normalize(&key);
        let mut result = self
            .0
            .iter()
            .find(|(k, _)| k == &key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let mut ranked = builtin()
            .iter()
            .chain(self.0.iter().flat_map(|(_, v)| v))
            .map(|p| (p.rank(&q), p))
            .filter(|(rank, _)| *rank < 5)
            .collect::<Vec<_>>();
        ranked.sort_by_key(|(rank, _)| *rank);
        for (_, p) in ranked {
            if result.len() >= 6 {
                break;
            }
            if !result.iter().any(|e| e.label == p.label) {
                result.push(p.clone());
            }
        }
        result
    }
    pub fn exact(&self, query: &str) -> Option<Place> {
        let q = normalize(query);
        self.matching(query).into_iter().find(|p| p.rank(&q) == 0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggestions_and_cache() {
        assert_eq!(builtin().len(), 152);
        let mut cache = Suggestions::default();
        assert_eq!(
            cache.exact("portland, me").unwrap().label,
            "Portland, Maine"
        );
        assert_eq!(cache.exact("portland").unwrap().label, "Portland, Oregon");
        assert_eq!(cache.matching("sao paulo")[0].name, "sao paulo");
        assert!(cache.matching("a").is_empty());
        let cities=parse(&json!({"results":[{"name":"A","latitude":200,"longitude":0},{"name":"Sample","country":"Example","latitude":1,"longitude":2}]})).unwrap();
        assert_eq!(cities.len(), 1);
        for n in 0..50 {
            cache.put(&format!("item{n}"), cities.clone());
        }
        assert_eq!(cache.0.len(), 48);
        assert!(cache.matching("item0").is_empty());
        assert_eq!(cache.matching(" ITEM49 ")[0].label, "Sample, Example");
        cache.put("item49", vec![]);
        assert!(cache.matching("item49").is_empty());
    }
}
