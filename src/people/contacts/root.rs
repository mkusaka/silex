//! Root never reads a contact provider. Only an explicit native Contacts read
//! can populate this session-local index. A replacement retires every row key.
use super::{People, field, subtitle};
use serde_json::Value;
use silex::{Action, Row, agenda::source::Snapshot};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct RootContacts {
    source: Option<Arc<Snapshot>>,
    generation: u64,
    entries: Vec<Entry>,
}

struct Entry {
    card: Value,
    name: String,
    given: String,
    family: String,
    nick: String,
    org: String,
    job: String,
    emails: Vec<String>,
    phones: Vec<(String, String)>,
}

fn digits(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || (ch == '+' && out.is_empty()) {
            out.push(ch);
        }
    }
    if out == "+" {
        out.clear();
    }
    out
}

fn word_start(text: &str, term: &str) -> bool {
    text.match_indices(term)
        .any(|(at, _)| at == 0 || b" /\\-_.()[]{}:".contains(&text.as_bytes()[at - 1]))
}

impl Entry {
    fn new(card: Value, given: &str, family: &str) -> Self {
        let values = |key: &str| {
            card[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_lowercase)
        };
        Self {
            name: field(&card, "name").to_lowercase(),
            given: given.to_lowercase(),
            family: family.to_lowercase(),
            nick: field(&card, "nickname").to_lowercase(),
            org: field(&card, "organization").to_lowercase(),
            job: field(&card, "title").to_lowercase(),
            emails: values("emails").collect(),
            phones: values("phones")
                .map(|phone| {
                    let number = digits(&phone);
                    (phone, number)
                })
                .collect(),
            card,
        }
    }

    fn score(&self, term: &str, number: &str) -> Option<usize> {
        if self.name == term || self.given == term || self.family == term {
            Some(4000)
        } else if self.name.starts_with(term) {
            Some(3000)
        } else if word_start(&self.name, term) || word_start(&self.nick, term) {
            Some(2200)
        } else if self.org.starts_with(term)
            || self.emails.iter().any(|mail| mail.starts_with(term))
        {
            Some(1600)
        } else if self.name.contains(term)
            || self.org.contains(term)
            || self.job.contains(term)
            || self.emails.iter().any(|mail| mail.contains(term))
            || self
                .phones
                .iter()
                .any(|(raw, n)| raw.contains(term) || (!number.is_empty() && n.contains(number)))
        {
            Some(1000)
        } else {
            None
        }
    }
}

impl RootContacts {
    pub(crate) fn capture(&mut self, people: &People) {
        if people.mode != "contacts" {
            return;
        }
        let source = people.source.loaded.as_ref().filter(|source| {
            !people.demo
                && people.source.pending.is_none()
                && people.source.error.is_empty()
                && !people.source.editing
                && people.source.name == "System"
                && source.can_open_contact()
        });
        if let (Some(before), Some(after)) = (&self.source, source)
            && Arc::ptr_eq(before, after)
        {
            return;
        }
        if self.source.is_none() && source.is_none() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.source = None;
        self.entries.clear();
        let Some(source) = source else {
            return;
        };
        self.entries = source
            .native_contact_cards()
            .map(|(card, given, family)| Entry::new(card, given, family))
            .collect();
        self.source = Some(Arc::clone(source));
    }

