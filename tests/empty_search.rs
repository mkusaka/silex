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

#[test]
fn fallback_prompt_preserves_quotes_and_order_without_network() {
    use silex::{Action, Launcher};
    let mut app = Launcher::new(std::path::PathBuf::new(), true);
    app.options.insert(
        "search.fallbacks".into(),
        serde_json::json!(["cmd:chat", "ql:gh"]),
    );
    let q = "zz_no_match \"test\"";
    let results = app.search(q, 2);
    assert_eq!(results.len(), 2);
    assert!(matches!(&results[0].action, Action::Ask(text) if text==q));
    assert_eq!(results[0].wire()["copy_text"], q);
    assert_eq!(results[1].key, "ql:gh");
    assert!(app.search("zz_no_match\nline2", 2).is_empty());
    app.options
        .insert("search.fallbacks".into(), serde_json::json!([]));
    assert!(app.search(q, 2).is_empty());
}
