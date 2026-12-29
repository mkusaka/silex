//! Reference expectations adapted from Switchblade v0.1.3 matcher_tests,
//! search_tests, usage_tests and aliases_tests. Paths are synthetic.
use super::*;

#[test]
fn lexical_receipts() {
    for (raw, q, file, expected, bits) in [
        ("run", "run", false, Class::Exact, 7),
        (
            "OpenCode (Desktop)",
            "desk",
            false,
            Class::WordPrefix,
            15 << 10,
        ),
        (
            "Visual Studio Code",
            "vsc",
            false,
            Class::Acronym,
            1 | 1 << 7 | 1 << 14,
        ),
        ("shell_mac.m", "smac", true, Class::TightFuzzy, 1 | 7 << 6),
        ("Safari", "safr", false, Class::TightFuzzy, 7 | 1 << 4),
        ("Firefox", "ff", false, Class::LooseFuzzy, 17),
        ("Firefox", "ffx", false, Class::LooseFuzzy, 81),
        ("Thunderbird", "tb", false, Class::LooseFuzzy, 129),
        (
            "Adobe Photoshop",
            "ps",
            false,
            Class::LooseFuzzy,
            1 << 6 | 1 << 11,
        ),
    ] {
        let m = Field::new(raw).full(q, file, !file).unwrap();
        assert_eq!((m.class, m.highlight), (expected, bits), "{raw}");
    }
    assert_eq!(Field::new("run").contiguous("run").unwrap().score, 1560);
    for (raw, q) in [
        ("Font Info", "ff"),
        ("Font Book", "fk"),
        ("About This Mac", "smac"),
        ("Fictionalstuff", "ff"),
    ] {
        assert!(
            Field::new(raw)
                .full(q, false, true)
                .is_none_or(|m| m.score < 210 * q.len() as i64),
            "{raw} {:?}",
            Field::new(raw).full(q, false, true)
        );
    }
}

#[test]
fn typo_gates() {
    assert_eq!(
        Field::new("OpenCode (Desktop)")
            .typo("opnecode")
            .unwrap()
            .class,
        Class::Swap
    );
    assert_eq!(
        Field::new("Safari").typo("safri").unwrap().class,
        Class::Typo
    );
    assert!(Field::new("Safari").typo("saf").is_none());
    assert_eq!(rank("opnecode", &["OpenCode".into(), "Notes".into()]), [0]);
}

#[test]
fn path_and_fuzzy() {
    let mut idx = FileIndex::default();
    for (path, d) in [
        ("open-source/switchblade/src/main.blood", 4),
        ("open-source/switchblade/README.md", 2),
        ("docs/archive/deep/folder/switchblade_notes.md", 5),
        ("open-source/switchblade/libs/ui/mac/shell_mac.m", 5),
    ] {
        idx.insert(path, d)
    }
    let p = Profile::default();
    for q in [
        "smac",
        "libs smac",
        "smac libs",
        "switchblade smac",
        "smac switchblade",
        "switchblade shell_mac.m",
        "u smac",
    ] {
        let r = idx.search(q, false, 0, 5, &p);
        assert!(r.paths[0].ends_with("shell_mac.m"), "{q}");
        if q.contains("smac") {
            assert!((1..=250).contains(&r.fuzzy_rows))
        }
    }
    let r = idx.search("switchblade", true, 0, 10, &p);
    assert_eq!(r.paths.len(), 4);
    assert!(r.paths[0].ends_with("switchblade_notes.md"));
    assert_eq!(
        idx.search("switchblade main", false, 0, 5, &p).paths.len(),
        1
    );
    assert!(
        idx.search("nonexistent smac", false, 0, 5, &p)
            .paths
            .is_empty()
    );
    assert!(idx.search("mac", false, 1, 10, &p).paths[0].ends_with("shell_mac.m"));
    assert!(idx.remove("open-source/switchblade/libs/ui/mac/shell_mac.m"));
    assert!(!idx.remove("open-source/switchblade/libs/ui/mac/shell_mac.m"));
}

