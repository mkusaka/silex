//! Explicit-clock ranking and TSV import/export. No implicit disk writes.
use std::collections::{BTreeMap, BTreeSet};

const MAX_ALIAS_BYTES: usize = 16;
const DAY: f64 = 86_400.;
const GLOBAL: f64 = 10. * DAY;
const QUERY: f64 = 30. * DAY;

#[derive(Default, Clone, Debug)]
pub struct Profile {
    scores: BTreeMap<String, f64>,
    affinities: BTreeMap<String, BTreeMap<String, f64>>,
    pub(super) pins: Vec<String>,
    pub(super) hidden: BTreeSet<String>,
    pub(super) aliases: BTreeMap<String, String>,
    extra: Vec<String>,
}

fn key(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("quicklink:") {
        format!("ql:{rest}")
    } else if raw.starts_with('/') {
        if raw.to_ascii_lowercase().ends_with(".app") {
            format!("app:{raw}")
        } else {
            format!("file:{raw}")
        }
    } else {
        raw.to_owned()
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}
fn unescape(s: &str) -> String {
    let mut chars = s.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            other => {
                out.push('\\');
                out.extend(other)
            }
        }
    }
    out
}
fn decay(ts: f64, now: i64, period: f64) -> f64 {
    ((ts - now as f64) / period).min(64.).exp2()
}

fn add(map: &mut BTreeMap<String, f64>, key: String, ts: f64) {
    map.entry(key).and_modify(|v| *v = v.max(ts)).or_insert(ts);
}

impl Profile {
    pub(super) fn default_order(&self) -> bool {
        self.pins.is_empty() && self.scores.is_empty()
    }

    pub fn pins(&self) -> &[String] {
        &self.pins
    }
    pub fn aliases(&self) -> &BTreeMap<String, String> {
        &self.aliases
    }
    pub fn hidden(&self) -> &BTreeSet<String> {
        &self.hidden
    }
    pub fn record(&mut self, raw: &str, query: &str, now: i64) {
        let id = key(raw);
        let global = self.global_score(&id, now);
        self.scores
            .insert(id.clone(), now as f64 + GLOBAL * (1. + global).log2());
        let q = query.trim().to_lowercase();
        if !(2..=32).contains(&q.len()) {
            return;
        }
        for (peer, entries) in &mut self.affinities {
            if *peer != id {
                for (term, ts) in entries {
                    if term.starts_with(&q) {
                        *ts -= 1.5 * QUERY
                    }
                }
            }
        }
        let entries = self.affinities.entry(id).or_default();
        let before = entries.get(&q).map_or(0., |&ts| decay(ts, now, QUERY));
        entries.insert(q, now as f64 + QUERY * (1. + before).min(8.).log2());
    }

    pub fn global_score(&self, id: &str, now: i64) -> f64 {
        self.scores.get(id).map_or(0., |&ts| decay(ts, now, GLOBAL))
    }

    pub fn boosts(&self, id: &str, q: &str, now: i64) -> (i64, i64, bool) {
        if self.scores.is_empty() && self.affinities.is_empty() {
            return (0, 0, false);
        }
        let global = self.global_score(id, now);
        let frequency = (180. * (1. + global).log2()).round().min(720.) as i64;
        let best = self
            .affinities
            .get(id)
            .into_iter()
            .flatten()
            .map(|(term, &ts)| {
                if term == q {
                    decay(ts, now, QUERY)
                } else if q.len() >= 3 && term.starts_with(q) {
                    decay(ts, now, QUERY) * 0.5f64.powi((term.len() - q.len() + 1) as i32)
                } else {
                    0.
                }
            })
            .fold(0., f64::max);
        let affinity = if best <= 0.01 {
            0
        } else {
            (550. * (1. + best).log2()).round().min(900.) as i64
        };
        (frequency, affinity, best >= 1.85)
    }

    pub fn reset_item(&mut self, id: &str) {
        self.scores.remove(id);
        self.affinities.remove(id);
    }

    pub fn reset_query(&mut self, id: &str, query: &str) {
        if let Some(entries) = self.affinities.get_mut(id) {
            entries.remove(&query.trim().to_lowercase());
        }
    }

    pub fn reset_usage(&mut self) {
        self.scores.clear();
        self.affinities.clear();
    }

