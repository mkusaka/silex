//! Differential tests use only the public search surface. No system locale,
//! time, installed application or profile is required.
use silex::search::{Catalog, Field, Index, Item, Profile};

fn filler(n: usize) -> Index {
    Index(
        (0..n)
            .map(|i| Item::new(format!("app:{i}"), &format!("Document {i}")))
            .collect(),
    )
}

fn same(
    catalog: &Catalog,
    profile: &Profile,
    query: &str,
    scope: Option<&str>,
    limit: usize,
    now: i64,
) -> Vec<usize> {
    // Calling Index explicitly bypasses Catalog's snapshot even when warm.
    let expected = Index::search_scoped(catalog, query, profile, now, limit, scope);
    let actual = catalog.search_scoped(query, profile, now, limit, scope);
    assert_eq!(
        actual, expected,
        "query={query:?}, scope={scope:?}, limit={limit}, now={now}"
    );
    actual
}

#[test]
fn multilingual_titles_match_even_without_title_rejections() {
    let mut original = filler(2048);
    let titles = [
        "東京メモ",
        "京都 画像",
        "한국어 사전",
        "中文编辑器",
        "İstanbul",
        "i\u{307}stanbul",
        "Καλημέρα ΚΟΣΜΟΣ",
        "Москва",
        "ß Straße",
        "Ångström",
        "e\u{301}cole",
        "École",
        "العربية",
        "שלום",
        "हिन्दी",
        "👩‍💻 開発",
        "🇯🇵",
        "🔎 Search",
        "A_7.β",
        "Editor",
        "OpenCode",
        "7-Zip",
        "東 京",
        "Δοκιμή",
        "Æther",
        "𐐀𐐁",
    ];
    for (i, title) in titles.iter().enumerate() {
        original.0.push(Item::new(format!("app:locale-{i}"), title));
    }
    original.0.push(Item::new(
        "app:past-mask",
        &format!("{}東京", "x".repeat(80)),
    ));
    let catalog = Catalog::from(original);
    // An empty secondary field can never match. It forces the plain index
    // to evaluate the title instead of relying on title-only summary masks.
    let mut exhaustive = Index(catalog.0.clone());
    for row in &mut exhaustive.0 {
        row.keywords.push(Field::new(""));
    }
    let profile = Profile::default();
    let mut queries = std::collections::BTreeSet::from([
        "e",
        "ed",
        "edtr",
        "DEITOR",
        "dEitoR",
        "78",
        "oc",
        "東京",
        "東 京",
        "京",
        "京メ",
        "イ",
        "Å",
        "i",
        "I",
        "İ",
        "i\u{307}",
        "κόσμος",
        "ΟΣ",
        "SS",
        "strasse",
        "\u{3000}東京\u{3000}",
        "🔎 s",
        "\u{301}",
        "\u{200d}",
        "👩‍💻",
        "東京\tメモ",
        "_7",
        "7 z",
        "𐐨",
    ]);
    for title in titles {
        for (i, _) in title.char_indices() {
            queries.extend([&title[..i], &title[i..]]);
        }
    }
    for query in queries {
        let ranked = same(&catalog, &profile, query, None, usize::MAX, 0);
        assert_eq!(
            ranked,
            exhaustive.search(query, &profile, 0, usize::MAX),
            "{query:?}"
        );
    }
    for (i, title) in titles.iter().enumerate() {
        assert!(
            catalog
                .search(title, &profile, 0, usize::MAX)
                .contains(&(2048 + i)),
            "{title:?}"
        );
    }
}

#[test]
fn aliases_usage_and_hidden_rows_are_never_snapshotted() {
    let catalog = Catalog::from(filler(2050));
    let mut p = Profile::from_tsv(
        "U\tapp:4\t123\nA\t東京\tapp:3\t123\nS\tapp:42\t1000000\t123\nU\tbad\tnan\n",
        "P\tapp:4\t1\nP\tapp:4\t2\nX\tapp:3\nA\t東京駅\tapp:3\nA\t東京\tapp:4\nA\t東京\tapp:5\nA\tghost\tapp:absent\n",
    );
    // Replaying a file transfers an alias to its last owner. Interactive
    // edits still reject a duplicate until that owner clears it.
    assert!(!p.aliases().contains_key("app:4"));
    assert_eq!(p.aliases()["app:5"], "東京");
    assert_eq!(same(&catalog, &p, "東", None, 10, 123), [5]);
    assert_eq!(same(&catalog, &p, "東京", None, 10, 123), [5]);
    p.hide("app:3", false);
    assert_eq!(same(&catalog, &p, " 東京 ", Some("app"), 10, 123), [5, 3]);
    assert!(same(&catalog, &p, "東京", Some("command"), 10, 123).is_empty());
    assert!(p.set_alias("app:4", "東京").is_err());
    p.set_alias("app:5", "").unwrap();
    p.set_alias("app:8", "東京").unwrap();
    assert!(p.set_alias("app:9", "東京").is_err());
    p.set_alias("app:11", "  İZ  ").unwrap();
    assert_eq!(same(&catalog, &p, "i\u{307}z", None, 10, 123), [11]);
    assert_eq!(same(&catalog, &p, "東京", None, 10, 123), [8, 3]);
    for _ in 0..5 {
        p.record("app:3", "東京", 123);
    }
    p.hide("app:8", true);
    assert_eq!(same(&catalog, &p, "東京", None, 1, 123), [3]);
    p.unpin("app:4");
    p.pin("app:2049", 0);
    for now in [i64::MIN, 123, i64::MAX] {
        for query in ["", "\u{3000}", "東京", "document 4", "ghost", "dcomuent"] {
            same(&catalog, &p, query, None, 12, now);
        }
    }
    p.reset_usage();
    p.set_alias("app:3", "").unwrap();
    assert!(same(&catalog, &p, "東京", None, 10, 0).is_empty());
    assert_eq!(same(&catalog, &p, "", None, 1, 0), [2049]);
}

