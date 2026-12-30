//! SwitchAudioSource JSON records pair an endpoint UID with its current numeric
//! CoreAudio ID. Resolve the UID again just before switching: names collide and
//! "-u" also accepts partial matches.
use super::{Device, Kind, Result, Value, cmd, read, valid};
use std::{collections::HashSet, process::Command};

fn direction(kind: Kind) -> Result<&'static str> {
    match kind {
        Kind::Output => Ok("output"),
        Kind::Input => Ok("input"),
        Kind::Bluetooth => Err("Not an audio endpoint".into()),
    }
}

struct Endpoint {
    device: Device,
    number: i32,
}

fn parse(raw: &str, kind: Kind) -> Result<Endpoint> {
    let data: Value = serde_json::from_str(raw).map_err(|_| "Invalid SwitchAudioSource JSON")?;
    if data["type"] != direction(kind)? {
        return Err("Unexpected audio direction".into());
    }
    let number = data["id"]
        .as_str()
        .and_then(|s| s.parse::<i32>().ok())
        .or_else(|| i32::try_from(data["id"].as_u64()?).ok())
        .filter(|n| *n > 0)
        .ok_or("Invalid audio device number")?;
    let id = data["uid"]
        .as_str()
        .filter(|s| valid(s) && *s != "(null)")
        .ok_or("Missing audio device UID")?;
    let label = data["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
        .ok_or("Invalid audio device label")?;
    Ok(Endpoint {
        number,
        device: Device {
            id: id.to_owned(),
            label: label.to_owned(),
            kind,
            active: false,
            battery: None,
            split: [None; 3],
            bus: "",
        },
    })
}

fn list(
    kind: Kind,
    browsing: bool,
    mut query: impl FnMut(Command) -> Result<String>,
) -> Result<Vec<Endpoint>> {
    let arg = direction(kind)?;
    let raw = query(cmd("SwitchAudioSource", &["-f", "json", "-a", "-t", arg]))?;
    let mut result = Vec::new();
    let mut uids = HashSet::new();
    let mut ids = HashSet::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let row = parse(line, kind)?;
        if !uids.insert(row.device.id.clone()) || !ids.insert(row.number) {
            return Err("Ambiguous audio device inventory".into());
        }
        result.push(row);
    }
    if !result.is_empty() {
        let current = query(cmd("SwitchAudioSource", &["-f", "json", "-c", "-t", arg]))
            .and_then(|raw| parse(raw.trim(), kind));
        let current = match current {
            Ok(current) => current,
            // A missing default does not invalidate the enumerated UIDs.
            Err(_) if browsing => return Ok(result),
            Err(error) => return Err(error),
        };
        if let Some(endpoint) = result
            .iter_mut()
            .find(|row| row.device.same_endpoint(&current.device))
        {
            endpoint.device.active = true;
        }
    }
    Ok(result)
}

pub(super) fn devices(mut query: impl FnMut(Command) -> Result<String>) -> Result<Vec<Device>> {
    let mut devices = Vec::new();
    let mut failure = None;
    for kind in [Kind::Output, Kind::Input] {
        match list(kind, true, &mut query) {
            Ok(rows) => devices.extend(rows.into_iter().map(|row| row.device)),
            Err(error) => failure = Some(error),
        }
    }
    if devices.is_empty()
        && let Some(error) = failure
    {
        return Err(error);
    }
    Ok(devices)
}

fn resolve(device: &Device, fresh: &[Endpoint]) -> Result<Command> {
    let row = fresh
        .iter()
        .find(|e| e.device.same_endpoint(device))
        .ok_or("Selected audio endpoint disconnected. Refresh devices.")?;
    Ok(cmd(
        "SwitchAudioSource",
        &["-t", direction(device.kind)?, "-i", &row.number.to_string()],
    ))
}

pub(super) fn switch(device: &Device) -> Result<Command> {
    resolve(device, &list(device.kind, false, read)?)
}

