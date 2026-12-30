//! Compatibility rules for saved scalar fields in v0.1.3 overrides_io.blood.
//! Keep these defaults local to import. Interactive settings remain strict.

pub(super) fn field(raw: &str) -> &str {
    raw.split_once('\t').map_or(raw, |(first, _)| first)
}

pub(super) fn indexed(tag: &str, raw: &str) -> Option<(&'static str, &'static str)> {
    // Bad numbers and retired indices use each enum's own fallback.
    let (key, choices, fallback): (_, &[&str], _) = match tag {
        "C" => ("accent", &["sapphire", "monochrome", "copper", "teal"], 0),
        "AP" => ("appearance", &["system", "dark", "light"], 0),
        "R" => (
            "clipboard.retention",
            &["7d", "30d", "3m", "1y", "forever"],
            2,
        ),
        "M" => (
            "clipboard.max_items",
            &["500", "2000", "5000", "unlimited"],
            1,
        ),
        "MB" => (
            "clipboard.max_bytes",
            &["512mb", "2gb", "5gb", "unlimited"],
            0,
        ),
        "E" => ("clipboard.enter_action", &["paste", "copy"], 0),
        _ => return None,
    };
    let choice = field(raw)
        .parse::<usize>()
        .ok()
        .and_then(|i| choices.get(i))
        .copied()
        .unwrap_or(choices[fallback]);
    Some((key, choice))
}

pub(super) fn gaps(raw: &str) -> u64 {
    field(raw).parse::<u64>().unwrap_or_default().min(64)
}

pub(super) fn currency(raw: &str) -> String {
    let code = raw.trim().to_ascii_uppercase();
    if code.len() == 3
        && code.bytes().all(|b| b.is_ascii_uppercase())
        && !matches!(code.as_str(), "XXX" | "XTS")
    {
        code
    } else {
        "USD".into()
    }
}

pub(super) fn scale(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "small" => "small",
        "large" => "large",
        "xlarge" => "xlarge",
        _ => "default",
    }
}

pub(super) fn icon(raw: &str) -> (&'static str, bool) {
    let name = field(raw).trim().to_ascii_lowercase();
    let threaded = name == "blood" || name.ends_with("-blood");
    let edition = match name.strip_suffix("-blood").unwrap_or(&name) {
        "velvet" => "velvet",
        _ => "vamp",
    };
    (edition, threaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obsolete_indices_have_distinct_defaults_and_do_not_enable_flags() {
        for (tag, fallback) in [
            ("C", "sapphire"),
            ("AP", "system"),
            ("R", "3m"),
            ("M", "2000"),
            ("MB", "512mb"),
            ("E", "paste"),
        ] {
            for bad in ["", "-1", " 2 ", "bad", "99", "18446744073709551616"] {
                assert_eq!(indexed(tag, bad).unwrap().1, fallback);
            }
        }
        assert!(indexed("V", "2").is_none());
        assert_eq!(indexed("C", "2\t9").unwrap().1, "copper");
        assert_eq!(indexed("R", "+4").unwrap().1, "forever");
        assert_eq!(gaps("+7"), 7);
        assert_eq!(gaps(" 2 "), 0);
        assert_eq!(gaps("18446744073709551615"), 64);
        assert_eq!(gaps("18446744073709551616"), 0);
    }

    #[test]
    fn saved_scale_currency_and_icon_use_source_fallbacks() {
        for code in ["", "xxx", "XTS", "US", "123", "€"] {
            assert_eq!(currency(code), "USD");
        }
        assert_eq!(currency(" jpy "), "JPY");
        assert_eq!(currency("zzz"), "ZZZ");
        assert_eq!(scale(" XLarge "), "xlarge");
        assert_eq!(scale("tiny"), "default");
        assert_eq!(icon("VELVET-BLOOD"), ("velvet", true));
        assert_eq!(icon("velvet-blood-blood"), ("vamp", true));
        assert_eq!(icon("velvet"), ("velvet", false));
    }
}
