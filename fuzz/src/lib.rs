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

pub fn devices(data: &[u8]) {
    use silex::native::devices::{Snapshot, command_panel};
    if data.len() > 8192 {
        return;
    }
    let Ok(key) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(panel) = command_panel(key) {
        assert!(key.len() <= 4096);
        assert!(!key.chars().any(char::is_control));
        let snapshot = Snapshot::demo(panel);
        let other = Snapshot::demo(if panel == "audio" {
            "bluetooth"
        } else {
            "audio"
        });
        assert!(other.resolve_command(key).is_none());
        if let Some(resolved) = snapshot.resolve_command(key) {
            // Demo audio has no OS identifiers, so a hashed key can never
            // resolve by falling back to a similarly named fixture.
            assert_eq!(panel, "bluetooth");
            assert_eq!(resolved.key, key);
            assert_eq!(resolved.connect, key.starts_with("bt:connect:"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_metadata_boundaries() {
        for n in [128, 129, 255, 256, 257] {
            let value = "\r".repeat(n);
            history(format!("0\t100\t0\t0\t0\t\tvalue\t{value}\t{value}\n").as_bytes());
        }
        let link = "\r".repeat(5000);
        history(format!("0\t100\t1\t0\t0\tLP1:{link}\thttps://example.org/\n").as_bytes());
        history(b"0\t100\t4\t1\t1\tPNG1:abc\\q\t\n");
    }
    #[test]
    fn inspector_preserves_long_decimal_round_trips() {
        // A default fast parse previously drifted by one ULP after formatting.
        let input = format!("[     {}.{}]", "6".repeat(109), "6".repeat(77));
        inspector(input.as_bytes());
        for value in ["1.2345678901234567", "5e-324", "-1.7976931348623157e308"] {
            inspector(format!("[{value}]").as_bytes());
        }
    }
    #[test]
    fn smoke() {
        let checks: [fn(&[u8]); 5] = [history, answers, links, inspector, devices];
        for seed in [
            &include_bytes!("../seeds/history/rows")[..],
            include_bytes!("../seeds/history/rich"),
            include_bytes!("../seeds/devices/paired"),
            include_bytes!("../seeds/devices/endpoint"),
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
