//! Switchblade v0.1.3 Bluetooth filtering. A name hit uses the shared
//! launcher score. Auxiliary terms and subsequences have lower weights.
use super::{Device, Kind, Snapshot};
use silex::search::Field;
use std::cmp::Reverse;

// Not every OS reports a peripheral class. Infer a search hint from the
// display name only. These hints never determine a connection target.
pub(super) fn keywords(name: &str) -> &'static str {
    const GROUPS: &[(&[&str], &str)] = &[
        (
            &["headphone", "headset", "wh-1000", "airpods max"],
            "headphones headphone headset",
        ),
        (
            &["airpods", "earbud", "earphone", "buds", "wf-1000"],
            "earbuds earbud",
        ),
        (&["speaker", "soundbar", "homepod"], "speaker"),
        (&["keyboard", "keychron", "mx keys"], "keyboard"),
        (&["mouse", "mx master", "mx anywhere"], "mouse"),
        (&["trackpad", "touchpad"], "trackpad touchpad"),
        (
            &["controller", "dualsense", "gamepad", "dualshock"],
            "controller gamepad",
        ),
    ];
    GROUPS
        .iter()
        .find_map(|(names, terms)| names.iter().any(|n| name.contains(n)).then_some(*terms))
        .unwrap_or_default()
}

fn score(device: &Device, terms: &[&str]) -> Option<i64> {
    if terms.is_empty() {
        return Some(0);
    }
    let name = Field::new(&device.label);
    let lower = device.label.to_lowercase();
    let aliases = keywords(&lower);
    let state = if device.active {
        "connected"
    } else {
        "disconnected"
    };
    let parts = device.battery_parts();
    terms.iter().try_fold(0, |total, &term| {
        let points = if let Some(m) = name.full(term, false, false) {
            m.score
        } else if aliases.contains(term)
            || state.contains(term)
            || (!parts.is_empty()
                && ("battery".contains(term)
                    || parts
                        .iter()
                        .any(|(level, _)| level.to_lowercase().contains(term))))
        {
            30
        } else {
            let mut chars = lower.chars();
            if !term.chars().all(|c| chars.any(|candidate| candidate == c)) {
                return None;
            }
            12
        };
        Some(total + points)
    })
}

pub(super) fn filtered<'a>(data: &'a Snapshot, filter: &str) -> Vec<&'a Device> {
    let query = filter.to_lowercase();
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut rows = data
        .devices
        .iter()
        .filter(|d| d.kind == Kind::Bluetooth)
        .filter_map(|d| score(d, &terms).map(|points| (d, points)))
        .collect::<Vec<_>>();
    // Providers may return unsorted snapshots. The stable sort preserves
    // input order for ties within the connected and disconnected sections.
    rows.sort_by_key(|(d, score)| (Reverse(*score), !d.active));
    rows.into_iter().map(|(d, _)| d).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names<'a>(data: &'a Snapshot, filter: &str) -> Vec<&'a str> {
        filtered(data, filter)
            .iter()
            .map(|d| d.label.as_str())
            .collect()
    }

    #[test]
    fn reference_name_kind_and_subsequence_queries() {
        let data = Snapshot::demo("bluetooth");
        assert_eq!(names(&data, "  MAGIC  key "), ["Magic Keyboard"]);
        assert_eq!(names(&data, "mouse"), ["MX Master 3S"]);
        assert_eq!(names(&data, "apds"), ["AirPods Pro"]);
        assert_eq!(names(&data, "gamepad"), ["DualSense Wireless Controller"]);
        assert_eq!(names(&data, "disconnected headset"), ["Sony WH-1000XM5"]);
        assert_eq!(names(&data, "keyboard disconnected"), ["Keychron Q1 Pro"]);
        assert!(names(&data, "mouse controller").is_empty());
        assert_eq!(names(&data, " ").len(), 6);
    }

    #[test]
    fn component_levels_are_searchable_only_when_reported() {
        let data = Snapshot::demo("bluetooth");
        assert_eq!(names(&data, "battery").len(), 4);
        assert_eq!(names(&data, "battery 24%"), ["MX Master 3S"]);
        assert_eq!(names(&data, "earbud case 65%"), ["AirPods Pro"]);
        assert_eq!(names(&data, "battery 82%"), ["AirPods Pro"]);
        assert!(names(&data, "headset battery").is_empty());
    }

    #[test]
    fn exact_names_outrank_aliases_then_connection_and_stable_order() {
        let mut data = Snapshot::demo("bluetooth");
        data.devices[3].label = "Mouse".into();
        assert_eq!(names(&data, "mouse"), ["Mouse", "MX Master 3S"]);
        data.devices[1].label = "MX Master".into();
        data.devices[3].label = "MX Anywhere".into();
        data.devices.swap(0, 3);
        assert_eq!(
            names(&data, "mouse"),
            ["MX Master", "MX Master 3S", "MX Anywhere"]
        );
        assert_eq!(names(&data, "")[0], "MX Master");
        assert!(names(&Snapshot::demo("audio"), "").is_empty());
    }
}
