//! Snapshot-derived commands. Slugs identify rows but never supply device arguments.
use super::{Device, Kind, Snapshot, battery, valid};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fmt::Write};

#[derive(Clone, Debug)]
pub struct DeviceCommand {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub keywords: String,
    pub device: Device,
    /// Desired Bluetooth state. Audio rows always select an endpoint.
    pub connect: bool,
}

fn component(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            write!(out, "%{b:02X}").unwrap();
        }
    }
    out
}

fn audio_hash(id: &str) -> String {
    let hash = Sha256::new()
        .chain_update(b"switchblade:audio-uid:v1:")
        .chain_update(id)
        .finalize();
    format!("{hash:x}")[..32].into()
}

/// Only stable, provider-generated identifiers may be bound before discovery.
/// An action still requires a matching endpoint in a fresh snapshot.
pub fn command_panel(key: &str) -> Option<&'static str> {
    if key.len() > 4096 {
        return None;
    }
    if audio_identity(key).is_some() {
        return Some("audio");
    }
    let address = key
        .strip_prefix("bt:connect:")
        .or_else(|| key.strip_prefix("bt:disconnect:"))?;
    (address.len() == 12
        && address
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && battery::identity(address).is_some())
    .then_some("bluetooth")
}

fn audio_identity(key: &str) -> Option<(&str, &str)> {
    let mut fields = key.split(':');
    let (
        "audio",
        dir @ ("in" | "out"),
        "usb" | "builtin" | "bluetooth" | "airplay" | "virtual" | "other",
        "h",
    ) = (
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
    )
    else {
        return None;
    };
    let hash = fields.next()?;
    let label = fields.next()?;
    if fields.next().is_some()
        || label.is_empty()
        || hash.len() != 32
        || !hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut decoded = Vec::new();
    let mut bytes = label.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut digit = || char::from(bytes.next()?).to_digit(16).map(|v| v as u8);
            decoded.push(digit()? * 16 + digit()?);
        } else {
            decoded.push(b);
        }
    }
    let name = std::str::from_utf8(&decoded).ok()?;
    (!name.chars().any(char::is_control) && component(name) == label).then_some((dir, hash))
}

fn audio_label(d: &Device) -> &str {
    // The demo panel already numbers identical names. Recreate their original
    // base names before assigning reference legacy occurrence keys.
    if d.id.is_empty() {
        match d.label.as_str() {
            "Studio Display Speakers 1" | "Studio Display Speakers 2" => {
                return "Studio Display Speakers";
            }
            "Studio Display Microphone 1" | "Studio Display Microphone 2" => {
                return "Studio Display Microphone";
            }
            _ => (),
        }
    }
    if d.label == d.id {
        "Audio Device"
    } else {
        &d.label
    }
}

impl Snapshot {
    /// Keep duplicate numbering stable across filters. Transport and command
    /// occurrence keys are intentionally independent of these visual ordinals.
    pub fn audio_row_label<'a>(&self, device: &'a Device) -> (&'a str, Option<usize>) {
        let name = audio_label(device);
        let mut count = 0;
        let mut ordinal = None;
        for other in &self.devices {
            if other.kind == device.kind && audio_label(other) == name {
                count += 1;
                if other.same_endpoint(device) {
                    ordinal = Some(count);
                }
            }
        }
        (name, ordinal.filter(|_| count > 1))
    }
}

