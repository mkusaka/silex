//! Repeatable parser smoke tests over mixed Unicode and boundary lengths.
use silex::{answers, clipboard::History, links, search, timers};
#[test]
fn arbitrary_text_is_total_and_ranked_indices_are_valid() {
    let letters: Vec<_> = "0123456789+-×*/.^=\u{0}éß🙂本９℃°#(: )[]{}\n\t%xyz"
        .chars()
        .collect();
    let mut seed = 0x9e3779b97f4a7c15_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let names = ["Alpha", "Alpha 2", "日本語", "Straße", "🙂"].map(String::from);
    for _ in 0..2048 {
        let s: String = (0..next() % 72)
            .map(|_| letters[next() % letters.len()])
            .collect();
        let _ = answers::row(&s);
        let _ = timers::preview(&s, true);
        let _ = links::parse(&format!("silex://search?q={s}"));
        let h = History::decode(&s);
        assert_eq!(History::decode(&h.encode()).encode(), h.encode());
        let ids = search::rank(&s, &names);
        let mut seen = [false; 5];
        for id in ids {
            assert!(!seen[id]);
            seen[id] = true;
        }
    }
}
