//! The full ranking path is an oracle when the only pin is outside the catalog.
use silex::search::{Index, Item, Profile};

#[test]
fn empty_order_matches_full_ranking_for_hidden_and_scoped_items() {
    let index = Index(
        (0..160)
            .map(|i| {
                let tag = ["app", "file", "ql", "other"][i % 4];
                Item::new(format!("{tag}:{i}"), "Repeated")
            })
            .collect(),
    );
    let mut profile = Profile::default();
    for i in (0..160).step_by(3) {
        profile.hide(&index.0[i].id, true);
    }
    profile.set_alias("app:4", "first").unwrap();
    let mut oracle = profile.clone();
    oracle.pin("app:absent", 0);
    for scope in [None, Some("app"), Some("ql"), Some("file"), Some("unknown")] {
        for limit in [0, 1, 7, 80, usize::MAX] {
            assert_eq!(
                index.search_scoped("  \t", &profile, 10, limit, scope),
                index.search_scoped("", &oracle, 10, limit, scope)
            );
        }
    }
    profile.record("app:8", "example", 10);
    assert_eq!(index.search("", &profile, 10, 1), [8]);
    profile.pin("app:4", 0);
    assert_eq!(index.search("", &profile, 10, 2), [4, 8]);
}