    pub fn set_alias(&mut self, id: &str, alias: &str) -> Result<(), &'static str> {
        let alias = alias.trim().to_lowercase();
        if alias.len() > MAX_ALIAS_BYTES {
            return Err("Alias exceeds 16 bytes");
        }
        if self.aliases.iter().any(|(k, v)| k != id && *v == alias) {
            return Err("Alias already in use");
        }
        if alias.is_empty() {
            self.aliases.remove(id);
        } else {
            self.aliases.insert(id.into(), alias);
        }
        Ok(())
    }

    pub fn pin(&mut self, id: &str, position: usize) {
        self.unpin(id);
        self.pins.insert(position.min(self.pins.len()), id.into());
    }
    pub fn unpin(&mut self, id: &str) {
        self.pins.retain(|k| k != id)
    }
    pub fn hide(&mut self, id: &str, hidden: bool) {
        if hidden {
            self.hidden.insert(id.into());
        } else {
            self.hidden.remove(id);
        }
    }

    pub fn from_tsv(usage: &str, overrides: &str) -> Self {
        let mut p = Self::default();
        for line in usage.lines() {
            let parts: Vec<_> = line.split('\t').collect();
            let Some(ts) = parts.last().and_then(|s| s.parse::<i64>().ok()) else {
                continue;
            };
            match parts.as_slice() {
                ["U", id, _] => add(&mut p.scores, key(&unescape(id)), ts as f64),
                ["A", q, id, _] => {
                    let query = unescape(q);
                    if (2..=32).contains(&query.len()) {
                        add(
                            p.affinities.entry(key(&unescape(id))).or_default(),
                            query,
                            ts as f64,
                        )
                    }
                }
                ["S", id, amount, _] => {
                    if let Ok(milli) = amount.parse::<u64>() {
                        let score = ((milli as f64 + 0.5) / 1000.).max(0.01);
                        add(
                            &mut p.scores,
                            key(&unescape(id)),
                            ts as f64 + GLOBAL * score.log2(),
                        )
                    }
                }
                _ => (),
            }
        }
        let mut pins = Vec::new();
        let mut owners = BTreeMap::new();
        for line in overrides.lines() {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                ["A", alias, id] => {
                    // The v0.1.3 reader replays assignments in file order.
                    // Keep interactive duplicate rejection in set_alias.
                    let id = unescape(id);
                    let alias = unescape(alias).trim().to_lowercase();
                    if let Some(old) = p.aliases.remove(&id) {
                        owners.remove(&old);
                    }
                    if (1..=MAX_ALIAS_BYTES).contains(&alias.len()) {
                        if let Some(previous) = owners.insert(alias.clone(), id.clone()) {
                            p.aliases.remove(&previous);
                        }
                        p.aliases.insert(id, alias);
                    }
                }
                ["P", id, index] => {
                    if let Ok(n) = index.parse::<usize>() {
                        pins.push((n, unescape(id)))
                    }
                }
                ["X", id] => p.hide(&unescape(id), true),
                _ if line != "# switchblade-overrides v2" => p.extra.push(line.into()),
                _ => (),
            }
        }
        pins.sort_by_key(|(n, _)| *n);
        let mut seen = BTreeSet::new();
        p.pins = pins
            .into_iter()
            .map(|(_, k)| k)
            .filter(|k| seen.insert(k.clone()))
            .collect();
        p
    }

    pub fn usage_tsv(&self) -> String {
        let mut s = "# switchblade-usage v2\n".to_owned();
        let mut globals: Vec<_> = self.scores.iter().collect();
        globals.sort_by(|a, b| b.1.total_cmp(a.1));
        for (id, ts) in globals.into_iter().take(1024) {
            s.push_str(&format!("U\t{}\t{}\n", escape(id), ts.round() as i64))
        }
        let mut aff: Vec<_> = self
            .affinities
            .iter()
            .flat_map(|(id, terms)| terms.iter().map(move |(q, ts)| (id, q, ts)))
            .collect();
        aff.sort_by(|a, b| b.2.total_cmp(a.2));
        for (id, q, ts) in aff.into_iter().take(2048) {
            s.push_str(&format!(
                "A\t{}\t{}\t{}\n",
                escape(q),
                escape(id),
                ts.round() as i64
            ))
        }
        s
    }

    pub(crate) fn mark_tour_done(&mut self) {
        self.extra.retain(|line| !line.starts_with("W\t"));
        self.extra.push("W\t1".into());
    }

    pub fn overrides_tsv(&self) -> String {
        let mut s = "# switchblade-overrides v2\n".to_owned();
        for (i, id) in self.pins.iter().enumerate() {
            s.push_str(&format!("P\t{}\t{i}\n", escape(id)))
        }
        for (id, a) in &self.aliases {
            s.push_str(&format!("A\t{}\t{}\n", escape(a), escape(id)))
        }
        for id in &self.hidden {
            s.push_str(&format!("X\t{}\n", escape(id)))
        }
        for line in &self.extra {
            s.push_str(line);
            s.push('\n')
        }
        s
    }
}
