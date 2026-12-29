//! Exhaustive small products exercise delimiter boundaries and repeated edits.
use silex::clipboard::{Clip, History, Kind, Policy};

#[test]
fn every_recorded_variant_survives_storage_and_duplicate_rows() {
    let mut history = History::default();
    let policy = Policy {
        recording: true,
        ..Policy::default()
    };
    let tokens = ["", "\\", "\\n", "\r", "\n", "\t", "本", "🦀", "e\u{301}"];
    for a in tokens {
        for b in tokens {
            let n = history.items.len();
            let body = format!("{n}:{a}{b}");
            for (kind, text) in [
                (Kind::Text, body.clone()),
                (Kind::Image, body.clone()),
                (Kind::Link, format!("https://example.org/{n}")),
                (Kind::Code, format!("git show {body}")),
                (Kind::Color, format!("#{n:06x}")),
            ] {
                let c = Clip {
                    pinned: n % 2 == 1,
                    kind,
                    text,
                    at: if n % 2 == 1 {
                        -999_999_999_999_999_999
                    } else {
                        999_999_999_999_999_999
                    },
                    width: u32::MAX,
                    height: 1,
                    bytes: 999_999_999_999,
                    app: a.into(),
                    bundle: b.into(),
                    ocr: Some(body.clone()),
                    html: format!("<b>{body}</b>"),
                    rtf: body.clone(),
                    ..Clip::default()
                };
                assert!(history.record(c, &policy, false));
                assert_eq!(history.items[0].kind, kind);
            }
        }
    }
    assert_eq!(history.items.len(), 5 * tokens.len().pow(2));
    let canonical = history.encode();
    let mut duplicated = canonical.replace('\n', "\r\n");
    duplicated.push_str(canonical.split_once('\n').unwrap().1);
    let decoded = History::decode(&duplicated);
    assert_eq!(decoded.skipped, 0);
    assert_eq!(decoded.items, history.items);
    assert_eq!(decoded.encode(), canonical);
}

#[test]
fn pruning_is_idempotent_and_preserves_pin_order_across_all_pin_sets() {
    for mask in 0u8..64 {
        let original: Vec<_> = (0..6)
            .map(|n| Clip {
                pinned: mask & (1 << n) != 0,
                ..Clip::text(format!("item{n}"), 10 - n)
            })
            .collect();
        for age in [0, 1, 4, 7] {
            for count in [0, 1, 3, 6] {
                for bytes in [0, 4, 5, 15] {
                    let mut history = History {
                        items: original.clone(),
                        skipped: 0,
                    };
                    history.prune(10, age, count, bytes);
                    let once = history.items.clone();
                    history.prune(10, age, count, bytes);
                    assert_eq!(history.items, once);
                    let expected_pins = original.iter().filter(|c| c.pinned);
                    assert!(once.iter().filter(|c| c.pinned).eq(expected_pins));
                    assert!(once.windows(2).all(|w| w[0].at > w[1].at));
                    let retained: Vec<_> = once.iter().filter(|c| !c.pinned).collect();
                    assert!(retained.iter().all(|c| age == 0 || 10 - c.at < age));
                    assert!(count == 0 || retained.len() <= count);
                    assert!(
                        bytes == 0 || retained.len() <= 1 || retained.len() as u64 * 5 <= bytes
                    );
                    if mask & 1 == 0 {
                        assert_eq!(once.first(), original.first());
                    }
                }
            }
        }
    }
}
