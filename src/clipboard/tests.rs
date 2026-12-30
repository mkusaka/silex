use super::*;

fn enabled() -> Policy {
    Policy {
        recording: true,
        ..Policy::default()
    }
}

#[test]
fn upstream_wire_format() {
    let mut h = History::default();
    assert!(h.record(Clip::text("a\tb\\c\nd\re".into(), 5), &enabled(), false));
    assert_eq!(
        h.encode(),
        "SWITCHBLADE_CLIP_V2\n0\t5\t0\t0\t0\t\ta\\tb\\\\c\\nd\\re\n"
    );
    let body = "1\t-2\t0\t0\t0\t\t日本語\tmail\tMail\t\t\\t\t<b>html</b>\n0\t42\t4\t1\t10\tpic.png\tOCR1:abc\\n東京\t\t\t923\n0\t0\t1\t0\t0\t\thttps://example.org\tapp\tBrowser\n";
    let decoded = History::decode(body);
    assert_eq!(decoded.encode(), format!("{}\n{body}", codec::HEADER));
    assert_eq!(decoded.items[1].ocr.as_deref(), Some("abc\n東京"));
    assert_eq!(decoded.search("type:image 東京", 0, 0), [1]);
}

#[test]
fn damaged_rows_do_not_wrap_or_duplicate() {
    let h = History::decode(
        "0\t0\t4\t4294967296\t1\ta\t\n0\t0\t4\t0\t33\ta\t\n0\t0\t0\t0\t0\t\tx\n0\t0\t0\t0\t0\t\tx\n0\t0\t0\t0\t0\t\ty\tbad\n1\t-\t0\t0\t0\t\tx\n",
    );
    assert_eq!(h.items.len(), 1);
    assert_eq!(h.skipped, 4);
}

#[test]
fn privacy_precedes_insertion() {
    let mut h = History::default();
    let mut c = Clip::text("hello".into(), 0);
    assert!(!h.record(c.clone(), &Policy::default(), false));
    assert!(!h.record(c.clone(), &enabled(), true));
    c.bundle = "com.apple.Passwords".into();
    assert!(!h.record(c.clone(), &enabled(), false));
    c.bundle.clear();
    c.html = "private 🔒 entry".into();
    let mut p = enabled();
    p.patterns.push("i:^PRIV*e ? ent*y$".into());
    assert!(!h.record(c.clone(), &p, false));
    c.html.clear();
    assert!(h.items.is_empty());
    assert!(h.record(c, &p, false));
}