fn audio_commands(devices: &[Device], kind: Kind, out: &mut Vec<DeviceCommand>) {
    let (dir, title, words) = if kind == Kind::Input {
        ("in", "Input", "input mic microphone")
    } else {
        ("out", "Output", "output speaker speakers")
    };
    let mut names = HashMap::new();
    let mut groups = HashMap::new();
    let mut ids = HashMap::new();
    let mut rows = Vec::new();
    for d in devices.iter().filter(|d| d.kind == kind) {
        if !d.id.is_empty() {
            if !valid(&d.id) {
                continue;
            }
            *ids.entry(&d.id).or_insert(0usize) += 1;
        }
        let name = audio_label(d);
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        let lower = name.to_lowercase();
        let bus = d.transport_keyword();
        *names.entry(lower.clone()).or_insert(0usize) += 1;
        let group = (lower, bus);
        let count = groups.entry(group.clone()).or_insert(0usize);
        *count += 1;
        rows.push((d, name, group, *count));
    }
    for (d, name, group, n) in rows {
        if ids.get(&d.id).is_some_and(|&count| count != 1) {
            continue;
        }
        let (wire, tag, keywords) = match group.1 {
            "usb" => ("usb", "USB", "usb"),
            "built-in" => ("builtin", "Built-in", "built-in builtin internal"),
            "bluetooth" => ("bluetooth", "Bluetooth", "bluetooth wireless"),
            "airplay" => ("airplay", "AirPlay", "airplay"),
            "virtual" => ("virtual", "Virtual", "virtual"),
            _ => ("other", "Other", ""),
        };
        let same = groups[&group];
        let label = match (same == names[&group.0], same == 1) {
            (true, true) => name.to_owned(),
            (true, false) => format!("{name} {n}"),
            (false, true) => format!("{name} ({tag})"),
            (false, false) => format!("{name} ({tag} {n})"),
        };
        let token = if d.id.is_empty() {
            n.to_string()
        } else {
            format!("h:{}", audio_hash(&d.id))
        };
        let mut detail = format!("Audio {title}");
        if wire != "other" {
            write!(detail, " · {tag}").unwrap();
        }
        if d.active {
            detail.push_str(" · Current");
        }
        out.push(DeviceCommand {
            key: format!("audio:{dir}:{wire}:{token}:{}", component(name)),
            title: format!("{title}: {label}"),
            detail,
            keywords: format!("audio sound switch use {name} {words} {keywords}")
                .trim_end()
                .to_lowercase(),
            device: d.clone(),
            connect: true,
        });
    }
}

fn bluetooth_key(d: &Device) -> Option<u64> {
    if !d.id.is_empty() {
        return battery::identity(&d.id);
    }
    // Reference fixture addresses are presentation keys only. The demo
    // Device retains an empty ID so none of its actions can reach the OS.
    Some(match d.label.as_str() {
        "AirPods Pro" => 0x021122334401,
        "Magic Keyboard" => 0x021122334402,
        "MX Master 3S" => 0x021122334403,
        "Sony WH-1000XM5" => 0x021122334404,
        "Keychron Q1 Pro" => 0x021122334405,
        "DualSense Wireless Controller" => 0x021122334406,
        _ => return None,
    })
}

fn bluetooth_keywords(label: &str) -> &'static str {
    let label = label.to_lowercase();
    for (words, clues) in [
        (
            "headphones headphone headset",
            &["headphone", "headset", "airpods max", "wh-1000"][..],
        ),
        ("earbuds earbud", &["earbud", "airpods", "buds"]),
        ("speaker", &["speaker"]),
        ("keyboard", &["keyboard", "keychron"]),
        ("mouse", &["mouse", "mx master"]),
        ("trackpad touchpad", &["trackpad", "touchpad"]),
        (
            "controller gamepad",
            &["controller", "gamepad", "dualsense"],
        ),
    ] {
        if clues.iter().any(|s| label.contains(s)) {
            return words;
        }
    }
    ""
}

