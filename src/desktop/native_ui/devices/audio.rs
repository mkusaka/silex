//! Direction takes priority over discovery order. Loose matches only appear
//! when every direction has exhausted the exact matches.
use super::{Device, Kind, Snapshot};

pub(super) fn filtered<'a>(data: &'a Snapshot, query: &str) -> Vec<&'a Device> {
    let query = query.to_lowercase();
    let terms: Vec<_> = query.split_whitespace().collect();
    let mut exact = Vec::new();
    let mut loose = Vec::new();
    for (kind, words) in [
        (Kind::Output, "output speaker"),
        (Kind::Input, "input mic microphone"),
    ] {
        for device in data.devices.iter().filter(|d| d.kind == kind) {
            if terms.is_empty() {
                exact.push(device);
                continue;
            }
            let hay = format!(
                "{} {words} {}",
                device.label.to_lowercase(),
                device.transport_keyword()
            );
            if terms.iter().all(|term| hay.contains(term)) {
                exact.push(device);
            } else if exact.is_empty()
                && terms.iter().all(|term| {
                    let mut bytes = hay.bytes();
                    term.bytes().all(|byte| bytes.any(|next| next == byte))
                })
            {
                loose.push(device);
            }
        }
    }
    if exact.is_empty() { loose } else { exact }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_transport_and_abbreviations() {
        let data = Snapshot::demo("audio");
        for (term, count) in [
            ("  ", 7),
            ("studio", 5),
            ("mic", 3),
            ("output", 4),
            ("apds", 1),
            ("zzz", 0),
            ("usb", 5),
            (" USB   MIC ", 3),
            ("bluetooth output", 1),
            ("built-in", 1),
            ("speaker studio", 3),
        ] {
            assert_eq!(filtered(&data, term).len(), count, "{term}");
        }
        let rows = filtered(&data, "studio");
        assert_eq!(rows[0].kind, Kind::Output);
        assert_eq!(rows[4].kind, Kind::Input);
        assert_eq!(filtered(&data, "apds")[0].label, "AirPods Pro");
    }

    #[test]
    fn exact_hits_suppress_loose_rows_across_directions() {
        let mut data = Snapshot::demo("audio");
        data.devices[4].label = "APDS 東京".into();
        assert_eq!(filtered(&data, "apds").len(), 1);
        assert_eq!(filtered(&data, "apds")[0].kind, Kind::Input);
        assert_eq!(filtered(&data, "東京 mic").len(), 1);
    }
}
