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

// The low 41 bits store ASCII byte presence. Keep non-ASCII presence
// separate and avoid hashing numeric suffixes onto alphabetic initials.
const NON_ASCII: u64 = 1 << 41;
pub(super) fn initial(byte: u8) -> u64 {
    let bucket = match byte {
        b'a'..=b'z' => (byte - b'a') % 17,
        b'0'..=b'9' => 17 + (byte - b'0') % 3,
        _ if byte.is_ascii() => 20,
        _ => 21,
    };
    1 << (42 + bucket)
}
fn hints(raw: &[u8], starts: u64) -> u64 {
    let mut boundaries = starts | 1;
    let mut bits = if raw.is_ascii() { 0 } else { NON_ASCII };
    while boundaries != 0 {
        let i = boundaries.trailing_zeros() as usize;
        if let Some(&byte) = raw.get(i) {
            bits |= initial(byte);
        }
        boundaries &= boundaries - 1;
    }
    bits
}

/// A one-byte interior hit scores below the single-term floor. Longer
/// terms need either every contiguous pair or an eligible first byte.
/// A transposition can put the second query byte at the start instead.
#[derive(Clone, Copy)]
pub(super) struct Probe {
    required: u64,
    anchors: u64,
    pairs: u64,
}
impl Probe {
    pub(super) fn new(term: &str) -> Self {
        let bytes = term.as_bytes();
        let mut anchors = initial(bytes[0]);
        if bytes.len() >= 5 {
            anchors |= initial(bytes[1]);
        }
        Self {
            required: if term.is_ascii() { 0 } else { NON_ASCII },
            anchors,
            pairs: super::files::pairs(term),
        }
    }
    pub(super) fn possible(self, mask: u64, pairs: u64) -> bool {
        mask & self.required == self.required
            && (mask & self.anchors != 0 || self.pairs != 0 && pairs & self.pairs == self.pairs)
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub(super) lower: Box<str>,
    pub(super) pairs: u64,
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
            mask: super::files::mask(&lower) | hints(lower.as_bytes(), starts),
            pairs: super::files::pairs(&lower),
            lower: lower.into_boxed_str(),
            starts,
        }
    }

    fn boundary(&self, pos: usize) -> bool {
        pos < 64 && self.starts & (1 << pos) != 0
    }

    pub(super) fn anchored(&self, b: u8) -> bool {
        let mut candidates = self.starts | 1;
        let raw = self.lower.as_bytes();
        while candidates != 0 {
            let at = candidates.trailing_zeros() as usize;
            if raw.get(at) == Some(&b) {
                return true;
            }
            candidates &= candidates - 1;
        }
        false
    }

    pub fn contiguous(&self, term: &str) -> Option<Match> {
        self.contiguous_above(term, 0)
    }

    /// Word boundaries always outrank interior positions. Among interior
    /// matches the earliest wins, so a single substring lookup is sufficient.
    pub(super) fn contiguous_above(&self, term: &str, floor: i64) -> Option<Match> {
        use Class::*;
        let n = term.len();
        if n == 0 || n > self.lower.len() {
            return None;
        }
        if self.lower.as_ref() == term {
            return Some(Match {
                class: Exact,
                score: 570 + 330 * n as i64,
                highlight: span(0, n),
            });
        }
        let raw = self.lower.as_bytes();
        let base = 270 * n as i64 - 90;
        let mut boundaries = self.starts | 1;
        let mut best: Option<Match> = None;
        while boundaries != 0 {
            let i = boundaries.trailing_zeros() as usize;
            boundaries &= boundaries - 1;
            if i > raw.len() - n {
                break;
            }
            if raw[i] != term.as_bytes()[0] || &raw[i..i + n] != term.as_bytes() {
                continue;
            }
            let end = i + n;
            let whole = raw.get(end).is_none_or(|&b| separator(b)) || self.boundary(end);
            let (class, bonus) = if i == 0 {
                if whole {
                    (PrefixWord, 440)
                } else {
                    (Prefix, 260)
                }
            } else {
                (
                    if whole { WholeWord } else { WordPrefix },
                    (if whole { 400 } else { 220 }) - 8 * i.min(15) as i64,
                )
            };
            let score = base + bonus;
            if best.is_none_or(|m| score > m.score) {
                best = Some(Match {
                    class,
                    score,
                    highlight: span(i, n),
                });
            }
            if whole {
                break;
            }
        }
        if best.is_some() || base - 10 < floor {
            return best;
        }
        let pos = self.lower.find(term)?;
        Some(Match {
            class: Substring,
            score: base - 10 * pos.min(16) as i64,
            highlight: span(pos, n),
        })
    }

    fn acronym(&self, term: &[u8]) -> Option<Match> {
        let mut matched = 0;
        let mut highlight = 0u64;
        let mut starts = self.starts;
        while starts != 0 {
            let i = starts.trailing_zeros() as usize;
            starts &= starts - 1;
            if self.lower.as_bytes()[i] == term[matched] {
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
        // Leftmost and rightmost subsequences coincide iff there is only
        // one alignment. The unique case needs no dynamic programming.
        let mut cursor = anchor;
        let mut bits = 1u64 << anchor;
        let mut value = if anchor == 0 {
            440
        } else {
            400 - 6 * anchor.min(20) as i64
        };
        let mut reachable = true;
        for &b in &term[1..] {
            let gap = raw[cursor + 1..m].iter().position(|&v| v == b)?;
            cursor += gap + 1;
            bits |= 1u64 << cursor;
            let bonus = if self.boundary(cursor) { 220 } else { 0 };
            reachable &= gap <= 12;
            value += if gap == 0 {
                270 + bonus / 2
            } else {
                105 + bonus - 20 * gap as i64
            };
        }
        let mut right = m;
        let mut unique = true;
        for &b in term.iter().rev() {
            right = raw[..right].iter().rposition(|&v| v == b)?;
            if bits & (1 << right) == 0 {
                unique = false;
                break;
            }
        }
        let (score, highlight) = if unique {
            if !reachable {
                return None;
            }
            (value, bits)
        } else {
            self.align(raw, m, term, n)?
        };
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

    #[inline(never)]
    fn align(&self, raw: &[u8], m: usize, term: &[u8], n: usize) -> Option<(i64, u64)> {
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
        prev.into_iter().rev().flatten().max_by_key(|p| p.0)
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

    pub(super) fn loose(&self, term: &str) -> Option<Match> {
        self.fuzzy(term.as_bytes(), false, true)
            .filter(|m| m.class == Class::LooseFuzzy)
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

#[cfg(test)]
mod optimization_tests {
    use super::*;

    // Independent scan over every byte offset, including overlapping matches.
    fn exhaustive(field: &Field, term: &str) -> Option<Match> {
        let raw = field.lower.as_bytes();
        let n = term.len();
        if n == 0 {
            return None;
        }
        let mut best = None;
        for (i, window) in raw.windows(n).enumerate() {
            if window != term.as_bytes() {
                continue;
            }
            let whole = raw.get(i + n).is_none_or(|&b| separator(b)) || field.boundary(i + n);
            let base = 270 * n as i64 - 90;
            let (class, score) = match (i == 0, field.boundary(i), whole) {
                (true, _, _) if n == raw.len() => (Class::Exact, 570 + 330 * n as i64),
                (true, _, true) => (Class::PrefixWord, base + 440),
                (true, _, false) => (Class::Prefix, base + 260),
                (_, true, true) => (Class::WholeWord, base + 400 - 8 * i.min(15) as i64),
                (_, true, false) => (Class::WordPrefix, base + 220 - 8 * i.min(15) as i64),
                _ => (Class::Substring, base - 10 * i.min(16) as i64),
            };
            if best.is_none_or(|m: Match| score > m.score) {
                best = Some(Match {
                    class,
                    score,
                    highlight: span(i, n),
                })
            }
        }
        best
    }

    #[test]
    fn boundaries_and_first_substring_preserve_exhaustive_scores() {
        for mut code in 0..4usize.pow(6) {
            let mut s = String::new();
            for _ in 0..6 {
                s.push(['a', 'b', 'A', ' '][code % 4]);
                code /= 4;
            }
            let field = Field::new(&s);
            for q in [
                "a", "b", "aa", "ab", "ba", "bb", "aba", "a b", " ", "aa ", "aab", "aababb",
            ] {
                let expected = exhaustive(&field, q);
                assert_eq!(field.contiguous(q), expected, "{s:?} {q:?}");
                let floor = 210 * q.len() as i64;
                let strong = |m: &Match| m.score >= floor;
                assert_eq!(
                    field.contiguous_above(q, floor).filter(strong),
                    expected.filter(strong)
                );
            }
        }
    }

    #[test]
    fn anchored_fuzzy_uses_dense_oracle_for_unique_paths() {
        for gap in 1..=15 {
            for first in ["a", "prefix-a", "x a"] {
                let s = format!("{first}{}bc{}", "x".repeat(gap), "z".repeat(48));
                let field = Field::new(&s);
                let actual = field.fuzzy(b"abc", true, false);
                let m = field.lower.len().min(64);
                let expected = field.align(field.lower.as_bytes(), m, b"abc", 3);
                if gap <= 8 {
                    let hit = actual.unwrap();
                    assert_eq!(Some((hit.score, hit.highlight)), expected)
                } else {
                    assert!(actual.is_none())
                }
            }
        }
    }
}