impl Snapshot {
    pub fn commands(&self) -> Vec<DeviceCommand> {
        let mut out = Vec::new();
        audio_commands(&self.devices, Kind::Output, &mut out);
        audio_commands(&self.devices, Kind::Input, &mut out);
        for d in self.devices.iter().filter(|d| d.kind == Kind::Bluetooth) {
            let Some(addr) = bluetooth_key(d) else {
                continue;
            };
            if d.label.trim().is_empty() || d.label.chars().any(char::is_control) {
                continue;
            }
            let state = if d.active {
                "Connected"
            } else {
                "Not Connected"
            };
            let mut detail = format!("Bluetooth · {state}");
            if let Some(p) = d.battery.or(d.split[0]).or(d.split[1]) {
                write!(detail, " · {p}%").unwrap();
            }
            for connect in [!d.active, d.active] {
                let verb = if connect { "Connect" } else { "Disconnect" };
                let title = format!("{verb} {}", d.label);
                let kind = bluetooth_keywords(&d.label);
                out.push(DeviceCommand {
                    key: format!("bt:{}:{addr:012x}", verb.to_ascii_lowercase()),
                    keywords: format!("{title} {kind} bluetooth").to_lowercase(),
                    title,
                    detail: detail.clone(),
                    device: d.clone(),
                    connect,
                });
            }
        }
        out
    }

