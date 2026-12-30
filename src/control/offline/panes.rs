//! Root settings deep links deliberately use stricter matching than commands.
use super::*;

fn qualifier(term: &str) -> bool {
    matches!(
        term,
        "setting" | "settings" | "pref" | "prefs" | "preference" | "preferences" | "switchblade"
    )
}
fn boundary(m: Match) -> bool {
    matches!(
        m.class,
        Class::Exact | Class::PrefixWord | Class::Prefix | Class::WholeWord | Class::WordPrefix
    )
}

fn lexical(entry: &Entry, specific: &[&str], length: usize, qualified: bool) -> Option<i64> {
    let mut total = 0;
    let mut title_hit = false;
    let mut strong = false;
    for term in specific {
        let mut best = entry.field.contiguous(term);
        title_hit |= best.is_some();
        strong |= best.is_some_and(boundary);
        for keyword in &entry.keywords {
            if let Some(m) = keyword
                .contiguous(term)
                .filter(|m| qualified || boundary(*m))
                .map(weight)
                && best.is_none_or(|prev| m.score > prev.score)
            {
                best = Some(m);
            }
        }
        total += best?.score;
    }
    if !qualified {
        if specific.len() == 1 {
            return strong.then_some(total * 80 / 100);
        }
        if !title_hit && length < 7 {
            return None;
        }
    }
    Some(total)
}

pub(super) fn rank(out: &mut Ranked, terms: &[&str], q: &str, floor: i64) {
    if q.len() < 4 || q.contains(['.', '/']) {
        return;
    }
    let specific: Vec<_> = terms.iter().copied().filter(|t| !qualifier(t)).collect();
    let length = specific.iter().map(|t| t.len()).sum::<usize>();
    let qualified = specific.len() != terms.len();
    let (min, cap) = if qualified {
        (2, 4)
    } else if specific.len() > 1 {
        (5, 3)
    } else {
        (4, 2)
    };
    if length < min {
        return;
    }
    let named = terms.contains(&"switchblade");
    let prior = if named {
        1120
    } else if qualified {
        1020
    } else {
        940
    };
    let bonus: i64 = terms
        .iter()
        .filter(|t| qualifier(t))
        .map(|&t| {
            let percent = if t == "switchblade" {
                75
            } else if named {
                60
            } else {
                49
            };
            (570 + 330 * t.len() as i64) * percent / 100
        })
        .sum();
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    let entries = ENTRIES.get_or_init(|| catalog(include_str!("settings.tsv")));
    let mut hits = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        if let Some(base) = lexical(entry, &specific, length, qualified)
            && base + bonus >= floor
        {
            let lex = base + bonus;
            hits.push((
                rank_key(3, prior + lex, lex, 0, 32000 - i as u16),
                entry.row(),
            ));
        }
    }
    hits.sort_by_key(|s| std::cmp::Reverse(s.0));
    out.extend(hits.into_iter().take(cap));
}
