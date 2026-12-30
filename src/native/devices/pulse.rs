//! Keep the panel and the Next Input/Output shortcuts on the same inventory.
use super::{Kind, Result, Snapshot, Value, array, cmd, linux_audio, valid};
use std::process::Command;

pub(super) fn is_available(row: &Value, kind: Kind, active: bool) -> bool {
    let id = row["name"].as_str().unwrap_or_default();
    if !valid(id) || id.ends_with(".monitor") {
        return false;
    }
    if kind == Kind::Input
        && (row["properties"]["device.class"] == "monitor"
            || ["monitor_source", "monitor_of_sink"]
                .iter()
                .any(|&key| match &row[key] {
                    Value::String(v) => !matches!(v.as_str(), "" | "n/a" | "(null)"),
                    Value::Number(n) => n.as_u64().is_some_and(|n| n < u32::MAX as u64),
                    _ => false,
                }))
    {
        return false;
    }
    // A suspended sink can wake on selection. Only hide a disconnected
    // nondefault endpoint when all reported ports explicitly say no.
    active
        || !row["ports"].as_array().is_some_and(|ports| {
            !ports.is_empty()
                && ports.iter().all(|port| {
                    matches!(port["availability"].as_str(), Some("not available" | "no"))
                })
        })
}

pub(super) fn volume(v: &Value) -> Option<u8> {
    let n = v
        .as_u64()
        .or_else(|| v.as_str()?.trim_end_matches('%').parse::<u64>().ok())?;
    Some(n.min(100) as u8)
}

fn direction(kind: Kind, mut query: impl FnMut(Command) -> Result<String>) -> Result<Snapshot> {
    let (list, default) = match kind {
        Kind::Output => ("sinks", "get-default-sink"),
        Kind::Input => ("sources", "get-default-source"),
        _ => return Err("Unexpected audio direction".into()),
    };
    let mut list_command = cmd("pactl", &["-f", "json", "list", list]);
    list_command.env("LC_ALL", "C");
    let rows = array(&query(list_command)?)?;
    let mut snapshot = Snapshot::default();
    if !rows.is_empty() {
        let selected = query(cmd("pactl", &[default])).unwrap_or_default();
        linux_audio(&mut snapshot, rows, kind, &selected);
    }
    Ok(snapshot)
}

pub(super) fn inventory(mut query: impl FnMut(Command) -> Result<String>) -> Result<Snapshot> {
    let mut output = direction(Kind::Output, &mut query);
    let input = direction(Kind::Input, &mut query);
    match (&mut output, input) {
        (Ok(sink), Ok(mic)) => {
            sink.microphone_muted = mic.microphone_muted;
            sink.devices.extend(mic.devices);
            output
        }
        (Ok(sink), Err(error)) if sink.devices.is_empty() => Err(error),
        (Err(_), Ok(mic)) if !mic.devices.is_empty() => Ok(mic),
        _ => output,
    }
}

pub(super) fn next(input: bool, query: impl FnMut(Command) -> Result<String>) -> Result<Command> {
    let kind = if input { Kind::Input } else { Kind::Output };
    let snapshot = direction(kind, query)?;
    let current = snapshot
        .devices
        .iter()
        .find(|d| d.active)
        .ok_or("Unknown default audio endpoint")?;
    let ids: Vec<_> = snapshot.devices.iter().map(|d| d.id.as_str()).collect();
    let id = super::super::next_device(&ids, &current.id)?;
    let device = snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .ok_or("No alternative audio endpoint")?;
    device.command("linux")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(command: Command) -> Result<String> {
        assert_eq!(command.get_program(), "pactl");
        let args: Vec<_> = command.get_args().map(|s| s.to_str().unwrap()).collect();
        match args.as_slice(){
            ["-f","json","list","sinks"]=>Ok(r#"[
                {"name":"output","monitor_source":"output.monitor","volume":{"left":{"value_percent":"130%"}}},
                {"name":"offline","ports":[{"availability":"not available"}]},
                {"name":"other","state":"SUSPENDED","ports":[{"availability":"availability unknown"}]}
            ]"#.into()),
            ["-f","json","list","sources"]=>Ok(r#"[
                {"name":"speaker-loop","monitor_source":"output"},
                {"name":"default-mic","monitor_source":"n/a","mute":true},
                {"name":"custom","properties":{"device.class":"monitor"}},
                {"name":"disabled","monitor_of_sink":12},
                {"name":"mic2","monitor_source":null}
            ]"#.into()),
            ["get-default-source"]=>Ok("default-mic\n".into()),
            ["get-default-sink"]=>Ok("output\n".into()),
            _=>panic!("read-only fixture"),
        }
    }
    #[test]
    fn inventory_and_cycle_share_filters() {
        let snapshot = inventory(fixture).unwrap();
        assert_eq!(snapshot.devices.len(), 4);
        assert_eq!(snapshot.volume, Some(100));
        assert_eq!(snapshot.microphone_muted, Some(true));
        assert_eq!(
            next(false, fixture).unwrap().get_args().collect::<Vec<_>>(),
            ["set-default-sink", "other"]
        );
        assert_eq!(
            next(true, fixture).unwrap().get_args().collect::<Vec<_>>(),
            ["set-default-source", "mic2"]
        );
    }
    #[test]
    fn missing_input_and_missing_default_do_not_hide_output() {
        let out = inventory(|c| {
            if c.get_args().last().unwrap() == "sources" {
                Err("No sources".into())
            } else {
                fixture(c)
            }
        })
        .unwrap();
        assert_eq!(out.devices.len(), 2);
        let no_default = |c: Command| {
            if c.get_args().len() == 1 {
                Err("No default".into())
            } else {
                fixture(c)
            }
        };
        let rows = inventory(no_default).unwrap();
        assert_eq!(rows.devices.len(), 4);
        assert!(!rows.devices.iter().any(|d| d.active));
        assert!(next(false, no_default).is_err());
        assert!(inventory(|_| Err("Unavailable".into())).is_err());
    }
}
