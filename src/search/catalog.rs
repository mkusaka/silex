//! Repeated search over a mutable launcher catalog. The public Index tuple
//! remains available to callers that want a single pass with no cache.
use super::{Index, Profile};
use std::{
    ops::{Deref, DerefMut},
    sync::OnceLock,
};

/// Caches two rejection masks per row for repeated nonempty searches.
/// Any mutable access invalidates the entire snapshot before returning.
#[derive(Debug, Default)]
pub struct Catalog {
    index: Index,
    filters: OnceLock<Vec<(u64, u64)>>,
}

impl From<Index> for Catalog {
    fn from(index: Index) -> Self {
        Self {
            index,
            filters: OnceLock::new(),
        }
    }
}

impl Deref for Catalog {
    type Target = Index;
    fn deref(&self) -> &Index {
        &self.index
    }
}

impl DerefMut for Catalog {
    fn deref_mut(&mut self) -> &mut Index {
        self.filters.take();
        &mut self.index
    }
}

impl Catalog {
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
        self.search_map(query, profile, now, limit, kind, |i, _, _| i)
    }

    /// Apply the same cached rejection filters to both desktop and CLI queries.
    pub(crate) fn search_map<T>(
        &self,
        query: &str,
        profile: &Profile,
        now: i64,
        limit: usize,
        kind: Option<&str>,
        map: impl Fn(usize, u64, u64) -> T,
    ) -> Vec<T> {
        let filters: &[(u64, u64)] =
            if limit == 0 || self.index.0.len() < 2048 || query.trim().is_empty() {
                &[]
            } else {
                self.filters.get_or_init(|| {
                    self.index
                        .0
                        .iter()
                        .map(|item| {
                            if item.file.is_some() {
                                // Paths are searched independently of the display title.
                                return (u64::MAX, u64::MAX);
                            }
                            // Every required bit supplied by any field survives OR.
                            // Bits from unrelated fields may admit extra candidates,
                            // but scoring still checks each term in a single field.
                            item.keywords.iter().chain(&item.alternatives).fold(
                                (item.title.mask, item.title.pairs),
                                |(mask, pairs), field| (mask | field.mask, pairs | field.pairs),
                            )
                        })
                        .collect()
                })
            };
        self.index
            .ranked_masks(query, profile, now, limit, (kind, filters), map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Field, Item};

    #[test]
    fn projected_rank_keys_follow_the_same_item_and_mask_across_page_limits() {
        let items = (0..2100)
            .map(|i| Item::new(format!("app:{i}"), &format!("Daily Tool {i}")))
            .collect();
        let catalog = Catalog::from(Index(items));
        let mut profile = Profile::default();
        profile.set_alias("app:2099", "daily").unwrap();
        for query in ["daily", "tool 22", "da", ""] {
            let expected =
                catalog
                    .index
                    .ranked_masks(query, &profile, 0, 50, (None, &[]), |i, key, mask| {
                        (i, key, mask)
                    });
            for limit in [0, 1, 3, 50] {
                let actual = catalog.search_map(query, &profile, 0, limit, None, |i, key, mask| {
                    (i, key, mask)
                });
                assert_eq!(actual, &expected[..expected.len().min(limit)]);
                assert!(actual.windows(2).all(|pair| pair[0].1 >= pair[1].1));
            }
        }
    }

    #[test]
    fn metadata_masks_reject_impossible_terms_and_preserve_mixed_field_hits() {
        let mut items = Vec::new();
        for i in 0..2100 {
            let mut item = Item::new(format!("app:{i}"), "Daily Planner");
            item.keywords
                .push(Field::new(if i % 2 == 0 { "café" } else { "toolbox" }));
            item.alternatives.push(Field::new(if i % 3 == 0 {
                "東京駅"
            } else {
                "OfficeSuite"
            }));
            items.push(item);
        }
        let catalog = Catalog::from(Index(items));
        let mut profile = Profile::default();
        profile.set_alias("app:2", "zzz").unwrap();
        for query in [
            "caf",
            "fé",
            "東",
            "東京駅",
            "daily 東京",
            "café 東京駅",
            "daily suite box",
            "planner café",
            "suite",
            "fice",
            "os",
            "zs",
            "z",
            "p",
            "d",
            "zzz",
            "officesute",
        ] {
            let expected = catalog.index.search(query, &profile, 0, 12);
            assert_eq!(catalog.search(query, &profile, 0, 12), expected, "{query}");
        }
        let masks = catalog.search_map("daily 東京", &profile, 0, 12, None, |_, _, mask| mask);
        assert_eq!(masks, [31; 12]);
        let z = super::super::files::mask("z");
        assert!(
            catalog
                .filters
                .get()
                .unwrap()
                .iter()
                .all(|(mask, _)| mask & z == 0)
        );
    }

    #[test]
    fn snapshots_follow_mutations_and_profile_edits() {
        let mut catalog = Catalog::from(Index(
            (0..2300)
                .map(|i| Item::new(format!("app:{i}"), &format!("Document {i}")))
                .collect(),
        ));
        let mut p = Profile::default();
        assert_eq!(catalog.search("", &p, 0, 1), [0]);
        assert!(catalog.filters.get().is_none());
        assert!(catalog.search("editor", &p, 0, 10).is_empty());
        assert!(catalog.filters.get().is_some());
        catalog.0[23].title = Field::new("Editor");
        assert!(catalog.filters.get().is_none());
        assert_eq!(catalog.search("edtr", &p, 0, 10), [23]);
        catalog.0[42].keywords.push(Field::new("keyboard"));
        catalog.0[111].alternatives.push(Field::new("Keyboard"));
        catalog.0.push(Item::new("file:work/東京.txt", "東京.txt"));
        catalog.0.push(Item::new("app:foo", "東京"));
        catalog.0.swap_remove(0);
        catalog.0.reverse();
        p.record("app:foo", "東京", 1234);
        p.set_alias("app:9", "unrelated").unwrap();
        for hidden in [false, true] {
            p.hide("app:23", hidden);
            for q in [
                "e",
                "ed",
                "edtr",
                "editoz",
                "keyboard",
                "東京",
                "unrel",
                "document 9",
                "work/",
                "absent",
            ] {
                for scope in [None, Some("file"), Some("app")] {
                    let expected = catalog.index.search_scoped(q, &p, 1234, 12, scope);
                    assert_eq!(
                        catalog.search_scoped(q, &p, 1234, 12, scope),
                        expected,
                        "{q} {scope:?}"
                    );
                }
            }
        }
    }
}
