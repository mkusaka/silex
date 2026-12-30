//! Supplemental telemetry may only decorate an already paired device.
use super::{Device, Result, Value, address, cmd};
use std::process::Command;

impl Device {
    pub fn battery_parts(&self) -> Vec<(String, u8)> {
        let mut parts = Vec::new();
        let [left, right, case] = self.split;
        if let Some(p) = left {
            parts.push((format!("L {p}%"), p));
        }
        if let Some(p) = right {
            parts.push((format!("R {p}%"), p));
        }
        if parts.is_empty()
            && let Some(p) = self.battery
        {
            parts.push((format!("{p}%"), p));
        }
        if let Some(p) = case {
            parts.push((format!("Case {p}%"), p));
        }
        parts
    }
}

pub(super) fn identity(raw: &str) -> Option<u64> {
    if !address(raw) && !(raw.len() == 12 && raw.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    u64::from_str_radix(&raw.replace([':', '-'], ""), 16)
        .ok()
        .filter(|v| *v != 0)
}

pub(super) fn percent(raw: &Value) -> Option<u8> {
    let n = if let Some(n) = raw.as_u64() {
        u8::try_from(n).ok()?
    } else {
        let text = raw.as_str()?.trim();
        let digits = text.strip_suffix('%').unwrap_or(text).trim_end();
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()?
    };
    (1..=100).contains(&n).then_some(n)
}

fn connected(devices: &mut [Device], id: u64) -> Option<&mut Device> {
    devices
        .iter_mut()
        .find(|d| d.active && identity(&d.id) == Some(id))
}

fn profiler(devices: &mut [Device], raw: &str) {
    let Ok(data) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    for item in data["SPBluetoothDataType"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|controller| controller["device_connected"].as_array())
        .flatten()
        .filter_map(Value::as_object)
        .flat_map(|row| row.values())
    {
        let Some(device) = item["device_address"]
            .as_str()
            .and_then(identity)
            .and_then(|id| connected(devices, id))
        else {
            continue;
        };
        device.battery = percent(&item["device_batteryLevelMain"]).or(device.battery);
        device.split = [
            "device_batteryLevelLeft",
            "device_batteryLevelRight",
            "device_batteryLevelCase",
        ]
        .map(|field| percent(&item[field]));
    }
}

fn missing(d: &Device) -> bool {
    d.active && d.battery.is_none() && d.split == [None; 3]
}

// Read top-level properties from ioreg -d 1. Keep fields scoped to one
// object so a missing address cannot carry over to another peripheral.
fn hid(devices: &mut [Device], raw: &str) {
    for object in raw.split("+-o ").skip(1) {
        let field = |name: &str| {
            object.lines().find_map(|line| {
                let (key, value) = line
                    .trim_start_matches([' ', '|', '\t'])
                    .split_once(" = ")?;
                (key.strip_prefix('"')?.strip_suffix('"')? == name).then_some(value.trim())
            })
        };
        let key = |name| identity(field(name)?.strip_prefix('"')?.strip_suffix('"')?);
        let Some(device) = key("DeviceAddress")
            .or_else(|| key("SerialNumber"))
            .and_then(|id| connected(devices, id))
            .filter(|d| missing(d))
        else {
            continue;
        };
        let Some(level) =
            field("BatteryPercent").and_then(|s| serde_json::from_str::<Value>(s).ok())
        else {
            continue;
        };
        // A stored integer 1 means 1%, while a stored float 1.0 means 100%.
        device.battery = if level.is_f64() {
            level
                .as_f64()
                .filter(|v| *v > 0. && *v <= 1.)
                .map(|v| (v * 100.).round() as u8)
                .filter(|p| *p != 0)
        } else {
            percent(&level)
        };
    }
}

pub(super) fn enrich(devices: &mut [Device], mut read: impl FnMut(Command) -> Result<String>) {
    if devices.iter().any(|d| d.active)
        && let Ok(raw) = read(cmd(
            "/usr/sbin/system_profiler",
            &["SPBluetoothDataType", "-json"],
        ))
    {
        profiler(devices, &raw);
    }
    if devices.iter().any(missing)
        && let Ok(raw) = read(cmd(
            "/usr/sbin/ioreg",
            &["-r", "-d", "1", "-l", "-w", "0", "-k", "BatteryPercent"],
        ))
    {
        hid(devices, &raw);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Snapshot, array, paired_json, paired_linux};
    use super::*;

    #[test]
    fn split_buds_replace_combined_without_hiding_the_case() {
        let mut buds = Snapshot::demo("bluetooth").devices.remove(0);
        assert_eq!(buds.battery, None);
        assert_eq!(
            buds.battery_parts(),
            [
                ("L 82%".into(), 82),
                ("R 79%".into(), 79),
                ("Case 65%".into(), 65)
            ]
        );
        buds.battery = Some(76);
        buds.split = [None, Some(8), Some(92)];
        assert_eq!(
            buds.battery_parts(),
            [("R 8%".into(), 8), ("Case 92%".into(), 92)]
        );
        buds.split[1] = None;
        assert_eq!(
            buds.battery_parts(),
            [("76%".into(), 76), ("Case 92%".into(), 92)]
        );
        buds.battery = None;
        assert_eq!(buds.battery_parts(), [("Case 92%".into(), 92)]);
    }

    #[test]
    fn battery_sentinels_are_independent_of_audio_volume() {
        for invalid in
            array(r#"[null,0,-1,101,0.9,"-",false,"0%","100%%","-1","110","3.5%"]"#).unwrap()
        {
            assert_eq!(percent(&invalid), None);
        }
        assert_eq!(percent(&Value::from(" 100 % ")), Some(100));
        assert_eq!(percent(&Value::from(1)), Some(1));
        let rows = paired_linux(
            "Device 00:00:00:00:00:00 Invalid\nDevice 02:11:22:33:44:AA Keys\nDevice 02:11:22:33:44:aa Duplicate",
            |_| "Battery Percentage: 0x00 (0)".into(),
        );
        assert_eq!(rows.len(), 1);
        assert!(rows[0].battery_parts().is_empty());
    }

    fn paired() -> Vec<Device> {
        paired_json(
            array(
                r#"[
          {"address":"02-11-22-33-44-a1","name":"Audio","connected":true},
          {"address":"02:11:22:33:44:A1","name":"Duplicate","connected":1},
          {"address":"02-11-22-33-44-a2","name":"Audio","connected":1},
          {"address":"02-11-22-33-44-a3","name":"Offline","connected":0},
          {"address":"02-11-22-33-44-a4","name":"","connected":1}
        ]"#,
            )
            .unwrap(),
        )
    }

    #[test]
    fn telemetry_enriches_active_exact_addresses_only() {
        let mut rows = paired();
        assert_eq!(rows.len(), 3);
        let source = r#"{"SPBluetoothDataType":[{"device_connected":[
          {"Other name":{"device_address":"02:11:22:33:44:A1","device_batteryLevelMain":"65%",
           "device_batteryLevelLeft":100,"device_batteryLevelRight":"98%","device_batteryLevelCase":"0%"}},
          {"Audio":{"device_address":"02:11:22:33:44:A3","device_batteryLevelMain":"70%"}},
          {"Audio":{"device_address":"02:11:22:33:44:A4","device_batteryLevelMain":"80%"}}
        ]}]}"#;
        let mut calls = 0;
        enrich(&mut rows, |cmd| {
            calls += 1;
            match cmd.get_program().to_str().unwrap() {
                "/usr/sbin/system_profiler" => Ok(source.into()),
                "/usr/sbin/ioreg" => Ok(r#"+-o Keys
                    "BatteryPercent" = 1
                    "SerialNumber" = "0211223344A2"
                    +-o Speaker
                    "BatteryPercent" = 99
                    "DeviceAddress" = "02:11:22:33:44:A1"
                "#
                .into()),
                other => panic!("unknown helper {other}"),
            }
        });
        assert_eq!(calls, 2);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].battery, Some(65));
        assert_eq!(rows[0].split, [Some(100), Some(98), None]);
        assert_eq!(rows[1].battery, Some(1));
        assert!(rows[2].battery_parts().is_empty());
        enrich(&mut rows, |_| Ok(source.into()));
        assert_eq!(rows[1].battery, Some(1));
    }

    #[test]
    fn hid_fields_never_cross_object_boundaries() {
        let mut rows = paired();
        enrich(&mut rows, |_| Err("unavailable".into()));
        profiler(&mut rows, "truncated");
        hid(
            &mut rows,
            r#"+-o First
           "DeviceAddress" = "02:11:22:33:44:A1"
        +-o Second
           "BatteryPercent" = 92
        +-o Third
           "BatteryPercent" = 0.75
           "DeviceAddress" = "02:11:22:33:44:A2""#,
        );
        assert_eq!(rows[0].battery, None);
        assert_eq!(rows[1].battery, Some(75));
        for d in &mut rows {
            d.active = false;
        }
        enrich(&mut rows, |_| panic!("no connected device"));
    }
}