pub(super) fn next(kind: Kind) -> Result<Command> {
    let rows = list(kind, false, read)?;
    if rows.len() < 2 {
        return Err("No alternative device".into());
    }
    let next = rows
        .iter()
        .position(|r| r.device.active)
        .map_or(0, |i| (i + 1) % rows.len());
    resolve(&rows[next].device, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::devices::Snapshot;
    const FIRST: &str = r#"{"name":"Speakers","type":"output","id":"12","uid":"fixture-long"}"#;
    const SECOND: &str = r#"{"name":"Speakers","type":"output","id":"19","uid":"fixture"}"#;
    fn inventory(raw: &str, current: &str) -> Result<Vec<Endpoint>> {
        list(Kind::Output, false, |c| {
            assert_eq!(c.get_program(), "SwitchAudioSource");
            let query: Vec<_> = c.get_args().collect();
            assert_eq!(query[0], "-f");
            assert_eq!(query[1], "json");
            assert_eq!(query[3], "-t");
            assert_eq!(query[4], "output");
            match query[2].to_str().unwrap() {
                "-a" => Ok(raw.into()),
                "-c" => Ok(current.into()),
                _ => panic!("only discovery is permitted"),
            }
        })
    }
    #[test]
    fn partial_inventory_never_invents_a_default_or_relaxes_switch_validation() {
        let rows = devices(|command| {
            let args = command.get_args().collect::<Vec<_>>();
            if args[4] == "output" && args[2] == "-a" {
                Ok(FIRST.to_owned())
            } else {
                Err("No default or microphone".into())
            }
        })
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::Output);
        assert!(!rows[0].active);
        assert!(inventory(FIRST, "").is_err());
        assert!(devices(|_| Err("Disconnected".into())).is_err());
        assert!(devices(|_| Ok(String::new())).unwrap().is_empty());

        let mic = SECOND.replace("output", "input");
        let rows = devices(|command| {
            if command.get_args().last().unwrap() == "input" {
                Ok(mic.clone())
            } else {
                Ok(format!("{FIRST}\n{FIRST}"))
            }
        })
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::Input);
        assert!(rows[0].active);
    }

    #[test]
    fn duplicate_labels_use_exact_uids_and_refresh_numeric_ids() {
        let original = inventory(&format!("{FIRST}\n{SECOND}"), SECOND).unwrap();
        assert!(!original[0].device.active);
        assert!(original[1].device.active);
        let changed = SECOND.replace("19", "25").replace("Speakers", "Desk");
        let fresh = inventory(&format!("{changed}\n{FIRST}"), FIRST).unwrap();
        let command = resolve(&original[1].device, &fresh).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["-t", "output", "-i", "25"]
        );
        assert!(resolve(&original[1].device, &fresh[1..]).is_err());
        let mic = parse(
            r#"{"name":"Input","type":"input","id":"19","uid":"fixture"}"#,
            Kind::Input,
        )
        .unwrap();
        assert!(resolve(&mic.device, &fresh).is_err());
        let snapshot = Snapshot {
            devices: vec![
                original[0].device.clone(),
                original[1].device.clone(),
                mic.device,
            ],
            ..Default::default()
        };
        assert_eq!(snapshot.paired(&original[1].device).unwrap().label, "Input");
        assert_eq!(snapshot.ordinal(&original[0].device), Some(1));
        assert_eq!(snapshot.ordinal(&original[1].device), Some(2));
        assert_eq!(snapshot.ordinal(&snapshot.devices[2]), None);
    }
    #[test]
    fn invalid_or_ambiguous_records_do_not_select_a_target() {
        for invalid in [
            FIRST.replace("12", "0"),
            FIRST.replace("12", "-1"),
            FIRST.replace("12", "4294967295"),
            FIRST.replace("fixture-long", ""),
            FIRST.replace("output", "input"),
            "not json".into(),
        ] {
            assert!(inventory(&invalid, FIRST).is_err());
        }
        assert!(inventory(&format!("{FIRST}\n{}", SECOND.replace("19", "12")), FIRST).is_err());
        assert!(
            inventory(
                &format!("{FIRST}\n{}", SECOND.replace("fixture", "fixture-long")),
                FIRST
            )
            .is_err()
        );
        assert!(inventory("", "").unwrap().is_empty());
    }
}