    pub(crate) fn hits(&self, query: &str) -> Vec<Row> {
        let query = query.trim();
        if query.len() < 2 || self.entries.is_empty() {
            return vec![];
        }
        let lower = query.to_lowercase();
        let terms = lower
            .split_whitespace()
            .map(|word| (word, digits(word)))
            .collect::<Vec<_>>();
        let mut best = Vec::with_capacity(4);
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(score) = terms.iter().try_fold(0usize, |acc, (term, number)| {
                Some(acc + entry.score(term, number)?)
            }) else {
                continue;
            };
            let hit = (std::cmp::Reverse(score), &entry.name, index);
            let pos = best.partition_point(|old| *old < hit);
            if pos < 3 {
                best.insert(pos, hit);
                best.truncate(3);
            }
        }
        best.into_iter()
            .map(|(_, _, index)| {
                let card = &self.entries[index].card;
                let mut detail = subtitle(card);
                if detail.is_empty() {
                    detail = "Contact".into();
                }
                Row {
                    title: field(card, "name").to_owned(),
                    kind: "contact",
                    detail,
                    key: format!("contact:{}:{index}", self.generation),
                    action: Action::Mode("contacts".to_owned()),
                }
            })
            .collect()
    }

    fn resolve(&self, row: &Row) -> Option<&Value> {
        if row.kind != "contact" {
            return None;
        }
        let (generation, index) = row.key.strip_prefix("contact:")?.split_once(':')?;
        if generation.parse::<u64>().ok()? != self.generation {
            return None;
        }
        let card = &self.entries.get(index.parse::<usize>().ok()?)?.card;
        (field(card, "name") == row.title).then_some(card)
    }

    pub(crate) fn open(&self, row: &Row, people: &mut People) -> bool {
        let (Some(source), Some(card)) = (&self.source, self.resolve(row)) else {
            return false;
        };
        *people = People {
            mode: "contacts".into(),
            focus: true,
            query: field(card, "name").to_owned(),
            rows: vec![card.clone()],
            source: super::super::Source {
                loaded: Some(Arc::clone(source)),
                name: "System".into(),
                ..Default::default()
            },
            from_root: true,
            meeting_shared: people.meeting_shared,
            ..Default::default()
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn late_exact_match_beats_substrings_and_identifiers_are_session_local() {
        let mut cache = RootContacts::default();
        cache
            .entries
            .extend((0..1002).map(|n| Entry::new(json!({"name":format!("Prada {n}")}), "", "")));
        cache.entries.push(Entry::new(
            json!({"name":"Ada","identity":"hidden","organization":"Atlas"}),
            "",
            "",
        ));
        assert!(cache.hits(" a ").is_empty());
        let hits = cache.hits(" ADA ");
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].title, "Ada");
        assert_eq!(hits[1].title, "Prada 0");
        assert_eq!(hits[0].key, "contact:0:1002");
        assert_eq!(hits[0].wire()["copy_text"], "");
        assert!(cache.resolve(&hits[0]).is_some());
        cache.generation += 1;
        assert!(cache.resolve(&hits[0]).is_none());
        assert!(!cache.open(&hits[0], &mut People::default()));
    }

    #[test]
    fn structured_components_outrank_display_prefixes_without_guessing_from_word_order() {
        let cache = RootContacts {
            entries: vec![
                Entry::new(json!({"name":"Ada Studio"}), "", ""),
                Entry::new(json!({"name":"Lovelace, A."}), "Ada", "Lovelace"),
                Entry::new(json!({"name":"Dr. Example Ada"}), "", "Example"),
            ],
            ..Default::default()
        };
        let hits = cache.hits("ada");
        assert_eq!(
            hits.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["Lovelace, A.", "Ada Studio", "Dr. Example Ada"]
        );
        assert_eq!(cache.hits("example")[0].title, "Dr. Example Ada");
        assert!(!hits[0].wire().to_string().contains("Ada"));
    }

    #[test]
    fn every_term_must_match_and_only_supported_contact_fields_participate() {
        let cache = RootContacts {
            entries: vec![Entry::new(
                json!({"name":"Person","nickname":"Poppy","phones":["+1 (555) 555-0100"],"emails":["a@example.test"],"title":"Designer","addresses":["Private"]}),
                "",
                "",
            )],
            ..Default::default()
        };
        for q in ["pop 5550100", "EXAMPLE des", " +1555 "] {
            assert_eq!(cache.hits(q).len(), 1);
        }
        for q in ["person missing", "Private", " + "] {
            assert!(cache.hits(q).is_empty());
        }
    }
}
