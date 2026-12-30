//! Offline catalog adapted from Switchblade v0.1.3. See docs/emoji.md.
pub mod combos;
pub mod favorites;
use std::{cmp::Reverse, sync::LazyLock};

struct Entry {
    symbol: &'static str,
    title: &'static str,
    lower: String,
    compact: String,
    keywords: &'static str,
    slang: &'static str,
    bonus: usize,
}

static CATALOG: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    include_str!("emoji.tsv")
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let mut parts = line.split('\t');
            let symbol = parts.next().unwrap_or_default();
            let title = parts.next().unwrap_or_default();
            let lower = title.to_lowercase();
            let compact = lower.replace([' ', '_', '-'], "");
            Entry {
                symbol,
                title,
                lower,
                compact,
                keywords: parts.next().unwrap_or_default(),
                slang: parts.next().unwrap_or_default(),
                // The first 190 entries and the final Unicode block are curated.
                bonus: if (190..1907).contains(&i) { 0 } else { 350 },
            }
        })
        .collect()
});

pub fn is_shortcode(query: &str) -> bool {
    let Some(t) = query.strip_prefix(':') else {
        return false;
    };
    let t = t.strip_suffix(':').unwrap_or(t);
    !t.is_empty()
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
}

fn one_edit(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    if a.len() > 24 || b.len() < 4 || a.len() - b.len() > 1 {
        return false;
    }
    let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) else {
        return true;
    };
    if a.len() > b.len() {
        return a[i + 1..] == b[i..];
    }
    a[i + 1..] == b[i + 1..]
        || (i + 1 < a.len() && a[i] == b[i + 1] && b[i] == a[i + 1] && a[i + 2..] == b[i + 2..])
}

fn subsequence(word: &str, q: &str) -> Option<usize> {
    let mut letters = word.bytes().enumerate();
    let mut query = q.bytes();
    let first = query.next()?;
    let (start, _) = letters.find(|&(_, b)| b == first)?;
    let mut end = start;
    for c in query {
        end = letters.find(|&(_, b)| b == c)?.0
    }
    Some(700 - 4 * start.min(45) - 6 * (end - start).min(40) - 2 * (word.len() - q.len()).min(30))
}

impl Entry {
    fn term(&self, q: &str, compact: bool) -> Option<usize> {
        if q == self.symbol || q == self.lower || (compact && q == self.compact) {
            return Some(10000);
        }
        if self.lower.starts_with(q) {
            return Some(6000 - self.lower.len().min(200));
        }
        if let Some(pos) = self.lower.find(q) {
            if let Some((start, _)) = self.lower.char_indices().find(|&(i, _)| {
                i > 0
                    && matches!(self.lower.as_bytes()[i - 1], b' ' | b'-')
                    && self.lower[i..].starts_with(q)
            }) {
                return Some(4000 - 4 * start.min(50));
            }
            return Some(2400 - 4 * pos.min(50));
        }
        if self.keywords.contains(q) {
            let mut score = 800;
            for word in self.keywords.split_ascii_whitespace() {
                if word == q {
                    return Some(1800);
                }
                if word.starts_with(q) {
                    score = 1400
                }
            }
            return Some(score);
        }
        let mut prefix = false;
        for word in self.slang.split_ascii_whitespace() {
            if word == q {
                return Some(440);
            }
            prefix |= q.len() >= 3 && word.starts_with(q);
        }
        if prefix {
            return Some(300);
        }
        (compact && self.compact.starts_with(q)).then_some(6000 - self.lower.len().min(200))
    }

    fn fallback(&self, q: &str) -> Option<usize> {
        let mut best = None;
        let mut typo = if one_edit(self.compact.as_bytes(), q.as_bytes()) {
            Some(480)
        } else {
            None
        };
        for (field, penalty) in [(self.lower.as_str(), 0usize), (self.keywords, 24)] {
            let mut start = 0;
            for word in field.split_ascii_whitespace() {
                if let Some(score) = subsequence(word, q) {
                    best = best.max(Some(score - penalty))
                } else if one_edit(word.as_bytes(), q.as_bytes()) {
                    typo = typo.max(Some(480 - 2 * start.min(50)));
                }
                start += word.len() + 1;
            }
        }
        best.or(typo)
    }

    fn row(&self) -> (String, String) {
        (self.title.to_owned(), self.symbol.to_owned())
    }
}