#[test]
fn root_path_gating() {
    let mut idx = FileIndex::default();
    idx.insert("notes/ocr_capture.txt", 2);
    idx.insert("code/ocr-service/docs/README.md", 4);
    idx.insert("code/ui/mac/guide.md", 4);
    let p = Profile::default();
    assert_eq!(
        idx.search("ocr", false, 1, 10, &p).paths,
        ["notes/ocr_capture.txt"]
    );
    assert!(idx.search("mac", false, 1, 10, &p).paths.is_empty());
    for (q, scope) in [("mac", true), ("ui/mac", false)] {
        assert_eq!(
            idx.search(q, scope, 1, 10, &p).paths,
            ["code/ui/mac/guide.md"]
        )
    }
}

#[test]
fn file_bound_and_hidden() {
    let mut idx = FileIndex::default();
    for i in 0..400 {
        idx.insert(&format!("shell_mac_{i}"), 1)
    }
    let mut p = Profile::default();
    p.hide("file:shell_mac_0", true);
    let r = idx.search("smac", false, 0, 10, &p);
    assert_eq!(r.fuzzy_rows, 250);
    assert_eq!(r.paths.len(), 10);
    assert_eq!(r.paths[0], "shell_mac_1");
    assert_eq!(idx.search("smac", false, 3, 10, &p).fuzzy_rows, 0);
}

#[test]
fn usage_and_overrides() {
    let mut p = Profile::from_tsv("S\tquicklink:test\t1000\t0\nU\tbad\toops\n", "K\tcustom\n");
    assert!((p.global_score("ql:test", 0) - 1.).abs() < 0.001);
    let a = "app:A";
    let b = "app:B";
    p.record(a, "Te", 0);
    p.record(a, "te", 0);
    assert_eq!(p.global_score(a, 864000), 1.);
    assert!(p.boosts(a, "te", 0).2);
    p.record(b, "te", 0);
    assert!(!p.boosts(a, "te", 0).2);
    p.pin(b, 0);
    p.set_alias(a, "  GT ").unwrap();
    assert!(p.set_alias(b, "gt").is_err());
    p.record("cmd:a\tb\nc", "sa", 42);
    let restored = Profile::from_tsv(&p.usage_tsv(), &p.overrides_tsv());
    assert_eq!(restored.usage_tsv(), p.usage_tsv());
    assert_eq!(restored.overrides_tsv(), p.overrides_tsv());
    let idx = Index(vec![Item::new(a, "Ghostty"), Item::new(b, "GT")]);
    assert_eq!(idx.search("", &restored, 0, 2), [1, 0]);
    assert_eq!(idx.search("gt", &restored, 0, 2), [0, 1]);
    p.hide(a, true);
    assert_eq!(idx.search("GT", &p, 0, 2), [1]);
}

#[test]
fn multibyte_extremes() {
    for n in 0..80 {
        let s = format!("{}İ東京☀️", "a".repeat(n));
        assert!(Field::new(&s).contiguous("東京").is_some());
        assert_eq!(rank("東京", &[s]), [0]);
    }
    for t in 1..=15 {
        assert!(
            rank_key(t, i64::MIN, 0, 0, 0)
                > rank_key(t - 1, i64::MAX, i64::MAX, i64::MAX, u16::MAX)
        );
    }
}

#[test]
fn top_k_matches_full_sort() {
    let idx = Index(
        (0..80)
            .map(|n| Item::new(format!("app:{n}"), &format!("Editor {}", n % 7)))
            .collect(),
    );
    let p = Profile::default();
    for q in ["", "edi", "editor 4", "ED", "dit", "unknown"] {
        let all = idx.search(q, &p, 0, 100);
        for k in 0..=all.len() {
            assert_eq!(idx.search(q, &p, 0, k), &all[..k])
        }
    }
}

#[test]
fn mixed_catalog_scope() {
    let idx = Index(vec![
        Item::new("app:mac", "Mac"),
        Item::new("file:code/mac/notes.md", "notes.md"),
        Item::new("file:code/project/shell_mac.m", "shell_mac.m"),
    ]);
    let p = Profile::default();
    assert_eq!(idx.search_scoped("mac", &p, 0, 5, Some("file")), [2, 1]);
    assert_eq!(idx.search("mac", &p, 0, 5), [0, 2]);
    assert_eq!(idx.search("project smac", &p, 0, 5), [2]);
    assert_eq!(idx.search_scoped("mac", &p, 0, 5, Some("app")), [0]);
}