#[test]
fn edits_that_preserve_size_or_cross_the_snapshot_boundary() {
    let mut catalog = Catalog::from(filler(2047));
    let p = Profile::default();
    let check = |c: &Catalog| {
        for (q, scope) in [
            ("editor", None),
            ("editor", Some("app")),
            ("editoz", None),
            ("東京", Some("file")),
            ("work/", None),
            ("電卓", None),
            ("β", None),
            ("長文", Some("command")),
            ("doc 9", None),
            ("zz-no-hit", None),
        ] {
            same(c, &p, q, scope, 11, 0);
        }
    };
    check(&catalog);
    catalog.0.push(Item::new("app:first", "Editor"));
    check(&catalog);
    catalog.0[2047] = Item::new("file:work/東京.txt", "東京.txt");
    check(&catalog);
    catalog.0[42].keywords.push(Field::new("電卓"));
    catalog.0[1024].alternatives.push(Field::new("β"));
    catalog.0[0] = Item::new("command:long", "長文");
    check(&catalog);
    catalog.0[42].keywords.clear();
    catalog.0[1024].alternatives.clear();
    catalog.0[0].title = Field::new("Editor");
    catalog.0.rotate_left(31);
    check(&catalog);
    catalog.0.swap_remove(21);
    check(&catalog);
    catalog.0.insert(0, Item::new("app:new", "Editor"));
    check(&catalog);
    *catalog = filler(2048);
    check(&catalog);
    assert!(catalog.search("editor", &p, 0, 1).is_empty());
}

#[test]
fn simultaneous_first_queries_do_not_share_profile_state() {
    let catalog = Catalog::from(filler(2300));
    let gate = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for n in 0..4 {
            let (gate, catalog) = (&gate, &catalog);
            scope.spawn(move || {
                let mut p = Profile::default();
                p.set_alias(&format!("app:{n}"), "共通").unwrap();
                p.hide(&format!("app:{}", (n + 1) % 4), true);
                gate.wait();
                assert_eq!(catalog.search("共通", &p, 0, 10), [n]);
                same(catalog, &p, "document 1", Some("app"), 10, 0);
            });
        }
    });
}

#[test]
fn seeded_edit_sequence_preserves_every_page() {
    let mut catalog = Catalog::from(filler(2060));
    let mut profile = Profile::default();
    let mut seed = 0xacd2_410b_c6f9_8269u64;
    let mut next = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % limit as u64) as usize
    };
    let names = [
        "Calculator",
        "コマンド",
        "検索",
        "مفكرة",
        "கோப்பு",
        "Straße",
        "αβ",
        "ALPHA Beta",
        "🔭",
        "İzmir",
        "Edtior",
        "Document 98",
        "A\u{301}",
        "ǰ",
    ];
    let queries = [
        "Edtr",
        "Editor",
        "コマ",
        "検索",
        "Stra",
        "αβ",
        "🔭",
        "i\u{307}z",
        "d 98",
        "مف",
        "zqx",
        "",
        "カ",
        "a b",
    ];
    for step in 0..192 {
        let position = next(catalog.0.len());
        let id = catalog.0[position].id.clone();
        let title = names[next(names.len())];
        match next(10) {
            0 => catalog.0[position].title = Field::new(title),
            1 => catalog.0[position].keywords.push(Field::new(title)),
            2 => catalog.0[position].alternatives.push(Field::new(title)),
            3 => {
                catalog.0.swap_remove(position);
                catalog.0.push(Item::new(format!("command:{step}"), title));
            }
            4 => {
                let other = next(catalog.0.len());
                catalog.0.swap(position, other);
            }
            5 if title.to_lowercase().len() > 16 => {
                let before = profile.aliases().clone();
                assert!(profile.set_alias(&id, title).is_err());
                assert_eq!(&before, profile.aliases());
            }
            5 => {
                let folded = title.to_lowercase();
                if let Some(owner) = profile
                    .aliases()
                    .iter()
                    .find_map(|(key, alias)| (alias == &folded).then(|| key.clone()))
                {
                    profile.set_alias(&owner, "").unwrap();
                }
                profile.set_alias(&id, title).unwrap();
            }
            6 => profile.hide(&id, true),
            7 => profile.record(&id, title, step),
            8 => profile.pin(&id, next(8)),
            _ => catalog.0[position].running = !catalog.0[position].running,
        }
        same(&catalog, &profile, title, None, usize::MAX, step);
        let query = queries[next(queries.len())];
        let scope = [None, Some("app"), Some("command"), Some("missing")][next(4)];
        let limit = [0, 1, 7, 32, usize::MAX][next(5)];
        same(&catalog, &profile, query, scope, limit, step);
    }
}

#[test]
fn tied_results_after_position_saturation_follow_current_order() {
    let first = u16::MAX as usize;
    let mut catalog = Catalog::from(filler(first + 32));
    for item in &mut catalog.0[first..] {
        item.title = Field::new("同点");
    }
    let mut p = Profile::default();
    let expected: Vec<_> = (first..first + 8).collect();
    assert_eq!(same(&catalog, &p, "同点", None, 8, 0), expected);
    catalog.0[first..].reverse();
    catalog.0.swap(1, first);
    p.hide(&catalog.0[first + 1].id, true);
    let actual = same(&catalog, &p, "同点", None, 8, 0);
    assert_eq!(actual[0], 1);
    assert!(actual[1..].iter().copied().eq(first + 2..first + 9));
}