#[test]
fn pinned_dedupe_retention_and_query() {
    let mut h = History::default();
    let mut a = Clip::text("today on a page".into(), 0);
    a.app = "Text Editor".into();
    h.record(a.clone(), &enabled(), false);
    h.items[0].pinned = true;
    h.record(Clip::text("git status".into(), 2), &enabled(), false);
    assert_eq!(
        h.search(r#"from:"text editor" "today" yesterday"#, 86400, 0),
        [1]
    );
    assert_eq!(h.search("", 0, 0), [1, 0]);
    assert!(h.search("today yesterday", 0, 0).is_empty());
    h.record(a, &enabled(), false);
    assert!(h.items[0].pinned);
    assert_eq!(h.items.len(), 2);
    h.prune(5, 3, 1, 4);
    assert_eq!(h.items.len(), 1);
}

#[test]
fn preserve_queue_order_and_refuse_stale_or_mixed() {
    let h = History::decode(
        "0\t1\t0\t0\t0\t\ta\\r\\nb\\n\n0\t0\t0\t0\t0\t\tc\n0\t1\t4\t2\t3\tpic.png\t\n",
    );
    assert_eq!(h.together(&[1, 0], true).unwrap(), "- c\n- a\n  b");
    assert_eq!(h.together(&[1, 0], false).unwrap(), "c\na\r\nb\n");
    assert!(h.together(&[0, 2], true).is_err());
    assert!(h.together(&[0, 3], false).is_err());
}

#[test]
fn private_atomic_roundtrip() {
    let dir = std::env::temp_dir().join(format!("silex-test-clipboard-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("clipboard.tsv");
    let h = History::decode("1\t1\t0\t0\t0\t\tsynthetic\n");
    save(&file, &h).unwrap();
    assert_eq!(load(&file).unwrap().items, h.items);
    assert!(save(&file, &History::decode("corrupt")).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    assert_eq!(
        cli(&["deck".into(), "lines".into(), "0".into()], &dir).unwrap(),
        "synthetic"
    );
    cli(&["delete".into(), "0".into()], &dir).unwrap();
    assert!(load(&file).unwrap().items.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn exhaustive_small_wire_roundtrips() {
    let alphabet = ['\t', '\r', '\n', '\\', 't', 'n', 'r', '本', '🙂', '\u{301}'];
    for mut i in 0..alphabet.len().pow(4) {
        let mut s = String::from("x");
        for _ in 0..4 {
            s.push(alphabet[i % alphabet.len()]);
            i /= alphabet.len();
        }
        let mut c = Clip::text(s.clone(), -5);
        c.app = s.clone();
        c.rtf = s.clone();
        c.html = s;
        let h = History {
            items: vec![c],
            skipped: 0,
        };
        assert_eq!(History::decode(&h.encode()).items, h.items);
    }
}

#[test]
fn all_pin_masks_exclude_pins_from_count_and_age_limits() {
    for mask in 0..256u32 {
        for cap in 1..=8 {
            let mut h = History::default();
            for n in 0..8 {
                let mut c = Clip::text(format!("item{n}"), 100 - n);
                c.pinned = mask & (1 << n) != 0;
                h.items.push(c);
            }
            let original = h.items.clone();
            h.prune(100, 5, cap, 0);
            assert_eq!(
                h.items.iter().filter(|c| c.pinned).count(),
                mask.count_ones() as usize
            );
            let expected = original
                .iter()
                .filter(|c| !c.pinned && c.at > 95)
                .take(cap)
                .collect::<Vec<_>>();
            assert_eq!(
                h.items.iter().filter(|c| !c.pinned).collect::<Vec<_>>(),
                expected
            );
            let once = h.encode();
            h.prune(100, 5, cap, 0);
            assert_eq!(h.encode(), once);
        }
    }
}

#[test]
fn denied_writes_leave_history_unchanged() {
    for recording in [false, true] {
        for concealed in [false, true] {
            for excluded in [false, true] {
                let mut policy = Policy {
                    recording,
                    ..Policy::default()
                };
                if excluded {
                    policy.ignore_apps.push("excluded".into());
                }
                let mut h = History::decode("1\t1\t0\t0\t0\t\tsample\n");
                let before = h.encode();
                let mut clip = Clip::text("sample".into(), 2);
                clip.app = "Excluded".into();
                let accepted = h.record(clip, &policy, concealed);
                assert_eq!(accepted, recording && !concealed && !excluded);
                if !accepted {
                    assert_eq!(h.encode(), before);
                }
            }
        }
    }
}

#[test]
fn stale_snapshot_never_edits_another_clip() {
    let dir = std::env::temp_dir().join(format!("silex-test-stale-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("clipboard.tsv");
    let h = History::decode("1\t1\t0\t0\t0\t\tfirst\n1\t1\t0\t0\t0\t\tsecond\n");
    save(&file, &h).unwrap();
    edit_selected(&dir, 0, &h.items[0], true).unwrap();
    assert!(edit_selected(&dir, 0, &h.items[0], true).is_err());
    assert_eq!(snapshot(&dir).unwrap().items[0].text, "second");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn aliases_and_local_dates_follow_the_copy_time_offset() {
    let kinds = [Kind::Text, Kind::Image, Kind::Link, Kind::Color];
    let h = History {
        items: kinds
            .into_iter()
            .map(|kind| Clip {
                kind,
                at: 23 * 3600 + 30 * 60,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    for (index, aliases) in [
        "txt text",
        "images img image photo",
        "links url link",
        "color colour",
    ]
    .iter()
    .enumerate()
    {
        for alias in aliases.split_whitespace() {
            assert_eq!(h.search(&format!("type:{alias}"), 0, 0), [index]);
        }
    }
    assert!(h.search("type:unknown", 0, 0).is_empty());
    assert!(h.search("type:photo type:url", 0, 0).is_empty());
    assert!(h.search("yesterday", 33 * 3600, 3600).is_empty());
    assert_eq!(
        h.search_at("yesterday type:img", 33 * 3600, 3600, |_| None, |_| 0),
        [1]
    );
    assert!(
        h.search_at("today", 33 * 3600, 3600, |_| None, |_| 0)
            .is_empty()
    );
}

#[test]
fn clear_requires_fresh_confirmation_and_preserves_pins() {
    let dir = std::env::temp_dir().join(format!("silex-clear-{}", getrandom::u64().unwrap()));
    fs::create_dir(&dir).unwrap();
    add_text(&dir, "pinned note".into()).unwrap();
    let first = snapshot(&dir).unwrap();
    edit_selected(&dir, 0, &first.items[0], false).unwrap();
    add_text(&dir, "other note".into()).unwrap();
    let review = snapshot(&dir).unwrap();
    add_text(&dir, "late arrival".into()).unwrap();
    assert!(clear_unpinned(&dir, &review).is_err());
    let next = snapshot(&dir).unwrap();
    assert_eq!(next.items.len(), 3);
    clear_unpinned(&dir, &next).unwrap();
    let after = snapshot(&dir).unwrap();
    assert_eq!(after.items.len(), 1);
    assert!(after.items[0].pinned);
    assert_eq!(after.items[0].text, "pinned note");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn retention_save_prunes_disk_once_and_later_expansion_cannot_restore_rows() {
    use crate::settings::registry::command;
    let home = std::env::temp_dir().join(format!("silex-caps-{}", getrandom::u64().unwrap()));
    let config = home.join("config");
    let share = home.join("share");
    let path = share.join("clipboard.tsv");
    let set = |key: &str, value: &str| {
        command(&config, false, "set", &[key.into(), value.into()]).unwrap()
    };
    set("clipboard.retention", "forever");
    assert!(!share.exists());
    fs::create_dir(&share).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let mut history = History::default();
    history
        .items
        .extend((0..501).map(|i| Clip::text(format!("row {i}"), now - i)));
    history
        .items
        .push(Clip::text("expired".into(), now - 8 * 86400));
    let mut pin = Clip::text("pin".into(), 1);
    pin.pinned = true;
    history.items.push(pin);
    save(&path, &history).unwrap();
    assert!(
        command(
            &config,
            true,
            "set",
            &["clipboard.retention".into(), "7d".into()]
        )
        .is_err()
    );
    assert_eq!(load(&path).unwrap().items.len(), 503);
    let report = set("clipboard.retention", "7d");
    assert!(report.get("warning").is_none());
    assert_eq!(load(&path).unwrap().items.len(), 502);
    set("clipboard.max_items", "500");
    let limited = load(&path).unwrap();
    assert_eq!(limited.items.len(), 501);
    assert_eq!(limited.items[499].text, "row 499");
    assert!(limited.items[500].pinned);
    set("clipboard.max_items", "unlimited");
    set("clipboard.retention", "forever");
    assert_eq!(load(&path).unwrap().items, limited.items);
    history
        .items
        .push(Clip::text("older than a quarter".into(), 2));
    save(&path, &history).unwrap();
    command(&config, false, "reset", &["--all".into()]).unwrap();
    assert_eq!(load(&path).unwrap().items.len(), 503);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn failed_cleanup_reports_saved_config_and_leaves_history_untouched() {
    use crate::settings::registry::command;
    let home = std::env::temp_dir().join(format!("silex-caps-error-{}", getrandom::u64().unwrap()));
    let config = home.join("config");
    let share = home.join("share");
    fs::create_dir_all(&share).unwrap();
    let path = share.join("clipboard.tsv");
    let original = History::decode("0\t1\t0\t0\t0\t\tsynthetic\n").encode();
    fs::write(&path, &original).unwrap();
    let set = |key: &str, value: &str| {
        command(&config, false, "set", &[key.into(), value.into()]).unwrap()
    };
    set("clipboard.enter_action", "copy");
    set("clipboard.retention", "3m");
    assert!(snapshot(&share).unwrap().items.is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let lock = write_lock(&share).unwrap();
    let report = set("clipboard.retention", "7d");
    assert!(
        report["warning"]
            .as_str()
            .unwrap()
            .contains("cleanup failed")
    );
    assert_eq!(report["value"], "7d");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    drop(lock);
    let damaged = format!("{original}malformed\n");
    fs::write(&path, &damaged).unwrap();
    let report = set("clipboard.retention", "30d");
    assert!(report["warning"].is_string());
    assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
    fs::remove_dir_all(home).unwrap();
}
