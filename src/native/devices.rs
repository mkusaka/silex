//! Enumerate on demand. Device identities never come from a free-form query.
#[path = "devices/audio_profile.rs"]
mod audio_profile;
#[path = "devices/battery.rs"]
mod battery;
#[path = "devices/commands.rs"]
mod commands;
pub use commands::{DeviceCommand, command_panel};
#[path = "devices/core_audio.rs"]
mod core_audio;
#[path = "devices/mac_bluetooth.rs"]
mod mac_bluetooth;
#[path = "devices/pulse.rs"]
mod pulse;
#[path = "devices/windows_audio.rs"]
mod windows;
use super::{Result, apply, cmd, osascript, powershell, read};
use serde_json::Value;
use std::{env::consts::OS, process::Command};
pub(super) use windows::action as windows_action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Input,
    Output,
    Bluetooth,
}

#[derive(Clone, Debug)]
pub struct Device {
    id: String,
    pub label: String,
    pub kind: Kind,
    pub active: bool,
    pub battery: Option<u8>,
    split: [Option<u8>; 3],
    bus: &'static str,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    pub volume: Option<u8>,
    pub muted: Option<bool>,
    pub microphone_muted: Option<bool>,
}

impl Snapshot {
    /// An ordinal is cosmetic. Switching remains tied to the device identity.
    pub fn ordinal(&self, selected: &Device) -> Option<usize> {
        let mut count = 0;
        let mut index = None;
        for d in self
            .devices
            .iter()
            .filter(|d| d.kind == selected.kind && d.label.eq_ignore_ascii_case(&selected.label))
        {
            count += 1;
            if d.same_endpoint(selected) {
                index = Some(count);
            }
        }
        index.filter(|_| count > 1)
    }
    /// Use a unique shared hardware UID where available. Otherwise pair
    /// only an unambiguous name shared by one input and one output.
    pub fn paired(&self, selected: &Device) -> Option<&Device> {
        let other = match selected.kind {
            Kind::Bluetooth => return None,
            Kind::Output => Kind::Input,
            Kind::Input => Kind::Output,
        };
        if !selected.id.is_empty() && self.devices.iter().any(|d| d.same_endpoint(selected)) {
            let mut same = self
                .devices
                .iter()
                .filter(|d| d.kind == other && d.id == selected.id);
            if let Some(match_id) = same.next() {
                return same.next().is_none().then_some(match_id);
            }
        }
        let key = selected.label.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        let mut pair = None;
        let mut found = false;
        for d in &self.devices {
            if d.kind == Kind::Bluetooth || d.label.trim().to_lowercase() != key {
                continue;
            }
            if d.kind == other {
                if pair.replace(d).is_some() {
                    return None;
                }
            } else if found || !d.same_endpoint(selected) {
                return None;
            } else {
                found = true;
            }
        }
        if found { pair } else { None }
    }
    /// Demo rows deliberately have no usable OS identifier.
    pub fn demo(key: &str) -> Self {
        let row = |kind, name: &str, active, battery| Device {
            id: String::new(),
            label: name.into(),
            kind,
            active,
            battery,
            split: [None; 3],
            bus: "",
        };
        match key {
            "audio" => Self {
                devices: vec![
                    row(Kind::Output, "Studio Display Speakers 1", true, None),
                    row(Kind::Output, "Studio Display Speakers 2", false, None),
                    row(Kind::Output, "Mac Studio Speakers", false, None),
                    row(Kind::Output, "AirPods Pro", false, None),
                    row(Kind::Input, "Shure MV7", true, None),
                    row(Kind::Input, "Studio Display Microphone 1", false, None),
                    row(Kind::Input, "Studio Display Microphone 2", false, None),
                ],
                volume: Some(65),
                muted: Some(false),
                microphone_muted: Some(false),
            },
            "bluetooth" => Self {
                devices: vec![
                    Device {
                        split: [Some(82), Some(79), Some(65)],
                        ..row(Kind::Bluetooth, "AirPods Pro", true, None)
                    },
                    row(Kind::Bluetooth, "Magic Keyboard", true, Some(64)),
                    row(Kind::Bluetooth, "MX Master 3S", true, Some(24)),
                    row(Kind::Bluetooth, "Sony WH-1000XM5", false, None),
                    row(Kind::Bluetooth, "Keychron Q1 Pro", false, Some(12)),
                    row(
                        Kind::Bluetooth,
                        "DualSense Wireless Controller",
                        false,
                        None,
                    ),
                ],
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

fn valid(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && id.len() <= 512 && !id.chars().any(char::is_control)
}
fn address(id: &str) -> bool {
    let separator = if id.contains(':') { ':' } else { '-' };
    let parts = id.split(separator).collect::<Vec<_>>();
    parts.len() == 6
        && parts.iter().any(|part| *part != "00")
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn number(value: &Value) -> Option<u8> {
    let n = value
        .as_u64()
        .or_else(|| value.as_str()?.trim_end_matches('%').parse().ok())?;
    (n <= 100).then_some(n as u8)
}
fn array(raw: &str) -> Result<Vec<Value>> {
    serde_json::from_str(raw).map_err(|_| "Invalid device response".to_string())
}

fn transport_bus(value: &Value) -> &'static str {
    match value
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "bluetooth" | "bluez" | "bthenum" | "bth" | "bthledevice" => "bluetooth",
        "usb" => "usb",
        "hdaudio" | "acpi" | "root" | "platform" => "built-in",
        "swd" | "virtual" => "virtual",
        _ => "",
    }
}

impl Device {
    /// Hints for filtering and presentation only. Never route by transport.
    pub fn transport_keyword(&self) -> &'static str {
        if self.kind == Kind::Bluetooth {
            return "bluetooth";
        }
        if self.id.is_empty() {
            return match self.label.as_str() {
                "Studio Display Speakers 1"
                | "Studio Display Speakers 2"
                | "Studio Display Microphone 1"
                | "Studio Display Microphone 2"
                | "Shure MV7" => "usb",
                "Mac Studio Speakers" => "built-in",
                "AirPods Pro" => "bluetooth",
                _ => "",
            };
        }
        if !self.bus.is_empty() && self.bus != "virtual" {
            return self.bus;
        }
        let id = self.id.to_ascii_lowercase();
        let label = self.label.to_ascii_lowercase();
        for (name, clues) in [
            (
                "bluetooth",
                &["bluez", "bluetooth", "bthenum", "airpods"][..],
            ),
            ("airplay", &["airplay"]),
            (
                "virtual",
                &[
                    "virtual",
                    "blackhole",
                    "vbcable",
                    "voicemeeter",
                    "null-sink",
                ],
            ),
            ("usb", &["usb"]),
            ("built-in", &["built-in", "builtin", "built_in", "hdaudio"]),
        ] {
            if clues.iter().any(|s| id.contains(s) || label.contains(s)) {
                return name;
            }
        }
        self.bus
    }
    pub fn same_endpoint(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.id == other.id
            && (!self.id.is_empty() || self.label == other.label)
    }
    pub fn can_switch(&self) -> bool {
        (self.id.is_empty() || valid(&self.id)) && (self.kind != Kind::Bluetooth || OS != "windows")
    }
    fn command(&self, os: &str) -> Result<Command> {
        if !valid(&self.id) {
            return Err("Invalid device identifier".into());
        }
        if self.kind == Kind::Bluetooth {
            if !address(&self.id) {
                return Err("Invalid Bluetooth address".into());
            }
            let op = if self.active { "disconnect" } else { "connect" };
            return match os {
                "linux" => Ok(cmd("bluetoothctl", &[op, &self.id])),
                "macos" => Ok(cmd("blueutil", &[&format!("--{op}"), &self.id])),
                _ => Err("Use Windows Bluetooth Settings to change the connection.".into()),
            };
        }
        let input = self.kind == Kind::Input;
        match os {
            "linux" => Ok(cmd(
                "pactl",
                &[
                    if input {
                        "set-default-source"
                    } else {
                        "set-default-sink"
                    },
                    &self.id,
                ],
            )),
            "macos" => core_audio::switch(self),
            "windows" => Ok(windows::switch(input, &self.id)),
            _ => Err("No audio provider".into()),
        }
    }
    pub fn switch(&self) -> Result<String> {
        if OS == "macos" && self.kind == Kind::Bluetooth {
            return mac_bluetooth::switch(self);
        }
        apply(self.command(OS)?)
    }
}
pub(super) fn cycle_linux(input: bool) -> Result<String> {
    apply(pulse::next(input, pulse::read)?)
}
pub(super) fn cycle_macos(input: bool) -> Result<String> {
    apply(core_audio::next(if input {
        Kind::Input
    } else {
        Kind::Output
    })?)
}
pub fn volume(value: u8) -> Result<String> {
    if value > 100 {
        return Err("Volume exceeds 100%".into());
    }
    apply(match OS {
        "linux" => cmd(
            "pactl",
            &["set-sink-volume", "@DEFAULT_SINK@", &format!("{value}%")],
        ),
        "macos" => osascript(&format!("set volume output volume {value}")),
        "windows" => windows::volume(value),
        _ => return Err("No volume provider".into()),
    })
}
fn linux_audio(snapshot: &mut Snapshot, rows: Vec<Value>, kind: Kind, default: &str) {
    for device in rows {
        let id = device["name"].as_str().unwrap_or_default();
        let active = default.trim_end() == id;
        if !pulse::is_available(&device, kind, active) {
            continue;
        }
        if active {
            if kind == Kind::Input {
                snapshot.microphone_muted = device["mute"].as_bool()
            } else {
                snapshot.muted = device["mute"].as_bool();
                snapshot.volume = device["volume"].as_object().and_then(|channels| {
                    channels
                        .values()
                        .filter_map(|c| pulse::volume(&c["value_percent"]))
                        .max()
                });
            }
        }
        snapshot.devices.push(Device {
            id: id.into(),
            label: device["description"].as_str().unwrap_or(id).into(),
            kind,
            active,
            battery: None,
            split: [None; 3],
            bus: transport_bus(&device["properties"]["device.bus"]),
        });
    }
}
fn mac_settings(snapshot: &mut Snapshot, settings: &str) {
    let mut settings = settings.trim().split(',').map(str::trim);
    snapshot.volume = settings
        .next()
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|v| *v <= 100);
    snapshot.muted = settings.next().and_then(|v| v.parse().ok());
    snapshot.microphone_muted = settings
        .next()
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|v| *v <= 100)
        .map(|v| v == 0);
}
fn mac_snapshot(settings: Result<String>, devices: Result<Vec<Device>>) -> Result<Snapshot> {
    let mut snapshot = Snapshot {
        devices: devices?,
        ..Snapshot::default()
    };
    match settings {
        Ok(raw) => mac_settings(&mut snapshot, &raw),
        Err(error) if snapshot.devices.is_empty() => return Err(error),
        Err(_) => {}
    }
    Ok(snapshot)
}
fn windows_audio(snapshot: &mut Snapshot, json: &str) -> Result<()> {
    let data: Value = serde_json::from_str(json).map_err(|_| "Invalid audio response")?;
    snapshot.volume = number(&data["Volume"]);
    snapshot.muted = data["Muted"].as_bool();
    snapshot.microphone_muted = data["Mic"].as_bool();
    for d in data["Devices"].as_array().ok_or("Invalid audio devices")? {
        let id = d["ID"].as_str().unwrap_or_default();
        if !valid(id) {
            continue;
        }
        snapshot.devices.push(Device {
            id: id.into(),
            label: d["Name"].as_str().unwrap_or(id).into(),
            kind: match d["Type"].as_str() {
                Some("Playback") => Kind::Output,
                Some("Recording") => Kind::Input,
                _ => continue,
            },
            active: d["Default"] == true,
            battery: None,
            split: [None; 3],
            bus: transport_bus(&d["Bus"]),
        });
    }
    Ok(())
}
fn audio(os: &str) -> Result<Snapshot> {
    let mut snapshot = Snapshot::default();
    match os {
        "linux" => return pulse::inventory(pulse::read),
        "macos" => {
            let settings = read(osascript(
                "set s to get volume settings\nreturn {output volume of s, output muted of s, input volume of s}",
            ));
            let devices = if audio_profile::has_helper() {
                core_audio::devices(read)
            } else {
                audio_profile::devices()
            };
            return mac_snapshot(settings, devices);
        }
        "windows" => {
            let json = read(windows::snapshot())?;
            windows_audio(&mut snapshot, &json)?;
        }
        _ => return Err("No audio provider".into()),
    }
    Ok(snapshot)
}
fn paired_json(rows: Vec<Value>) -> Vec<Device> {
    let mut seen = std::collections::HashSet::new();
    rows.iter()
        .filter_map(|d| {
            let id = d["address"].as_str()?;
            let label = d["name"].as_str().unwrap_or(id).trim();
            if label.is_empty() || !address(id) || !seen.insert(battery::identity(id)?) {
                return None;
            }
            Some(Device {
                id: id.into(),
                label: label.into(),
                kind: Kind::Bluetooth,
                active: d["connected"] == true || d["connected"] == 1,
                battery: battery::percent(&d["battery"]),
                split: [None; 3],
                bus: "",
            })
        })
        .collect()
}
fn paired_linux(raw: &str, mut describe: impl FnMut(&str) -> String) -> Vec<Device> {
    let mut seen = std::collections::HashSet::new();
    raw.lines()
        .filter_map(|line| line.strip_prefix("Device ")?.split_once(' '))
        .filter(|(id, label)| {
            address(id)
                && !label.trim().is_empty()
                && battery::identity(id).is_some_and(|key| seen.insert(key))
        })
        .take(32)
        .map(|(id, label)| {
            let info = describe(id);
            let battery = info
                .lines()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix("Battery Percentage: ")?
                        .split_once('(')?
                        .1
                        .strip_suffix(')')?
                        .parse::<u8>()
                        .ok()
                })
                .filter(|v| (1..=100).contains(v));
            Device {
                id: id.into(),
                label: label.into(),
                kind: Kind::Bluetooth,
                active: info.lines().any(|l| l.trim() == "Connected: yes"),
                battery,
                split: [None; 3],
                bus: "",
            }
        })
        .collect()
}
fn bluetooth(os: &str) -> Result<Vec<Device>> {
    match os {
        "macos" => mac_bluetooth::discover(false),
        "linux" => {
            let raw = read(cmd("bluetoothctl", &["devices", "Paired"]))
                .or_else(|_| read(cmd("bluetoothctl", &["paired-devices"])))?;
            Ok(paired_linux(&raw, |id| {
                read(cmd("bluetoothctl", &["info", id])).unwrap_or_default()
            }))
        }
        "windows" => {
            let json = read(powershell(
                r#"
$rows = @(Get-PnpDevice -Class Bluetooth | ForEach-Object {
    if ($_.InstanceId -match '^BTH(?:LE|ENUM|LEENUM)\\DEV_([A-F0-9]{12})\\') {
        $address=$Matches[1] -replace '(..)(?=.)','$1:'
        $battery=(Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2' -ErrorAction SilentlyContinue).Data
        $active=(Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName 'DEVPKEY_Device_IsConnected' -ErrorAction SilentlyContinue).Data
        @{ address=$address; name=$_.FriendlyName; connected=$active; battery=$battery }
    }
})
ConvertTo-Json -InputObject $rows -Compress"#,
            ))?;
            Ok(paired_json(array(&json)?))
        }
        _ => Err("No Bluetooth provider".into()),
    }
}
/// Root search must never initiate a Bluetooth authorization prompt.
pub fn load_for_search(key: &str) -> Result<Snapshot> {
    if OS == "macos" && key == "audio" && !audio_profile::has_helper() {
        // Read-only devices have no root actions. Do not profile during search.
        return Ok(Snapshot::default());
    }
    if OS == "macos" && key == "bluetooth" {
        return Ok(Snapshot {
            devices: mac_bluetooth::discover(true)?,
            ..Default::default()
        });
    }
    load(key)
}
pub fn load(key: &str) -> Result<Snapshot> {
    match key {
        "audio" => audio(OS),
        "bluetooth" => Ok(Snapshot {
            devices: bluetooth(OS)?,
            ..Default::default()
        }),
        _ => Err("Unknown devices panel".into()),
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn demo_devices_have_no_operating_system_identifier() {
        for key in ["audio", "bluetooth"] {
            for device in super::Snapshot::demo(key).devices {
                for os in ["macos", "windows", "linux"] {
                    assert!(device.command(os).is_err());
                }
            }
        }
    }

    use super::*;
    #[test]
    fn paired_defaults_require_one_matching_input_and_output() {
        let mut s = Snapshot::demo("audio");
        let out = s.devices[3].clone();
        assert_eq!(s.devices.len(), 7);
        assert!(s.paired(&out).is_none());
        s.devices.push(Device {
            kind: Kind::Input,
            ..out.clone()
        });
        let input = s.paired(&out).unwrap().clone();
        assert_eq!(input.kind, Kind::Input);
        assert!(s.paired(&input).unwrap().same_endpoint(&out));
        assert!(s.paired(&s.devices[0]).is_none());
        s.devices.push(input.clone());
        assert!(s.paired(&out).is_none());
        assert!(s.paired(&input).is_none());
        let mut other = out.clone();
        other.id = "alternate".into();
        assert!(!other.same_endpoint(&out));
    }
    #[test]
    fn audio_excludes_monitors_and_captures_current_state() {
        let mut state = Snapshot::default();
        linux_audio(&mut state,array(r#"[{"name":"dev.monitor"},{"name":"dev","description":"Speakers","mute":false,"volume":{"left":{"value_percent":"64%"},"right":{"value_percent":"72%"}}}]"#).unwrap(),Kind::Output,"dev\n");
        assert_eq!(state.devices.len(), 1);
        assert!(state.devices[0].active);
        assert_eq!((state.volume, state.muted), (Some(72), Some(false)));
        assert_eq!(
            state.devices[0]
                .command("linux")
                .unwrap()
                .get_args()
                .next()
                .unwrap(),
            "set-default-sink"
        );
    }
    #[test]
    fn mac_volume_failure_keeps_endpoints_without_faking_mute_or_volume() {
        let demo = Snapshot::demo("audio");
        let count = demo.devices.len();
        let rows = mac_snapshot(Err("No volume settings".into()), Ok(demo.devices)).unwrap();
        assert_eq!(rows.devices.len(), count);
        assert_eq!(rows.volume, None);
        assert_eq!(rows.muted, None);
        assert_eq!(rows.microphone_muted, None);
        assert!(mac_snapshot(Err("No settings".into()), Ok(Vec::new())).is_err());
        assert!(mac_snapshot(Ok("80, false, 20".into()), Err("No inventory".into())).is_err());
    }

    #[test]
    fn mac_volume_rejects_fixed_and_out_of_range_controls() {
        let mut snapshot = Snapshot::default();
        mac_settings(&mut snapshot, "65, true, 0");
        assert_eq!(
            (snapshot.volume, snapshot.muted, snapshot.microphone_muted),
            (Some(65), Some(true), Some(true))
        );
        mac_settings(&mut snapshot, "missing value, false, 101");
        assert_eq!(
            (snapshot.volume, snapshot.muted, snapshot.microphone_muted),
            (None, Some(false), None)
        );
    }
    #[test]
    fn windows_directions_are_explicit_and_unknown_types_are_ignored() {
        let mut snapshot = Snapshot::default();
        windows_audio(
            &mut snapshot,
            r#"{"Volume":"61%","Muted":false,"Mic":true,"Devices":[
            {"ID":"out1","Name":"Headset","Type":"Playback","Default":true,"Bus":"USB"},
            {"ID":"out2","Name":"Headset","Type":"Playback","Default":false},
            {"ID":"unknown","Name":"Unknown","Type":"Other"},
            {"ID":"in1","Name":"Headset","Type":"Recording","Default":true}
        ]}"#,
        )
        .unwrap();
        assert_eq!(snapshot.volume, Some(61));
        assert_eq!(snapshot.devices[0].transport_keyword(), "usb");
        assert_eq!(snapshot.devices.len(), 3);
        assert_eq!(snapshot.ordinal(&snapshot.devices[1]), Some(2));
        assert_eq!(snapshot.devices[2].kind, Kind::Input);
        assert!(snapshot.paired(&snapshot.devices[2]).is_none());
    }
    #[test]
    fn duplicate_linux_descriptions_preserve_routing_ids() {
        let mut snapshot = Snapshot::default();
        linux_audio(&mut snapshot,array(r#"[{"name":"sink-01","description":"Studio"},{"name":"sink-02","description":"Studio"}]"#).unwrap(),Kind::Output,"sink-02");
        let active = &snapshot.devices[1];
        assert!(active.active);
        assert_eq!(snapshot.ordinal(active), Some(2));
        let command = active.command("linux").unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["set-default-sink", "sink-02"]
        );
    }
    #[test]
    fn bluetooth_address_and_action_are_bound_to_discovery() {
        let rows = paired_linux(
            "Device 11:22:33:44:55:66 My Keyboard\nDevice --help Not a device",
            |_| "Connected: yes\nBattery Percentage: 0x50 (80)".into(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].battery, Some(80));
        assert_eq!(
            rows[0].command("macos").unwrap().get_args().next().unwrap(),
            "--disconnect"
        );
        assert!(rows[0].command("windows").is_err());
        let paired=paired_json(array(r#"[{"name":"Audio","address":"aa-bb-cc-dd-ee-ff","connected":0},{"address":"oops"}]"#).unwrap());
        assert_eq!(paired.len(), 1);
        assert!(!paired[0].active);
        assert_eq!(
            paired[0]
                .command("linux")
                .unwrap()
                .get_args()
                .next()
                .unwrap(),
            "connect"
        );
    }
    #[test]
    fn names_are_never_inserted_into_powershell() {
        let mut device = Device {
            id: "a'; unexpected".into(),
            kind: Kind::Input,
            label: String::new(),
            active: false,
            battery: None,
            split: [None; 3],
            bus: "",
        };
        let win = device.command("windows").unwrap();
        assert!(
            !win.get_args()
                .any(|arg| arg.to_string_lossy().contains("unexpected"))
        );
        device.id = "--help".into();
        assert!(device.command("macos").is_err());
    }
}
