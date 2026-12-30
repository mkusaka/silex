//! system_profiler has names and channel counts, but no stable CoreAudio UID.
//! Its row identities deliberately cannot become switch targets or favorites.
use super::{Device, Kind, Result, Value, cmd, read};

pub(super) fn has_helper() -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .filter(|dir| dir.is_absolute())
            .any(|dir| dir.join("SwitchAudioSource").is_file())
    })
}

pub(super) fn devices() -> Result<Vec<Device>> {
    parse(&read(cmd(
        "/usr/sbin/system_profiler",
        &["SPAudioDataType", "-json", "-detailLevel", "mini"],
    ))?)
}

fn transport(raw: &Value) -> &'static str {
    let value = raw.as_str().unwrap_or_default().to_ascii_lowercase();
    match value.trim_start_matches("coreaudio_device_type_") {
        "bluetooth" | "bluetoothle" => "bluetooth",
        "airplay" => "airplay",
        "usb" => "usb",
        "built-in" | "builtin" | "built_in" => "built-in",
        "virtual" | "aggregate" => "virtual",
        _ => "",
    }
}

fn parse(raw: &str) -> Result<Vec<Device>> {
    const INVALID: &str = "Invalid audio profile";
    let json: Value = serde_json::from_str(raw).map_err(|_| INVALID)?;
    let groups = json["SPAudioDataType"].as_array().ok_or(INVALID)?;
    let mut output = Vec::new();
    let mut input = Vec::new();
    for (i, row) in groups
        .iter()
        .flat_map(|group| {
            group["_items"]
                .as_array()
                .map_or(std::slice::from_ref(group), Vec::as_slice)
        })
        .enumerate()
    {
        if i >= 512 {
            return Err(INVALID.into());
        }
        let Some(label) = row["_name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        else {
            continue;
        };
        for (kind, channels, default, destination) in [
            (
                Kind::Output,
                "coreaudio_device_output",
                "coreaudio_default_audio_output_device",
                &mut output,
            ),
            (
                Kind::Input,
                "coreaudio_device_input",
                "coreaudio_default_audio_input_device",
                &mut input,
            ),
        ] {
            let count = row[channels]
                .as_u64()
                .or_else(|| row[channels].as_str()?.parse().ok());
            let active = row[default] == "spaudio_yes" || row[default] == true;
            if !count.map_or(active, |n| n > 0) {
                continue;
            }
            destination.push(Device {
                // A leading dash fails valid() even if a helper appears later.
                id: format!("-profile:{i}"),
                label: label.into(),
                kind,
                active,
                bus: transport(&row["coreaudio_device_transport"]),
                battery: None,
                split: [None; 3],
            });
        }
    }
    output.extend(input);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::devices::Snapshot;

    #[test]
    fn profile_keeps_channels_separate_without_creating_commands() {
        let devices = parse(
            r#"{"SPAudioDataType":[{"_items":[
          {"_name":"Dock","coreaudio_device_output":2,"coreaudio_device_input":"1",
           "coreaudio_device_transport":"coreaudio_device_type_usb",
           "coreaudio_default_audio_input_device":"spaudio_yes"},
          {"_name":"Dock","coreaudio_device_output":"2",
           "coreaudio_default_audio_output_device":"spaudio_yes"},
          {"_name":"Hidden","coreaudio_device_input":0},
          {"_name":"Invalid\nName","coreaudio_device_output":1},
          {"_name":"No channels"}
        ]}]}"#,
        )
        .unwrap();
        let snapshot = Snapshot {
            devices,
            ..Default::default()
        };
        assert_eq!(snapshot.devices.len(), 3);
        let first = &snapshot.devices[0];
        assert!(!first.active);
        assert_eq!(first.transport_keyword(), "usb");
        assert_eq!(snapshot.ordinal(first), Some(1));
        assert_eq!(snapshot.ordinal(&snapshot.devices[1]), Some(2));
        assert!(snapshot.devices[1].active);
        assert!(snapshot.devices[2].active);
        assert_eq!(snapshot.devices[2].kind, Kind::Input);
        assert!(snapshot.commands().is_empty());
        for device in &snapshot.devices {
            assert!(!device.can_switch());
            assert!(device.command("macos").is_err());
        }
    }

    #[test]
    fn profile_handles_flat_devices_and_rejects_malformed_or_excessive_inventories() {
        let devices=parse(r#"{"SPAudioDataType":[{"_name":"Remote","coreaudio_device_transport":"AirPlay","coreaudio_default_audio_output_device":true}]}"#).unwrap();
        assert_eq!(devices[0].transport_keyword(), "airplay");
        assert!(parse("{}").is_err());
        let large = serde_json::json!({"SPAudioDataType":vec![Value::Null;513]});
        assert!(parse(&large.to_string()).is_err());
    }
}
