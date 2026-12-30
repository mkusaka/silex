//! Search over precomputed fields with optional user-defined overrides.
mod catalog;
pub use catalog::Catalog;
mod matcher;
mod profile;
mod receipt;
pub use matcher::{Class, Field, Match, rank_key};
pub use profile::Profile;
use std::{cmp::Reverse, collections::BinaryHeap};

// The mask follows the unique source position so it cannot break rank ties.
type Hit = (Reverse<u64>, usize, u64);

/// Keep at most one page of candidates. A larger tuple has either a worse
/// packed rank or a later source position for a tie. Count every qualifying
/// catalog match because the file fuzzy threshold uses that total.
struct Page {
    best: BinaryHeap<Hit>,
    total: usize,
    limit: usize,
}

impl Page {
    fn new(limit: usize) -> Self {
        Self {
            best: BinaryHeap::new(),
            total: 0,
            limit,
        }
    }
    fn push(&mut self, candidate: Hit) {
        self.total += 1;
        if self.best.len() < self.limit {
            self.best.push(candidate);
        } else if let Some(mut worst) = self.best.peek_mut()
            && candidate < *worst
        {
            *worst = candidate;
        }
    }
    fn sorted(self) -> Vec<Hit> {
        let mut rows = self.best.into_vec();
        rows.sort_unstable();
        rows
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub title: Field,
    pub keywords: Vec<Field>,
    pub alternatives: Vec<Field>,
    pub running: bool,
    pub icon: bool,
    file: Option<Box<files::Indexed>>,
}

impl Item {
    pub fn new(id: impl Into<String>, title: &str) -> Self {
        let id = id.into();
        let file = id.strip_prefix("file:").and_then(|path| {
            let depth = path.split(['/', '\\']).count().saturating_sub(1) as u32;
            files::Indexed::new(path, depth).map(Box::new)
        });
        Self {
            id,
            file,
            title: Field::new(title),
            keywords: Vec::new(),
            alternatives: Vec::new(),
            running: false,
            icon: false,
        }
    }
    fn app(&self) -> bool {
        self.id.starts_with("app:")
    }
    fn prior(&self) -> i64 {
        if self.app() {
            1200
        } else if self.id.starts_with("ql:") || self.id.starts_with("quicklink:") {
            1050
        } else {
            1150
        }
    }
    fn health(&self) -> i64 {
        if self.app() {
            150 + 180 * i64::from(self.running) + 120 * i64::from(self.icon)
        } else {
            0
        }
    }
    fn length_penalty(&self) -> i64 {
        if self.app() {
            self.title.lower.len().min(40) as i64
        } else {
            0
        }
    }
    fn score(&self, terms: &[&str], alias: bool, explicit_file: bool) -> Option<Match> {
        let flexible = self.app() && !explicit_file;
        let mut highlight = 0;
        let mut class = None;
        let mut total = 0;
        let mut loose = false;
        for term in terms {
            let mut best = if !alias && term.len() == 1 && terms.len() == 1 {
                self.title.contiguous_above(term, 210)
            } else {
                self.title.full(term, false, flexible)
            };
            // Keep the alignment result, but only consider a loose title
            // after swaps, alternate names and keyword matches.
            let deferred = best.filter(|m| m.class == Class::LooseFuzzy);
            // A weak interior substring can hide a better anchored path.
            let retry =
                flexible && terms.len() == 1 && best.is_some_and(|m| m.class == Class::Substring);
            if deferred.is_some() {
                best = None;
            }
            if best.is_none() && flexible && terms.len() == 1 && term.len() >= 5 {
                best = self.title.swap(term);
            }
            for field in &self.alternatives {
                if let Some(mut m) = field.full(term, false, false) {
                    let scale = if matches!(m.class, Class::TightFuzzy | Class::Acronym) {
                        60
                    } else {
                        88
                    };
                    m.score = m.score * scale / 100;
                    if best.is_none_or(|b| b.score < m.score) {
                        m.highlight = 0;
                        best = Some(m)
                    }
                }
            }
            for field in &self.keywords {
                if let Some(mut m) = field.contiguous(term) {
                    m.score = m.score * 62 / 100;
                    if best.is_none_or(|b| b.score < m.score) {
                        m.highlight = 0;
                        best = Some(m)
                    }
                }
            }
            if best.is_none_or(|m| terms.len() == 1 && m.score < 210 * term.len() as i64)
                && let Some(candidate) =
                    deferred.or_else(|| if retry { self.title.loose(term) } else { None })
                && best.is_none_or(|m| m.score < candidate.score)
            {
                best = Some(candidate);
            }
            let m = best?;
            total += m.score;
            class = Some(m.class);
            highlight |= m.highlight;
            loose |= m.class == Class::LooseFuzzy;
        }
        Some(Match {
            score: total,
            highlight,
            class: if loose { Class::LooseFuzzy } else { class? },
        })
    }
}

#[derive(Default, Debug)]
pub struct Index(pub Vec<Item>);
impl Index {
    /// Returns original positions. Ties preserve insertion order.
    pub fn search(&self, query: &str, profile: &Profile, now: i64, limit: usize) -> Vec<usize> {
        self.search_scoped(query, profile, now, limit, None)
    }
    pub fn search_scoped(
        &self,
        query: &str,
        profile: &Profile,
        now: i64,
        limit: usize,
        kind: Option<&str>,
    ) -> Vec<usize> {
        self.ranked(query, profile, now, limit, (kind, &[]), |i, _| i)
    }
    fn ranked<T>(
        &self,
        query: &str,
        profile: &Profile,
        now: i64,
        limit: usize,
        scope: (Option<&str>, &[(u64, u64)]),
        map: impl Fn(usize, u64) -> T,
    ) -> Vec<T> {
        self.ranked_masks(query, profile, now, limit, scope, |i, key, _| map(i, key))
    }
    fn ranked_masks<T>(
        &self,
        query: &str,
        profile: &Profile,
        now: i64,
        limit: usize,
        (kind, filters): (Option<&str>, &[(u64, u64)]),
        map: impl Fn(usize, u64, u64) -> T,
    ) -> Vec<T> {
        if limit == 0 {
            return vec![];
        }
        let q = query.trim().to_lowercase();
        // A matching alias may supply bytes that are absent from the title.
        let filters = if !filters.is_empty() && profile.aliases.values().any(|a| a.starts_with(&q))
        {
            &[][..]
        } else {
            filters
        };
        let terms: Vec<_> = q.split_whitespace().collect();
        let explicit_file = q.contains(['.', '/', '\\']);
        let floor = 210 * terms.iter().map(|t| t.len() as i64).sum::<i64>();
        let mut hits = Page::new(limit);
        let required = terms.iter().fold(0, |bits, t| bits | files::mask(t));
        let in_scope =
            |it: &Item| kind.is_none_or(|k| it.id.split_once(':').is_some_and(|(tag, _)| tag == k));
        // Without pins or global usage every empty-query rank differs only by
        // its descending tie field, then by the original position after saturation.
        if terms.is_empty() && profile.default_order() {
            return self
                .0
                .iter()
                .enumerate()
                .filter(|(_, it)| in_scope(it) && !profile.hidden.contains(&it.id))
                .map(|(i, _)| {
                    map(
                        i,
                        rank_key(
                            3,
                            0,
                            0,
                            0,
                            u16::MAX.saturating_sub(u16::try_from(i).unwrap_or(u16::MAX)),
                        ),
                        0,
                    )
                })
                .take(limit)
                .collect();
        }
        let probe = (terms.len() == 1).then(|| matcher::Probe::new(terms[0]));
        let mut include_files = false;
        for (i, item) in self.0.iter().enumerate() {
            if let Some(&(mask, pairs)) = filters.get(i)
                && (mask & required != required || probe.is_some_and(|p| !p.possible(mask, pairs)))
            {
                continue;
            }
            if !in_scope(item) {
                continue;
            }
            if item.file.is_some() && !terms.is_empty() {
                include_files = true;
                continue;
            }

            let id = &item.id;
            if profile.hidden.contains(id) {
                continue;
            }
            let tie = u16::MAX.saturating_sub(u16::try_from(i).unwrap_or(u16::MAX));
            if terms.is_empty() {
                let key = if let Some(pos) = profile.pins.iter().position(|p| p == id) {
                    rank_key(6, 32767 - pos as i64, 0, 0, tie)
                } else {
                    let recent = profile.global_score(id, now);
                    rank_key(
                        if recent >= 0.05 { 4 } else { 3 },
                        (recent * 1000.) as i64,
                        0,
                        0,
                        tie,
                    )
                };
                hits.push((Reverse(key), i, 0));
                continue;
            }
            let alias = profile.aliases.get(id).filter(|a| a.starts_with(&q));
            // Every exact, fuzzy and swap match needs every ASCII byte.
            // Alias and secondary fields may supply missing bytes.
            if filters.is_empty()
                && alias.is_none()
                && (item.title.mask & required != required
                    || probe.is_some_and(|p| !p.possible(item.title.mask, item.title.pairs)))
                && item.keywords.is_empty()
                && item.alternatives.is_empty()
            {
                continue;
            }
            let matched = item.score(&terms, alias.is_some(), explicit_file);
            let raw = matched.map_or(0, |m| m.score);
            if alias.is_none() && raw < floor {
                continue;
            }
            let lex = if raw == 0 { 2000 } else { raw };
            let (frequency, affinity, latched) = profile.boosts(id, &q, now);
            let tier = match alias {
                Some(a) if a == &q => 6,
                Some(_) => 5,
                None if latched => 4,
                None if affinity == 0 && matched.is_some_and(|m| m.class == Class::LooseFuzzy) => 2,
                None => 3,
            };
            let health = item.health();
            let post = item.prior() + health + frequency + affinity + lex - item.length_penalty();
            hits.push((
                Reverse(rank_key(tier, post, lex, health, tie)),
                i,
                matched.map_or(0, |m| m.highlight),
            ))
        }
        if hits.total == 0 && terms.len() == 1 && q.len() >= 4 && !explicit_file {
            for (i, item) in self.0.iter().enumerate() {
                let mask = match filters.get(i) {
                    Some(&(mask, _)) => mask,
                    None => item.title.mask,
                };
                if (required & !mask).count_ones() <= 1
                    && item.file.is_none()
                    && in_scope(item)
                    && !profile.hidden.contains(&item.id)
                    && let Some(m) = item.title.typo(&q)
                {
                    hits.push((
                        Reverse(rank_key(
                            2,
                            item.prior() + item.health() + m.score - item.length_penalty(),
                            m.score,
                            item.health(),
                            0,
                        )),
                        i,
                        m.highlight,
                    ));
                }
            }
        }
        if include_files {
            let (files, _) = files::file_hits(
                self.0
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| item.file.as_deref().map(|f| (i, f.filter))),
                |i| self.0[i].file.as_deref().map(|f| &f.entry),
                &q,
                kind == Some("file"),
                hits.total,
                limit,
                profile,
            );
            for (Reverse(score), i, highlight) in files {
                let (frequency, affinity, latched) = profile.boosts(&self.0[i].id, &q, now);
                hits.push((
                    Reverse(rank_key(
                        if latched { 4 } else { 3 },
                        score + frequency + affinity,
                        score,
                        0,
                        0,
                    )),
                    i,
                    highlight,
                ));
            }
        }
        hits.sorted()
            .into_iter()
            .map(|(Reverse(key), i, highlight)| map(i, key, highlight))
            .collect()
    }
}

/// One-shot app-title ranking. Use Index for repeated incremental searches.
pub fn rank(query: &str, items: &[String]) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..items.len()).collect();
    }
    let index = Index(items.iter().map(|name| Item::new("app:", name)).collect());
    index.search(query, &Profile::default(), 0, items.len())
}

mod files;
pub use files::{FileIndex, FileResults};
#[cfg(test)]
mod tests;
