//! Byte-scored matcher based on Switchblade v0.1.3 src/search/matcher.blood.
//! Highlights are masks of folded UTF-8 bytes, never string slice offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Exact,
    PrefixWord,
    Prefix,
    WholeWord,
    WordPrefix,
    Substring,
    Acronym,
    TightFuzzy,
    LooseFuzzy,
    Swap,
    Typo,
    PathOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub class: Class,
    pub score: i64,
    pub highlight: u64,
}

fn separator(b: u8) -> bool {
    b" /\\-_.()[]{}:".contains(&b)
}

fn span(start: usize, len: usize) -> u64 {
    if start >= 64 || len == 0 {
        return 0;
    }
    (u64::MAX >> (64 - len.min(64))) << start
}

fn word_starts(raw: &[u8]) -> u64 {
    let mut bits = 0;
    let mut pos = 0;
    for token in raw[..raw.len().min(64)].split(|&b| separator(b)) {
        if !token.is_empty() {
            bits |= 1 << pos;
            if token.len() <= 24
                && !token.iter().any(u8::is_ascii_digit)
                && token.iter().filter(|b| b.is_ascii_uppercase()).count() <= 4
            {
                for (i, pair) in token.windows(2).enumerate() {
                    if pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase() {
                        bits |= 1 << (pos + i + 1);
                    }
                }
            }
        }
        pos += token.len() + 1;
    }
    bits
}

#[derive(Clone, Debug)]
pub struct Field {
    pub(super) lower: String,
    starts: u64,
    pub(super) mask: u64,
}

impl Field {
    pub fn new(raw: &str) -> Self {
        let lower = raw.to_lowercase();
        let starts = word_starts(if raw.len() == lower.len() {
            raw.as_bytes()
        } else {
            lower.as_bytes()
        });
        Self {
            mask: super::files::mask(&lower),
            lower,
            starts,
        }
    }

    fn boundary(&self, pos: usize) -> bool {
        pos < 64 && self.starts & (1 << pos) != 0
    }

    pub(super) fn anchored(&self, b: u8) -> bool {
        self.lower
            .bytes()
            .take(64)
            .enumerate()
            .any(|(i, ch)| ch == b && (i == 0 || self.boundary(i)))
    }

    pub fn contiguous(&self, term: &str) -> Option<Match> {
        use Class::*;
        let n = term.len();
        if n == 0 || n > self.lower.len() {
            return None;
        }
        if self.lower == term {
            return Some(Match {
                class: Exact,
                score: 570 + 330 * n as i64,
                highlight: span(0, n),
            });
        }
        let mut best: Option<Match> = None;
        let mut offset = 0;
        while let Some(delta) = self.lower[offset..].find(term) {
            let i = offset + delta;
            let end = i + n;
            let whole =
                self.lower.as_bytes().get(end).is_none_or(|&b| separator(b)) || self.boundary(end);
            let (class, bonus) = if i == 0 {
                if whole {
                    (PrefixWord, 440)
                } else {
                    (Prefix, 260)
                }
            } else if self.boundary(i) {
                (
                    if whole { WholeWord } else { WordPrefix },
                    (if whole { 400 } else { 220 }) - 8 * i.min(15) as i64,
                )
            } else {
                (Substring, -10 * i.min(16) as i64)
            };
            let score = 270 * n as i64 - 90 + bonus;
            if best.is_none_or(|old| score > old.score) {
                best = Some(Match {
                    class,
                    score,
                    highlight: span(i, n),
                });
            }
            if i == 0 && whole {
                break;
            }
            offset = i + term.chars().next()?.len_utf8();
        }
        best
    }

    fn acronym(&self, term: &[u8]) -> Option<Match> {
        let mut matched = 0;
        let mut highlight = 0u64;
        for (i, b) in self.lower.bytes().take(64).enumerate() {
            if self.boundary(i) && b == term[matched] {
                highlight |= 1 << i;
                matched += 1;
                if matched == term.len() {
                    let gaps = i + 1 - highlight.trailing_zeros() as usize - matched;
                    return Some(Match {
                        class: Class::Acronym,
                        score: 400 * matched as i64 + 180 - 5 * gaps.min(32) as i64,
                        highlight,
                    });
                }
            }
        }
        None
    }