/// Return names and copyable glyphs in deterministic catalog order on ties.
pub fn search(query: &str, limit: usize) -> Vec<(String, String)> {
    if limit == 0 {
        return vec![];
    }
    let query = query.trim();
    if query.is_empty() {
        return CATALOG.iter().take(limit).map(Entry::row).collect();
    }
    if let Some(code) = query
        .strip_prefix("U+")
        .or_else(|| query.strip_prefix("u+"))
    {
        let Some(ch) = u32::from_str_radix(code, 16).ok().and_then(char::from_u32) else {
            return vec![];
        };
        let glyph = ch.to_string();
        return CATALOG
            .iter()
            .filter(|e| e.symbol.trim_end_matches('\u{fe0f}') == glyph)
            .take(limit)
            .map(Entry::row)
            .collect();
    }
    if !query.is_ascii()
        && let Some(hit) = CATALOG.iter().find(|e| e.symbol == query).or_else(|| {
            CATALOG.iter().find(|e| {
                e.symbol.trim_end_matches('\u{fe0f}') == query.trim_end_matches('\u{fe0f}')
            })
        })
    {
        return vec![hit.row()];
    }
    let lower = if is_shortcode(query) {
        query[1..].trim_end_matches(':')
    } else {
        query
    }
    .to_lowercase();
    let terms: Vec<_> = if matches!(lower.as_str(), "-1" | "--") {
        vec![lower.as_str()]
    } else {
        lower
            .split(|c: char| c.is_whitespace() || matches!(c, '_' | '-'))
            .filter(|t| !t.is_empty())
            .collect()
    };
    if terms.is_empty() {
        return vec![];
    }
    let mut hits = Vec::new();
    for (i, e) in CATALOG.iter().enumerate() {
        let score = terms
            .iter()
            .try_fold(0usize, |sum, t| Some(sum + e.term(t, terms.len() == 1)?));
        if let Some(score) = score {
            let bonus = if terms.len() > 1 && lower == e.lower {
                2000
            } else {
                0
            };
            hits.push((Reverse(score + bonus + e.bonus), i));
        }
    }
    if hits.is_empty() && terms.len() == 1 && (3..=32).contains(&lower.len()) && lower.is_ascii() {
        for (i, e) in CATALOG.iter().enumerate() {
            if let Some(score) = e.fallback(&lower) {
                hits.push((Reverse(score + e.bonus), i))
            }
        }
    }
    if hits.len() > limit {
        hits.select_nth_unstable(limit);
        hits.truncate(limit)
    }
    hits.sort_unstable();
    hits.into_iter().map(|(_, i)| CATALOG[i].row()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_catalog_and_limits() {
        let all = search("", usize::MAX);
        assert_eq!(all.len(), 1979);
        assert_eq!(
            all.iter()
                .map(|(_, s)| s)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            all.len()
        );
        assert!(
            all.iter()
                .all(|(name, s)| !name.is_empty() && !s.is_empty())
        );
        for q in ["", "face", "flag", "fire", "hand", "cat", "emoji"] {
            let full = search(q, usize::MAX);
            for n in 0..=6 {
                assert_eq!(search(q, n), full[..n.min(full.len())])
            }
        }
    }
    #[test]
    fn exact_and_developer_aliases() {
        let mut failures = vec![];
        for (query, symbol) in [
            ("fire", "🔥"),
            ("rocket", "🚀"),
            ("100", "💯"),
            ("eyes", "👀"),
            ("thumbs up", "👍"),
            ("pray", "🙏"),
            ("tada", "🎉"),
            ("party", "🎉"),
            ("bug", "🐛"),
            ("sparkle", "✨"),
            ("brain", "🧠"),
            ("coffee", "☕"),
            ("pizza", "🍕"),
            ("heart", "❤️"),
            ("check", "✅"),
            ("warning", "⚠️"),
            ("skull", "💀"),
            ("sob", "😭"),
            ("thinking", "🤔"),
            ("clap", "👏"),
            ("muscle", "💪"),
            ("cowboy", "🤠"),
            ("yeehaw", "🤠"),
            ("taco", "🌮"),
            ("unicorn", "🦄"),
            ("melting", "🫠"),
            ("thmb", "👍"),
            ("spkl", "✨"),
            ("rokt", "🚀"),
            ("cmd", "⌘"),
            ("emdash", "—"),
            ("neq", "≠"),
            ("micro", "μ"),
            ("deg", "°"),
            ("bllt", "•"),
            ("inf", "∞"),
            ("lgtm", "👍"),
            ("rokcet", "🚀"),
            ("thumsb", "👍"),
            ("laff", "😂"),
            (":-1:", "👎"),
            (":--:", "—"),
            (":thumbs--down:", "👎"),
            (":thumbs_up:", "👍"),
            (":THUMBSUP", "👍"),
            ("👩‍💻", "👩‍💻"),
            ("U+1F525", "🔥"),
            ("❤", "❤️"),
            ("flag japan", "🇯🇵"),
        ] {
            let hits = search(query, 1);
            if hits.first().map(|(_, s)| s.as_str()) != Some(symbol) {
                failures.push((query, hits))
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
    #[test]
    fn multi_term_slang_and_exclusions() {
        for (q, s) in [
            ("mind blown", "🤯"),
            ("touch grass", "🌱"),
            ("dumpster fire", "🔥"),
            ("coder", "🧑‍💻"),
            ("lgtm", "✅"),
            ("ship it", "🚀"),
            ("cozy", "🍵"),
        ] {
            assert!(search(q, 32).iter().any(|(_, symbol)| symbol == s), "{q}")
        }
        for q in ["fire pizza", "zzzzzz", ":-:", "U+110000"] {
            assert!(search(q, 10).is_empty(), "{q}")
        }
        assert!(!is_shortcode(":"));
        assert!(!is_shortcode(":fire ball"));
        assert!(is_shortcode(":thumbs-up"));
    }
}
