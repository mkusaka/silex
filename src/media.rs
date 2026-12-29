//! Fixed commands for an explicit user action. Constructing the menu performs no I/O.
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const COMMANDS: &[(&str, &str)] = &[
    ("play-pause", "Play / Pause Media"),
    ("next-track", "Next Track"),
    ("previous-track", "Previous Track"),
    ("toggle-mute", "Toggle Mute"),
    ("volume-up", "Volume Up"),
    ("volume-down", "Volume Down"),
];

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

fn linux(key: &str) -> Option<Command> {
    let (program, args): (&str, &[&str]) = match key {
        "play-pause" => ("playerctl", &["play-pause"]),
        "next-track" => ("playerctl", &["next"]),
        "previous-track" => ("playerctl", &["previous"]),
        "toggle-mute" => ("wpctl", &["set-mute", SINK, "toggle"]),
        "volume-up" => ("wpctl", &["set-volume", "--limit", "1.0", SINK, "10%+"]),
        "volume-down" => ("wpctl", &["set-volume", SINK, "10%-"]),
        _ => return None,
    };
    let mut command = Command::new(program);
    command.args(args);
    Some(command)
}

const PLAYER: &str = r#"
const players = [];
for (const name of ["Music", "Spotify"]) {
    try {
        const app = Application(name);
        if (app.running()) players.push(app);
    } catch (_) {}
}
if (!players.length) throw Error("No running player");
const player = players.filter(function (app) {
    return app.playerState() === "playing";
})[0] || players[0];
"#;

fn macos(key: &str) -> Option<Command> {
    let (language, script) = match key {
        "play-pause" => ("JavaScript", format!("{PLAYER}player.playpause();")),
        "next-track" => ("JavaScript", format!("{PLAYER}player.nextTrack();")),
        "previous-track" => ("JavaScript", format!("{PLAYER}player.previousTrack();")),
        "toggle-mute" => ("AppleScript", "set volume output muted (not (output muted of (get volume settings)))".into()),
        "volume-up" => ("AppleScript", "set v to (output volume of (get volume settings)) + 10\nif v > 100 then set v to 100\nset volume output volume v".into()),
        "volume-down" => ("AppleScript", "set v to (output volume of (get volume settings)) - 10\nif v < 0 then set v to 0\nset volume output volume v".into()),
        _ => return None,
    };
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-l", language, "-e", &script]);
    Some(command)
}

// Send WM_APPCOMMAND to the shell. No simulated input or foreground-window selection.
const SHELL: &str = r#"$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Media {
    [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(
        IntPtr hwnd, uint msg, IntPtr sender, IntPtr command,
        uint flags, uint timeout, out UIntPtr result);
}
'@
$window = [Media]::GetShellWindow()
if ($window -eq [IntPtr]::Zero) { throw 'no shell' }
$result = [UIntPtr]::Zero
"#;

fn windows(key: &str) -> Option<Command> {
    let code: i32 = match key {
        "play-pause" => 14,
        "next-track" => 11,
        "previous-track" => 12,
        "toggle-mute" => 8,
        "volume-up" => 10,
        "volume-down" => 9,
        _ => return None,
    };
    let mut command = Command::new("powershell.exe");
    let script = format!(
        "{SHELL}$sent = [Media]::SendMessageTimeout($window, 0x0319, $window, [IntPtr]({code} -shl 16), 2, 1000, [ref]$result)\nif ($sent -eq [IntPtr]::Zero) {{ throw 'delivery failed' }}"
    );
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    Some(command)
}

fn plan(os: &str, key: &str) -> Result<Command, String> {
    match os {
        "linux" => linux(key),
        "macos" => macos(key),
        "windows" => windows(key),
        _ => return Err("Media controls are unsupported on this platform".into()),
    }
    .ok_or_else(|| "Unknown media action".into())
}

/// Dispatch one action. Success indicates delivery, not a confirmed player state.
pub fn run(key: &str) -> Result<(), String> {
    let mut command = plan(std::env::consts::OS, key)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| format!("Cannot start {}", command.get_program().to_string_lossy()))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                return Err("Media command failed. Check player, device and permissions.".into());
            }
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Media command timed out or was interrupted".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(os: &str, key: &str) -> Vec<String> {
        let cmd = plan(os, key).unwrap();
        std::iter::once(cmd.get_program())
            .chain(cmd.get_args())
            .map(|s| s.to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn every_menu_action_is_mapped_without_running_a_process() {
        let linux = [
            "playerctl play-pause",
            "playerctl next",
            "playerctl previous",
            "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle",
            "wpctl set-volume --limit 1.0 @DEFAULT_AUDIO_SINK@ 10%+",
            "wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-",
        ];
        let mac = [
            "player.playpause()",
            "player.nextTrack()",
            "player.previousTrack()",
            "output muted (not",
            "+ 10",
            "- 10",
        ];
        let win = [14, 11, 12, 8, 10, 9];
        assert_eq!(COMMANDS.len(), linux.len());
        for (i, &(key, _)) in COMMANDS.iter().enumerate() {
            assert_eq!(args("linux", key).join(" "), linux[i]);
            let apple = args("macos", key);
            assert_eq!(apple[0], "/usr/bin/osascript");
            assert_eq!(apple[2], if i < 3 { "JavaScript" } else { "AppleScript" });
            assert!(apple[4].contains(mac[i]));
            let windows = args("windows", key);
            assert_eq!(
                &windows[..4],
                [
                    "powershell.exe",
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command"
                ]
            );
            assert!(windows[4].contains(&format!("({} -shl 16)", win[i])));
        }
    }

    #[test]
    fn no_implicit_or_partial_actions() {
        for os in ["linux", "macos", "windows"] {
            for key in [
                "",
                "volume",
                "volume-up ",
                "next-track\n",
                "Play / Pause Media",
                "--help",
            ] {
                assert!(plan(os, key).is_err());
            }
        }
        assert!(plan("other", "play-pause").is_err());
    }
}