    // Each cell carries its best path as a bitset. This avoids a traceback table.
    fn fuzzy(&self, term: &[u8], file: bool, app: bool) -> Option<Match> {
        let m = self.lower.len().min(64);
        let n = term.len();
        if !(2..=32).contains(&n) || n > m {
            return None;
        }
        let raw = self.lower.as_bytes();
        // Reject impossible alignments before building DP rows. Every valid
        // alignment is also a subsequence starting at a candidate anchor.
        let anchor = (0..=m - n).find(|&i| raw[i] == term[0] && (i == 0 || self.boundary(i)))?;
        let mut tail = raw[anchor + 1..m].iter();
        if !term[1..].iter().all(|b| tail.any(|next| next == b)) {
            return None;
        }
        let mut prev = [None; 64];
        for j in 0..=m - n {
            if raw[j] == term[0] && (j == 0 || self.boundary(j)) {
                prev[j] = Some((
                    if j == 0 {
                        440i64
                    } else {
                        400 - 6 * j.min(20) as i64
                    },
                    1u64 << j,
                ));
            }
        }
        for (i, &c) in term.iter().enumerate().skip(1) {
            let mut next = [None; 64];
            let mut any = false;
            for j in i..=m - n + i {
                if raw[j] != c {
                    continue;
                }
                let bonus = if self.boundary(j) { 220 } else { 0 };
                let mut best = prev[j - 1].map(|(score, bits)| (score + 270 + bonus / 2, bits));
                for (p, cell) in prev
                    .iter()
                    .enumerate()
                    .take(j - 1)
                    .skip(j.saturating_sub(13))
                {
                    if let Some((score, bits)) = *cell {
                        let value = score + 105 + bonus - 20 * (j - p - 1) as i64;
                        if best.is_none_or(|(old, _)| value > old) {
                            best = Some((value, bits))
                        }
                    }
                }
                next[j] = best.map(|(v, bits)| (v, bits | (1 << j)));
                any |= next[j].is_some();
            }
            if !any {
                return None;
            }
            prev = next;
        }
        let (score, highlight) = prev.into_iter().rev().flatten().max_by_key(|p| p.0)?;
        let start = highlight.trailing_zeros() as usize;
        if !self.boundary(start) || score <= 0 {
            return None;
        }
        let gaps = 64 - highlight.leading_zeros() as usize - start - n;
        let jumps = (highlight & !(highlight << 1)).count_ones() as usize - 1;
        if (file && gaps <= 8 && jumps <= 2) || (!file && gaps <= 2.max(n / 2)) {
            return Some(Match {
                class: Class::TightFuzzy,
                score,
                highlight,
            });
        }
        if !app || gaps > 8 || jumps > 2 {
            return None;
        }
        let mut last = start;
        for j in start + 1..m {
            if highlight & (1 << j) != 0 {
                if !self.boundary(j) && raw[last + 1..j].iter().any(|&b| separator(b)) {
                    return None;
                }
                last = j;
            }
        }
        let score =
            (210 * n + 5 * (8 - gaps) + 4 * (2 - jumps) + 16 * usize::from(start == 0)) as i64;
        Some(Match {
            class: Class::LooseFuzzy,
            score,
            highlight,
        })
    }

    /// Match one lowercased term. Only applications accept loose abbreviations.
    pub fn full(&self, term: &str, file: bool, app: bool) -> Option<Match> {
        self.contiguous(term).or_else(|| {
            if term.len() < 2 || term.len() > self.lower.len() {
                return None;
            }
            self.acronym(term.as_bytes())
                .or_else(|| self.fuzzy(term.as_bytes(), file, app))
        })
    }

    pub(super) fn swap(&self, term: &str) -> Option<Match> {
        let q = term.as_bytes();
        let raw = self.lower.as_bytes();
        let n = q.len();
        if n < 4 || raw.len() < 4 {
            return None;
        }
        if n >= 5 && raw.get(..n).is_some_and(|a| swapped(a, q)) {
            return Some(Match {
                class: Class::Swap,
                score: 270 * n as i64 - 180,
                highlight: span(0, n),
            });
        }
        None
    }
    pub fn typo(&self, term: &str) -> Option<Match> {
        let q = term.as_bytes();
        let n = q.len();
        let raw = self.lower.as_bytes();
        if n < 4 || raw.len() < 4 {
            return None;
        }
        if let Some(m) = self.swap(term) {
            return Some(m);
        }
        let make = |start, len| Match {
            class: Class::Typo,
            score: 1000,
            highlight: span(start, len),
        };
        for len in [raw.len(), n, n - 1, n + 1] {
            if len >= 4 && raw.get(..len).is_some_and(|a| osa_one(a, q)) {
                return Some(make(0, len));
            }
        }
        let mut start = 0;
        for word in raw.split(|&b| separator(b)) {
            if word.len() >= 4 {
                if osa_one(word, q) {
                    return Some(make(start, word.len()));
                }
                if word.get(..n).is_some_and(|a| osa_one(a, q)) {
                    return Some(make(start, n));
                }
            }
            start += word.len() + 1;
        }
        None
    }
}

fn swapped(a: &[u8], b: &[u8]) -> bool {
    let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) else {
        return false;
    };
    i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..]
}

fn osa_one(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    if a.len() - b.len() > 1 {
        return false;
    }
    let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) else {
        return true;
    };
    if a.len() == b.len() {
        a[i + 1..] == b[i + 1..] || swapped(a, b)
    } else {
        a[i + 1..] == b[i..]
    }
}

pub fn rank_key(stratum: u8, posterior: i64, lexical: i64, health: i64, tie: u16) -> u64 {
    (u64::from(stratum & 15) << 60)
        | (((posterior.clamp(-32768, 32767) + 32768) as u64) << 44)
        | ((lexical.clamp(0, 65535) as u64) << 28)
        | ((health.clamp(0, 4095) as u64) << 16)
        | u64::from(tie)
}
