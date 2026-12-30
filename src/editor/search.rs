use super::Entry;
use silex::search::Field;
use std::cmp::Reverse;

/// Match the two collection views independently. Quicklinks use a single
/// literal query. Snippets match all name terms or the literal body phrase.
pub(super) fn filter(entries: &[Entry], text: &str, links: bool) -> Vec<usize> {
    let query = text.trim().to_lowercase();
    if query.is_empty() {
        return (0..entries.len()).collect();
    }
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut hits = Vec::new();
    for (index, (key, title, body)) in entries.iter().enumerate() {
        let key = key.to_lowercase();
        let score = if key == query {
            100_000
        } else if links {
            if !key.contains(&query)
                && !title.to_lowercase().contains(&query)
                && !body.to_lowercase().contains(&query)
            {
                continue;
            }
            1
        } else if key.starts_with(&query) {
            90_000 - key.len() as i64
        } else {
            let name = Field::new(title);
            let score = terms.iter().try_fold(0i64, |sum, term| {
                name.full(term, false, false)
                    .filter(|m| m.score > 0)
                    .map(|m| sum + m.score)
            });
            if let Some(n) = score {
                50_000 + n
            } else if body.to_lowercase().contains(&query) {
                1_000
            } else {
                continue;
            }
        };
        hits.push((Reverse(score), index));
    }
    hits.sort_unstable();
    hits.into_iter().map(|(_, i)| i).collect()
}

#[test]
fn snippets_prioritize_keyword_then_prefix_length_then_name_then_content() {
    let rows = [
        (";other", "Mail", "standup body"),
        (";standup123", "Long", ""),
        (";short", "Standup Note", ""),
        (";standup", "Exact", ""),
        (";standup1", "Short", ""),
    ]
    .map(|(k, t, b)| (k.into(), t.into(), b.into()));
    assert_eq!(filter(&rows, "  ;STANDUP  ", false), [3, 4, 1]);
    assert_eq!(filter(&rows, "standup", false), [2, 0]);
    assert_eq!(filter(&rows, "note stand", false), [2]);
    assert!(filter(&rows, "mail standup", false).is_empty());
}

#[test]
fn links_promote_exact_keywords_then_preserve_literal_matching_order() {
    let rows = [
        ("other", "Team Board", "https://example.test/"),
        ("board", "Projects", "https://example.test/"),
        ("files", "Documents", "https://example.test/board"),
    ]
    .map(|(k, t, b)| (k.into(), t.into(), b.into()));
    assert_eq!(filter(&rows, " board ", true), [1, 0, 2]);
    assert_eq!(filter(&rows, "Team Board", true), [0]);
    assert!(filter(&rows, "Board Team", true).is_empty());
    assert_eq!(filter(&rows, " ", true), [0, 1, 2]);
}
