//! Deterministic semantic checks shared by the bounded suite and libFuzzer.
#![forbid(unsafe_code)]
use silex::clipboard::{Clip, History, Policy};

pub fn history(data: &[u8]) {
    if data.len() > 1024 * 1024 {
        return;
    }
    let text = String::from_utf8_lossy(data);
    let original = History::decode(&text);
    let encoded = original.encode();
    let decoded = History::decode(&encoded);
    assert_eq!(decoded.skipped, 0);
    assert_eq!(decoded.items, original.items);
    assert_eq!(decoded.encode(), encoded);
    let mut h = History::default();
    let enabled = Policy {
        recording: true,
        ..Policy::default()
    };
    let clip = Clip::text(text.into_owned(), 1);
    assert!(!h.record(clip.clone(), &enabled, true));
    assert!(h.items.is_empty());
    if h.record(clip.clone(), &enabled, false) {
        assert!(h.record(clip, &enabled, false));
        assert_eq!(h.items.len(), 1);
        assert_eq!(h.items, History::decode(&h.encode()).items);
    }
}

pub fn answers(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let result = silex::answers::row(&text);
    if text.len() > 4096 || text.trim().is_empty() {
        assert!(result.is_none());
    }
    if let Some((kind, title, _, copy)) = result {
        assert!(!kind.is_empty());
        assert!(!title.is_empty());
        if kind == "calculator" {
            assert_eq!(title, copy);
        }
    }
    if let [a, b, c, ..] = data {
        let expression = format!("({a} + {b}) * {c}");
        let expected = (u32::from(*a) + u32::from(*b)) * u32::from(*c);
        let answer = silex::answers::answer(&expression).expect("basic integer expression");
        assert_eq!(answer.replace(',', ""), expected.to_string());
    }
}

pub fn links(data: &[u8]) {
    if data.len() > 8192 {
        return;
    }
    let text = String::from_utf8_lossy(data);
    if let Ok((mode, q)) = silex::links::parse(&text) {
        assert!(!mode.is_empty());
        assert!(q.len() <= 1024);
        assert!(!q.chars().any(char::is_control));
        let target = format!("silex://mode/{mode}");
        let canonical = silex::links::parse(&target).unwrap();
        assert_eq!(canonical, (mode, String::new()));
    }
    let a = silex::links::parse(&format!("silex://search?q={text}"));
    let b = silex::links::parse(&format!("switchblade://search?q={text}"));
    if text.len() <= 4000 {
        assert_eq!(a, b);
    }
}

pub fn inspector(data: &[u8]) {
    if data.len() > 4096 {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let clean = text.trim();
    if let Some(row) = silex::devtools::row(clean) {
        assert!(matches!(row.kind, "convert" | "transform"));
        if let silex::Action::Copy(copy) = row.action {
            if clean.starts_with(['{', '[']) {
                let original: serde_json::Value = serde_json::from_str(clean).unwrap();
                assert_eq!(
                    original,
                    serde_json::from_str::<serde_json::Value>(&copy).unwrap()
                );
            }
        } else {
            panic!("expected copy only");
        }
    }
    if clean.is_empty() || clean.len() > 950 {
        return;
    }
    for (enc, dec) in [("url encode", "url decode"), ("b64", "unb64")] {
        let encoded = silex::devtools::row(&format!("{enc} {clean}"))
            .unwrap()
            .title;
        let decoded = silex::devtools::row(&format!("{dec} {encoded}"))
            .unwrap()
            .title;
        assert_eq!(decoded, clean);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smoke() {
        let checks: [fn(&[u8]); 4] = [history, answers, links, inspector];
        for seed in [
            &include_bytes!("../seeds/history/rows")[..],
            include_bytes!("../seeds/history/rich"),
            include_bytes!("../seeds/answers/percent"),
            include_bytes!("../seeds/answers/color"),
            include_bytes!("../seeds/answers/temperature"),
            include_bytes!("../seeds/links/search"),
            include_bytes!("../seeds/links/mode"),
            include_bytes!("../seeds/inspector/interval"),
            include_bytes!("../seeds/inspector/escaped"),
        ] {
            for check in checks {
                check(seed);
                for n in 0..seed.len() {
                    check(&seed[..n]);
                    let mut data = seed.to_vec();
                    data[n] ^= 0xff;
                    check(&data);
                }
            }
        }
    }
}