    /// Resolve only against a fresh snapshot. A renamed UID-bearing endpoint
    /// retains its direction and fingerprint. Never substitute a namesake.
    pub fn resolve_command(&self, key: &str) -> Option<DeviceCommand> {
        let identity = audio_identity(key);
        let mut matches = self.commands().into_iter().filter(|row| {
            row.key == key || identity.is_some() && audio_identity(&row.key) == identity
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_has_reference_order_titles_and_legacy_occurrences() {
        let audio = Snapshot::demo("audio");
        let rows = audio.commands();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].title, "Output: Studio Display Speakers 1");
        assert_eq!(rows[0].detail, "Audio Output · USB · Current");
        assert_eq!(rows[1].detail, "Audio Output · USB");
        assert_eq!(rows[1].key, "audio:out:usb:2:Studio%20Display%20Speakers");
        assert_eq!(rows[2].detail, "Audio Output · Built-in");
        assert_eq!(rows[3].title, "Output: AirPods Pro");
        assert!(rows[3].keywords.contains("bluetooth wireless"));
        assert_eq!(rows[4].detail, "Audio Input · USB · Current");
        assert_eq!(rows[4].title, "Input: Shure MV7");
        assert!(rows[4].keywords.contains("input mic microphone"));
        assert_eq!(rows[5].title, "Input: Studio Display Microphone 1");
        assert_eq!(rows[6].title, "Input: Studio Display Microphone 2");
        for row in &rows {
            let hit = audio.resolve_command(&row.key).unwrap();
            assert!(hit.connect && hit.device.same_endpoint(&row.device));
            assert!(hit.device.id.is_empty());
        }
    }

    #[test]
    fn opaque_audio_identity_survives_removal_reordering_and_rename() {
        let mut snapshot = Snapshot::default();
        let first = Device {
            id: "opaque-1".into(),
            label: "Zoë: 節".into(),
            bus: "usb",
            ..Snapshot::demo("audio").devices.remove(0)
        };
        let peer = Device {
            id: "opaque-2".into(),
            ..first.clone()
        };
        snapshot.devices = vec![
            Device {
                kind: Kind::Input,
                ..first.clone()
            },
            first.clone(),
            peer.clone(),
        ];
        let rows = snapshot.commands();
        let key = &rows[0].key;
        assert_eq!(
            key,
            "audio:out:usb:h:87b5626ad07e0aafb77d91833b1c38ef:Zo%C3%AB%3A%20%E7%AF%80"
        );
        assert_eq!(rows[0].title, "Output: Zoë: 節 1");
        assert_eq!(rows[2].title, "Input: Zoë: 節");
        assert!(!key.contains("opaque"));
        snapshot.devices.swap(1, 2);
        snapshot.devices[2].label = "Renamed".into();
        snapshot.devices[2].bus = "bluetooth";
        assert_eq!(
            snapshot.resolve_command(key).unwrap().title,
            "Output: Renamed"
        );
        assert!(
            snapshot
                .resolve_command(&key.replace(":usb:", ":unknown:"))
                .is_none()
        );
        assert!(
            snapshot
                .resolve_command(&key.replace("87b5", "87B5"))
                .is_none()
        );
        for bad in ["", "%0A", "%FF", "%0", "x:y", "%zz"] {
            let broken = format!("{}:{bad}", key.rsplit_once(':').unwrap().0);
            assert!(snapshot.resolve_command(&broken).is_none());
        }
        snapshot.devices.pop();
        assert!(snapshot.resolve_command(key).is_none());
        snapshot.devices.extend([first.clone(), first]);
        assert!(snapshot.resolve_command(key).is_none());
        assert!(snapshot.resolve_command(&rows[2].key).is_some());
    }

    #[test]
    fn duplicate_transport_tags_and_ordinals_are_cosmetic() {
        let mut snapshot = Snapshot::demo("audio");
        snapshot.devices.truncate(3);
        for (n, d) in snapshot.devices.iter_mut().enumerate() {
            d.label = "Headphones".into();
            d.id = format!("internal-{n}");
            d.bus = if n == 0 { "built-in" } else { "bluetooth" };
        }
        let rows = snapshot.commands();
        assert_eq!(rows[0].title, "Output: Headphones (Built-in)");
        assert_eq!(rows[1].title, "Output: Headphones (Bluetooth 1)");
        assert_eq!(rows[2].title, "Output: Headphones (Bluetooth 2)");
        snapshot.devices.swap(1, 2);
        assert_eq!(
            snapshot.resolve_command(&rows[1].key).unwrap().title,
            "Output: Headphones (Bluetooth 2)"
        );
        assert!(
            snapshot
                .resolve_command("audio:out:bluetooth:1:Headphones")
                .is_none()
        );
    }

    #[test]
    fn bluetooth_actions_preserve_both_verbs_and_desired_state() {
        let mut snapshot = Snapshot::demo("bluetooth");
        let rows = snapshot.commands();
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0].key, "bt:disconnect:021122334401");
        assert_eq!(rows[0].title, "Disconnect AirPods Pro");
        assert_eq!(rows[0].detail, "Bluetooth · Connected · 82%");
        assert_eq!(rows[1].key, "bt:connect:021122334401");
        assert!(rows[1].keywords.contains("earbuds earbud"));
        assert_eq!(rows[6].detail, "Bluetooth · Not Connected");
        assert_eq!(rows[8].detail, "Bluetooth · Not Connected · 12%");
        for pair in rows.as_chunks::<2>().0 {
            assert_eq!(pair[0].connect, !pair[0].device.active);
            assert_ne!(pair[0].connect, pair[1].connect);
            assert!(pair[0].device.same_endpoint(&pair[1].device));
            assert!(pair[0].device.id.is_empty());
        }
        snapshot.devices[0].active = false;
        snapshot.devices[0].battery = Some(76);
        let refreshed = snapshot.commands();
        assert_eq!(refreshed[0].key, rows[1].key);
        assert_eq!(refreshed[0].detail, "Bluetooth · Not Connected · 76%");
        assert!(!snapshot.resolve_command(&rows[0].key).unwrap().connect);
    }

    #[test]
    fn bluetooth_real_addresses_are_exact_and_case_only_is_not_headline() {
        let mut snapshot = Snapshot::demo("bluetooth");
        snapshot.devices.truncate(2);
        snapshot.devices[0].id = "02-11-22-33-44-AA".into();
        snapshot.devices[0].split = [None, None, Some(66)];
        snapshot.devices[1].id = "00:00:00:00:00:00".into();
        let rows = snapshot.commands();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].detail, "Bluetooth · Connected");
        assert_eq!(rows[0].key, "bt:disconnect:0211223344aa");
        assert!(
            snapshot
                .resolve_command("bt:connect:0211223344ab")
                .is_none()
        );
        snapshot.devices[0].label = "New name".into();
        assert_eq!(
            snapshot.resolve_command(&rows[1].key).unwrap().title,
            "Connect New name"
        );
    }
}
