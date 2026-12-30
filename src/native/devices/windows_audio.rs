//! Windows PowerShell hosts a fixed Core Audio bridge. Endpoint IDs are
//! passed as data. Selection re-enumerates the requested direction.
use super::{Command, Result, powershell};

const BRIDGE: &str = include_str!("windows_audio.cs");

fn command(call: &str) -> Command {
    powershell(&format!(
        "Add-Type -TypeDefinition @'\n{BRIDGE}\n'@\n[SilexAudio]::{call}"
    ))
}

pub(super) fn snapshot() -> Command {
    command("Snapshot() | ConvertTo-Json -Depth 5 -Compress")
}

pub(super) fn switch(input: bool, id: &str) -> Command {
    let mut cmd = command(if input {
        "Switch($true, $env:SILEX_DEVICE_ID)"
    } else {
        "Switch($false, $env:SILEX_DEVICE_ID)"
    });
    cmd.env("SILEX_DEVICE_ID", id);
    cmd
}

pub(super) fn volume(value: u8) -> Command {
    command(&format!("SetVolume({value})"))
}

pub(in super::super) fn action(key: &str) -> Result<Command> {
    Ok(command(match key {
        "mic-mute" => "ToggleMicrophone()",
        "audio-next-input" => "Cycle($true)",
        "audio-next-output" => "Cycle($false)",
        _ => return Err("Unknown audio action".into()),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{Device, Kind, Snapshot, windows_audio};
    use super::*;

    fn script(cmd: &Command) -> &str {
        cmd.get_args().last().unwrap().to_str().unwrap()
    }

    #[test]
    fn routing_is_typed_and_never_interpolates_ids() {
        let id = "fixture '; exit 3; #";
        for (input, direction) in [(true, "$true"), (false, "$false")] {
            let cmd = switch(input, id);
            assert!(!script(&cmd).contains(id));
            assert!(script(&cmd).ends_with(&format!("Switch({direction}, $env:SILEX_DEVICE_ID)")));
            assert!(
                cmd.get_envs()
                    .any(|(k, v)| k == "SILEX_DEVICE_ID" && v == Some(id.as_ref()))
            );
        }
        assert!(script(&snapshot()).ends_with("Snapshot() | ConvertTo-Json -Depth 5 -Compress"));
        assert!(script(&volume(0)).ends_with("SetVolume(0)"));
        assert!(script(&volume(100)).ends_with("SetVolume(100)"));
        for (key, method) in [
            ("mic-mute", "ToggleMicrophone()"),
            ("audio-next-output", "Cycle($false)"),
            ("audio-next-input", "Cycle($true)"),
        ] {
            let cmd = super::super::windows_action(key).unwrap();
            assert!(script(&cmd).ends_with(method));
            assert!(!script(&cmd).contains("AudioDeviceCmdlets"));
            assert!(script(&cmd).encode_utf16().count() < 30000);
        }
        assert!(action("mic-mute;").is_err());
    }

    #[test]
    fn absent_direction_and_silent_device_are_distinct() {
        let mut s = Snapshot::default();
        windows_audio(
            &mut s,
            r#"{"Devices":[],"Volume":null,"Muted":null,"Mic":null}"#,
        )
        .unwrap();
        assert!(s.devices.is_empty() && s.volume.is_none() && s.microphone_muted.is_none());
        windows_audio(&mut s,r#"{"Devices":[{"ID":"a","Type":"Playback","Name":"Built-in","Default":true}],"Volume":0,"Muted":false,"Mic":null}"#).unwrap();
        assert_eq!(s.volume, Some(0));
        assert_eq!(s.muted, Some(false));
        assert!(s.microphone_muted.is_none());
        assert_eq!(s.devices[0].kind, Kind::Output);
        assert_eq!(s.devices[0].transport_keyword(), "built-in");
    }

    #[test]
    fn transport_hints_do_not_change_routing() {
        let demo = Snapshot::demo("audio");
        assert_eq!(
            demo.devices
                .iter()
                .map(Device::transport_keyword)
                .collect::<Vec<_>>(),
            ["usb", "usb", "built-in", "bluetooth", "usb", "usb", "usb"]
        );
        let mut d = demo.devices[0].clone();
        for (id, expected) in [
            ("alsa_output.usb-Example", "usb"),
            ("bluez_output.01", "bluetooth"),
            ("AirPlay:Output", "airplay"),
            ("BlackHole2ch", "virtual"),
            ("other", ""),
        ] {
            d.id = id.into();
            assert_eq!(d.transport_keyword(), expected);
            assert_eq!(d.id, id);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_bridge_compiles_and_selects_mock_endpoints_without_hardware() {
        let cases = include_str!("windows_audio_tests.cs");
        let script =
            format!("Add-Type -TypeDefinition @'\n{BRIDGE}\n{cases}\n'@\n[SilexAudioTests]::Run()");
        // The fixture compiles the entire C# bridge plus mocks in a fresh
        // PowerShell host. Leave the interactive reader's 8 s limit intact.
        let raw = crate::native::execute_bounded::<65_536>(powershell(&script), None, true, 60)
            .expect("Windows audio fixture failed");
        assert_eq!(raw.trim(), "ok");
    }
}
