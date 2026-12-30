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

const APPS: [&str; 7] = [
    "Fictional Editor",
    "Fictional Edit",
    "FictionalEd",
    "My Fictional Editor",
    "Fictional",
    "Fictional Stuff",
    "FictEdit",
];
const CASES: [(&str, &[usize]); 5] = [
    ("fictional", &[4, 2, 1, 5, 0, 3]),
    ("fict edit", &[6, 1, 0, 3]),
    ("fictedit", &[6, 1, 0, 3]),
    ("ficitonal", &[4, 2, 1, 5, 0]),
    ("fied", &[6, 2, 1, 0, 3]),
];

#[test]
fn upstream_application_order() {
    let apps = APPS.map(String::from);
    for (q, expected) in CASES {
        assert_eq!(rank(q, &apps), expected, "{q}");
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "set SILEX_REFERENCE to the Linux Switchblade v0.1.3 executable"]
fn live_upstream_application_order() {
    use std::{env, fs, process::Command};
    let reference = env::var_os("SILEX_REFERENCE").expect("SILEX_REFERENCE");
    let home = env::temp_dir().join(format!("silex-diff-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(home.clone());
    let data = home.join("data");
    let dir = data.join("applications");
    fs::create_dir_all(&dir).unwrap();
    for app in APPS {
        fs::write(
            dir.join(format!("{app}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={app}\nExec=true\nIcon=terminal\n"),
        )
        .unwrap();
    }
    for (q, expected) in CASES {
        let run = Command::new(&reference)
            .env("SWITCHBLADE_HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .env("XDG_DATA_DIRS", &data)
            .args(["--demo", "--explain", q])
            .output()
            .unwrap();
        assert!(run.status.success());
        // Parse only fixture rows. Never include the host's catalog or paths in output.
        let mut actual = Vec::new();
        for bytes in [&run.stdout, &run.stderr] {
            for line in String::from_utf8_lossy(bytes).lines() {
                if let Some((row, _)) = line.split_once(" Application ")
                    && let Some((_, title)) = row.trim().split_once(' ')
                    && let Some(i) = APPS.iter().position(|&a| a == title.trim())
                {
                    actual.push(i)
                }
            }
        }
        assert_eq!(actual, expected, "reference {q}");
        assert_eq!(rank(q, &APPS.map(String::from)), actual, "port {q}");
    }
}

#[test]
fn packed_rank_boundary_domain() {
    // The loops enumerate a lexicographically ordered product, including both
    // sides of every saturation point. Monotonicity on adjacent elements
    // implies monotonicity for every pair in this finite product.
    let mut domain = std::collections::BTreeMap::new();
    for tier in 0..16u8 {
        for post in [
            i64::MIN,
            -32769,
            -32768,
            -32767,
            -1,
            0,
            1,
            32766,
            32767,
            32768,
            i64::MAX,
        ] {
            for lexical in [i64::MIN, -1, 0, 1, 65534, 65535, 65536, i64::MAX] {
                for health in [i64::MIN, -1, 0, 1, 4094, 4095, 4096, i64::MAX] {
                    for tie in [0, 1, 65534, u16::MAX] {
                        let tuple = (
                            tier,
                            post.clamp(-32768, 32767),
                            lexical.clamp(0, 65535),
                            health.clamp(0, 4095),
                            tie,
                        );
                        let packed = rank_key(tier, post, lexical, health, tie);
                        if let Some(value) = domain.insert(tuple, packed) {
                            assert_eq!(packed, value)
                        }
                    }
                }
            }
        }
    }
    assert_eq!(domain.len(), 16 * 7 * 4 * 4 * 4);
    assert!(domain.into_values().is_sorted_by(|a, b| a < b));
}

#[test]
fn sampled_rank_order_and_transitivity() {
    let mut state = 0x73696c65785f7631u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut sample = || {
        let tier = (next() & 15) as u8;
        let post = (next() % 100000) as i64 - 50000;
        let lexical = (next() % 100000) as i64 - 10000;
        let health = (next() % 8192) as i64 - 1024;
        let tie = next() as u16;
        let tuple = (
            tier,
            post.clamp(-32768, 32767),
            lexical.clamp(0, 65535),
            health.clamp(0, 4095),
            tie,
        );
        (rank_key(tier, post, lexical, health, tie), tuple)
    };
    for _ in 0..32768 {
        let (a, x) = sample();
        let (b, y) = sample();
        let (c, z) = sample();
        assert_eq!(a.cmp(&b), x.cmp(&y));
        assert_eq!(b.cmp(&c), y.cmp(&z));
        if x <= y && y <= z {
            assert!(a <= c)
        }
    }
}

#[test]
fn exhaustive_bounded_file_selection() {
    // All ordered depth assignments, hidden sets, and limits through one
    // beyond capacity. Equal-length names produce equal lexical scores.
    let names = ["a/note.txt", "b/note.txt", "c/note.txt", "d/note.txt"];
    let depths = [1, 3, 12];
    for assignment in 0..3usize.pow(4) {
        let mut code = assignment;
        let mut files = FileIndex::default();
        let mut order = Vec::new();
        for (i, name) in names.into_iter().enumerate() {
            let depth = depths[code % 3];
            code /= 3;
            files.insert(name, depth);
            order.push((depth, i));
        }
        order.sort_unstable();
        for hidden in 0..16 {
            let mut profile = Profile::default();
            let mut expected = Vec::new();
            for &(_, i) in &order {
                if hidden & (1 << i) != 0 {
                    profile.hide(&format!("file:{}", names[i]), true)
                } else {
                    expected.push(names[i])
                }
            }
            for k in 0..=5 {
                let actual = files.search("note", false, 3, k, &profile);
                assert_eq!(actual.paths, &expected[..k.min(expected.len())]);
                assert_eq!(actual.fuzzy_rows, 0);
            }
        }
    }
}

// Run with cargo test --lib randomized_file_order. Failures print the seed,
// corpus, query and limits. All paths are synthetic and independent of the OS.
mod file_oracle {
    use super::*;
    use std::cmp::Reverse;

    struct File {
        path: String,
        folded: String,
        title: Field,
        depth: u32,
        hidden: bool,
    }

    impl File {
        fn new(path: String, depth: u32, hidden: bool) -> Self {
            let title = Field::new(path.rsplit(['/', '\\']).next().unwrap());
            Self {
                folded: path.to_lowercase(),
                path,
                title,
                depth,
                hidden,
            }
        }

        // No byte-pair masks, substring score thresholds or early heap pruning.
        fn score(&self, terms: &[&str], allow_path: bool, fuzzy: bool) -> Option<i64> {
            let mut score = 0;
            let mut path_only = true;
            let mut floor = 0;
            for term in terms {
                let price = 210 * term.len() as i64;
                floor += price;
                let name = if fuzzy {
                    self.title.full(term, true, false)
                } else {
                    self.title.contiguous(term)
                };
                if let Some(m) = name.filter(|m| terms.len() > 1 || m.score >= price) {
                    score += m.score;
                    path_only = false;
                } else if allow_path && self.folded.contains(term) {
                    score += price;
                } else {
                    return None;
                }
            }
            if score < floor {
                return None;
            }
            let depth = match self.depth {
                0..=2 => 350,
                3..=7 => -25 * i64::from(self.depth - 2),
                _ => -150,
            };
            let path_cost = if path_only && !fuzzy { 600 } else { 0 };
            Some(score + depth - path_cost - self.title.lower.len().min(40) as i64)
        }
    }

    // Direct presence checks model the fuzzy candidate eligibility rule
    // without depending on the production mask layout or hash functions.
    fn contains_required_bytes(text: &str, term: &str) -> bool {
        term.bytes().all(|b| match b {
            b'/' | b'\\' => text.contains(['/', '\\']),
            b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b' ' => text.as_bytes().contains(&b),
            _ => true,
        })
    }

    fn reference<'a>(
        files: &'a [File],
        q: &str,
        scope: bool,
        catalog: usize,
        k: usize,
    ) -> (Vec<&'a str>, usize) {
        let lower = q.to_lowercase();
        let terms: Vec<_> = lower.split_whitespace().collect();
        if terms.is_empty() || k == 0 {
            return (vec![], 0);
        }
        let path = terms.len() > 1
            || terms[0].len() >= 4
            || (scope && terms[0].len() >= 3)
            || q.contains(['/', '\\']);
        let mut rows = vec![];
        let mut pool = vec![];
        for (i, f) in files.iter().enumerate() {
            if f.hidden {
                continue;
            }
            if let Some(score) = f.score(&terms, path, false) {
                rows.push((Reverse(score), i));
            }
            if terms.iter().all(|t| contains_required_bytes(&f.folded, t))
                && terms.iter().any(|t| {
                    t.len() >= 2
                        && contains_required_bytes(&f.title.lower, t)
                        && f.title.anchored(t.as_bytes()[0])
                })
            {
                pool.push((f.depth, f.title.lower.len(), i));
            }
        }
        rows.sort();
        rows.truncate(k);
        let mut visited = 0;
        let sparse = if scope {
            rows.len() < 8
        } else {
            rows.len() + catalog < 3
        };
        if sparse {
            pool.sort();
            for (_, _, i) in pool.into_iter().take(250) {
                if rows.iter().any(|&(_, j)| i == j) {
                    continue;
                }
                visited += 1;
                if let Some(score) = files[i].score(&terms, terms.len() > 1, true) {
                    rows.push((Reverse(score), i));
                    rows.sort();
                    rows.truncate(k);
                }
            }
        }
        (
            rows.iter().map(|&(_, i)| files[i].path.as_str()).collect(),
            visited,
        )
    }

    #[test]
    fn randomized_file_order() {
        const SEED: u64 = 0x7369_6c65_785f_7633;
        let mut state = SEED;
        let mut pick = |count: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as usize % count
        };
        let folders = [
            "東京",
            "大阪",
            "emoji-🔥",
            "work",
            "src",
            "資料",
            "abc",
            "👩‍💻",
            "road-map",
            "Notes",
            "İstanbul",
            "カタログ",
        ];
        let names = [
            "東京議事録.md",
            "会議資料.pdf",
            "写真📸.jpg",
            "shell_mac.m",
            "ShellMac.rs",
            "ShelterMap.csv",
            "guide.txt",
            "👩‍💻.txt",
            "🔥東京.csv",
            "東京🔥.txt",
            "README",
            "地図-京都.txt",
            "Notebook.txt",
            "aabba.md",
            "İdea.txt",
            "école.md",
            "Ångström.md",
            "カタログ.md",
            "archive.tar.gz",
        ];
        let queries = [
            "東京",
            "資料",
            "東京 🔥",
            "写真",
            "👩‍💻",
            "📸",
            "🔥",
            "README",
            "smac",
            "sma",
            "src smac",
            "abc",
            "abc/",
            "src\\",
            "📸.jpg",
            "京都",
            "Ａ",
            "note",
            "a",
            "ab",
            "txt",
            "md",
            "é",
            "é",
            "Å",
            "İ",
            "カタ",
            "work  guide",
            "shell\tmac",
            "🗒️",
            "   ",
            "missing",
            "map",
            "東京/",
            "👩‍💻.txt",
        ];
        let mut saw_fuzzy = false;
        for corpus in 0..28 {
            let mut files = Vec::new();
            let mut index = FileIndex::default();
            let mut profile = Profile::default();
            for i in 0..(32 + pick(80)) {
                let a = folders[pick(folders.len())];
                let b = folders[pick(folders.len())];
                let title = names[pick(names.len())];
                let path = match pick(3) {
                    0 => format!("fixtures/{i}/{a}/{b}/{title}"),
                    1 => format!("fixtures\\{i}\\{a}\\{b}\\{title}"),
                    _ => format!("fixtures/{i}\\{a}/{b}\\{title}"),
                };
                let f = File::new(path, pick(16) as u32, pick(5) == 0);
                index.insert(&f.path, f.depth);
                if f.hidden {
                    profile.hide(&format!("file:{}", f.path), true)
                }
                files.push(f);
            }
            // Exercise replacement and the moved slot after removal, including
            // tied ranks whose order follows the current slot sequence.
            for _ in 0..5 {
                let pos = pick(files.len());
                let removed = files.swap_remove(pos);
                assert!(index.remove(&removed.path));
                let changed = pick(files.len());
                let f = &mut files[changed];
                f.depth = pick(11) as u32;
                index.insert(&f.path, f.depth);
            }
            for q in queries {
                for scope in [false, true] {
                    let catalog = pick(5);
                    let limit = [0, 1, 2, 3, 7, 10, 25, 125][pick(8)];
                    let expected = reference(&files, q, scope, catalog, limit);
                    let actual = index.search(q, scope, catalog, limit, &profile);
                    saw_fuzzy |= actual.fuzzy_rows > 0;
                    assert_eq!(
                        (actual.paths, actual.fuzzy_rows),
                        expected,
                        "seed={SEED:x} corpus={corpus} query={q:?} files={scope} catalog={catalog} limit={limit}"
                    );
                }
            }
        }
        assert!(saw_fuzzy);
    }
}

#[test]
fn single_term_rejections_preserve_rank_keys_and_fallbacks() {
    // Setting the high bits makes every probe pass while leaving the
    // existing byte-presence and typo checks unchanged.
    let mut profile = Profile::default();
    let mut items = Vec::new();
    let names = [
        "Editor",
        "EastDock",
        "Split-Key",
        "Document",
        "東京",
        "İmage",
        "語学東京",
        "京東",
        "βeta",
        "smoke/Test",
        "foo.bar",
        "🇯🇵",
        "🔎 search",
        "A123e",
        "Workbench",
        "Ångström",
        "adjacent",
        "ΜΟΣΧΑ",
        "e_D",
        "π",
        "助け",
    ];
    for (i, name) in names.iter().enumerate() {
        let mut item = Item::new(format!("app:{i}"), name);
        if i == 6 {
            item.keywords.push(Field::new("keyword"));
        }
        if i == 7 {
            item.alternatives.push(Field::new("alternate"));
        }
        if i == 8 {
            profile.set_alias(&item.id, "shortcut").unwrap();
        }
        if i == 2 {
            profile.hide(&item.id, true);
        }
        items.push(item);
    }
    items.push(Item::new("app:long", &format!("{}東京", "x".repeat(72))));
    let filtered = Index(items);
    let mut reference = Index(filtered.0.clone());
    for item in &mut reference.0 {
        item.title.mask |= u64::MAX << 41;
        item.title.pairs = u64::MAX;
    }
    let mut queries = vec![
        "e",
        "edtr",
        "deitor",
        "adjaecnt",
        "editoz",
        "ed",
        "editor 9",
        "absent",
        "語",
        "東京",
        "東京語",
        "金",
        "π",
        "京",
        "keyword",
        "alternate",
        "shortcut",
        "s",
        "sh",
        "S",
        "smt",
        "smok",
        "e_d",
        "ot",
        "β",
        "ǰ",
        "🔎",
        "🇯🇵",
        "🇯",
        "ö",
        "ΟΣ",
        "М",
        "İ",
        "ang",
    ];
    for name in names {
        for (i, _) in name.char_indices() {
            queries.extend([&name[..i], &name[i..]]);
        }
    }
    for q in queries {
        for limit in [1, 10, usize::MAX] {
            let ordered =
                |index: &Index| index.ranked(q, &profile, 0, limit, (None, &[]), |i, key| (i, key));
            assert_eq!(ordered(&filtered), ordered(&reference), "{q} / {limit}");
        }
    }
}

#[test]
fn compact_file_filters_follow_replacements_and_swap_removal() {
    let profile = Profile::default();
    let mut index = FileIndex::default();
    index.insert("one/alpha.txt", 1);
    index.insert("two/東京.txt", 7);
    index.insert("three/editor.txt", 2);
    assert!(index.remove("one/alpha.txt"));
    assert!(!index.remove("one/alpha.txt"));
    index.insert("three/editor.txt", 9);
    index.insert("four/editor.txt", 1);
    assert_eq!(
        index.search("e", true, 0, 4, &profile).paths,
        ["four/editor.txt", "three/editor.txt"]
    );
    assert_eq!(
        index.search("東", true, 0, 4, &profile).paths,
        ["two/東京.txt"]
    );
    assert!(index.search("alpha", true, 0, 4, &profile).paths.is_empty());
    assert_eq!(index.paths().count(), 3);
}

#[test]
fn bounded_pages_keep_the_exact_sort_prefix_and_full_count() {
    // Repeated ranks simulate tie-field saturation in large catalogs.
    let mut state = 7_u64;
    for size in [0, 1, 7, 32, 256, 70000] {
        let mut all: Vec<_> = (0..size)
            .map(|index| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                (Reverse(state >> 58), index, state)
            })
            .collect();
        for limit in [0, 1, 2, 3, 10, 127, usize::MAX] {
            let mut page = Page::new(limit);
            for &row in &all {
                page.push(row);
                assert!(page.best.len() <= limit);
            }
            assert_eq!(page.total, size);
            let mut expected = all.clone();
            expected.sort_unstable();
            expected.truncate(limit);
            assert_eq!(page.sorted(), expected);
            all.reverse();
        }
    }
}

#[test]
fn title_swap_precedes_loose_alignment_but_not_tight_alignment() {
    for (name, class, score, highlight) in [
        ("Acbedxxxe", Class::Swap, 1170, 31),
        ("Acbedxxxxxex", Class::Swap, 1170, 31),
        ("Acbedxxxxe Studio", Class::Swap, 1170, 31),
        ("Acbedxe", Class::TightFuzzy, 1150, 87),
    ] {
        let item = Item::new("app:fixture", name);
        let m = item.score(&["acbde"], false, false).unwrap();
        assert_eq!((m.class, m.score, m.highlight), (class, score, highlight));
    }
}

#[test]
fn explicit_paths_skip_app_typo_and_loose_candidates() {
    for sep in [".", "/", "\\"] {
        let index = Index(vec![Item::new(
            "app:fixture",
            &format!("Quartz{sep}Nimbus"),
        )]);
        for query in ["qaurtz.nimbus", "quartz.nimbsu", "quartz.nimbux", "qz.n"] {
            assert!(
                index
                    .search(&query.replace('.', sep), &Profile::default(), 0, 10)
                    .is_empty(),
                "{query}"
            );
        }
        assert_eq!(
            index.search(&format!("quartz{sep}nim"), &Profile::default(), 0, 10),
            [0]
        );
    }
}

#[test]
fn subthreshold_substring_can_still_match_a_loose_initial() {
    let item = Item::new("app:fixture", "AlphaBravoCharlie");
    let m = item.score(&["av"], false, false).unwrap();
    assert_eq!(
        (m.class, m.score, m.highlight),
        (Class::LooseFuzzy, 445, 257)
    );
}

#[test]
fn ranked_masks_keep_winning_title_bytes_across_scoring_paths() {
    let mut keyword = Item::new("command:history", "Clipboard");
    keyword.keywords.push(Field::new("paste"));
    let mut other = Item::new("app:alt", "Orbit");
    other.alternatives.push(Field::new("Bright"));
    let mut profile = Profile::default();
    profile.set_alias("app:alt", "zzx").unwrap();
    for (item, query, expected) in [
        (keyword.clone(), "clip", 15),
        (keyword.clone(), "paste", 0),
        (keyword, "clip paste", 15),
        (other.clone(), "bright", 0),
        (other, "zzx", 0),
        (Item::new("app:ff", "Firefox"), "ff", 17),
        (Item::new("app:ff", "Firefox"), "firefpx", 127),
        (
            Item::new("app:code", "Visual Studio Code"),
            "vsc",
            1 | 1 << 7 | 1 << 14,
        ),
        (Item::new("file:archive/notes.md", "notes.md"), "archive", 0),
        (
            Item::new("file:archive/notes.md", "notes.md"),
            "archive note",
            15,
        ),
        (
            Item::new("file:archive/shell_mac.m", "shell_mac.m"),
            "smac",
            1 | 7 << 6,
        ),
    ] {
        let index = Index(vec![item]);
        assert_eq!(
            index.ranked_masks(query, &profile, 0, 10, (None, &[]), |i, _, mask| (i, mask)),
            [(0, expected)],
            "{query}"
        );
    }
}

#[test]
fn launcher_masks_follow_displayed_rows_without_changing_wire_results() {
    let app = crate::Launcher::new(Default::default(), true);
    for query in ["", "term", "clip", "2+2", "zzzzzzzzzzzz"] {
        let mut ranks = vec![1; 20];
        let (rows, masks) = app.search_with_ranks(query, 5, &mut ranks);
        assert_eq!(ranks.len(), rows.len());
        assert_eq!(masks, app.search_with_highlights(query, 5).1);
        if query == "2+2" {
            assert_eq!(ranks[0], u64::MAX);
        }
        assert_eq!(rows.len(), masks.len());
        let keys = |items: &[crate::Row]| items.iter().map(crate::Row::wire).collect::<Vec<_>>();
        assert_eq!(keys(&rows), keys(&app.search(query, 5)));
        if query.is_empty() {
            assert!(masks.iter().all(|&mask| mask == 0));
        } else if query == "2+2" {
            assert_eq!(masks[0], 0);
        }
    }
}

#[test]
fn exact_alias_wins_before_inline_answers_and_respects_scope_and_visibility() {
    let mut app = crate::Launcher::demo_catalog(Default::default(), true);
    let key = "command:clipboard";
    assert_eq!(app.search("red", 1)[0].kind, "color");
    app.profile.set_alias(key, "red").unwrap();
    assert_eq!(app.search("red", 1)[0].key, key);
    let (rows, masks) = app.search_with_highlights("red", 2);
    assert_eq!(rows[0].key, key);
    assert_eq!(rows[1].kind, "color");
    assert_eq!(masks.len(), 2);
    assert_eq!(masks[1], 0);
    app.profile.set_alias(key, "  :FiRe  ").unwrap();
    assert_eq!(app.profile.aliases()[key], ":fire");
    for text in [":fire", ":FIRE", ":fire "] {
        assert_eq!(app.search(text, 1)[0].key, key);
    }
    app.profile.hide(key, true);
    assert_eq!(app.search(":fire", 1)[0].kind, "emoji");
    app.profile.hide(key, false);
    app.set_mode("emoji").unwrap();
    assert_eq!(app.search(":fire", 1)[0].kind, "emoji");
    app.set_mode("root").unwrap();
    app.profile.set_alias(key, "$btc").unwrap();
    assert_eq!(app.search("$BTC", 1)[0].key, "crypto:BTC");
}
