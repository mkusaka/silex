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
