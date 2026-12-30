//! Fixed commands for an explicit user action. Constructing the menu performs no I/O.
mod playing;
mod provider;
pub use playing::{NowPlaying, NowPlayingCache, Playback, now_s};
pub use provider::snapshot;
pub(crate) use provider::snapshot_command;
use std::process::Command;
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
        "play" => ("playerctl", &["play"]),
        "pause" => ("playerctl", &["pause"]),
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
        "play" => ("JavaScript",format!("{PLAYER}player.play();")),
        "pause" => ("JavaScript",format!("{PLAYER}player.pause();")),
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
    let (code, method) = match key {
        "play" => (0, "TryPlayAsync"),
        "pause" => (0, "TryPauseAsync"),
        "play-pause" => (14, "TryTogglePlayPauseAsync"),
        "next-track" => (11, "TrySkipNextAsync"),
        "previous-track" => (12, "TrySkipPreviousAsync"),
        "toggle-mute" => (8, ""),
        "volume-up" => (10, ""),
        "volume-down" => (9, ""),
        _ => return None,
    };
    let mut command = Command::new("powershell.exe");
    let mut script = String::new();
    if !method.is_empty() {
        // Only fall back for a missing session or an explicit rejection.
        // Once sent, errors or timeouts cannot safely trigger a second command.
        script = format!(
            "try {{\n{}\n}} catch {{ $session=$null }}\nif ($session) {{\n  if (Wait-SilexResult ($session.{method}()) ([bool])) {{ exit 0 }}\n}}\n",
            provider::WINDOWS_SESSION
        );
    }
    if code == 0 {
        script.push_str("throw 'No active player accepted this action'");
    } else {
        script.push_str(&format!(
            "{SHELL}$sent = [Media]::SendMessageTimeout($window, 0x0319, $window, [IntPtr]({code} -shl 16), 2, 1000, [ref]$result)\nif ($sent -eq [IntPtr]::Zero) {{ throw 'delivery failed' }}"
        ));
    }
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
    dispatch(std::env::consts::OS, key, |cmd, read, timeout| {
        crate::native::execute_bounded::<65536>(cmd, None, read, timeout)
    })
}

fn dispatch(
    os: &str,
    key: &str,
    mut execute: impl FnMut(Command, bool, u64) -> Result<String, String>,
) -> Result<(), String> {
    let mut command = plan(os, key)?;
    let rank = os == "linux" && command.get_program() == "playerctl";
    if rank
        && let Some(query) = snapshot_command(os)
        && let Ok(raw) = execute(query, true, 2)
        && let Some(track) = provider::linux(&raw, now_s())
        && let Some(instance) = track.bundle.strip_prefix("org.mpris.MediaPlayer2.")
        && !instance.is_empty()
        && instance.len() <= 255
        && !instance.starts_with('-')
        && instance
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        let mut target = Command::new("playerctl");
        target
            .arg("--player")
            .arg(instance)
            .args(command.get_args());
        command = target;
    }
    execute(command, false, if rank { 3 } else { 5 })
        .map(|_| ())
        .map_err(|_| "Media command failed. Check player, device and permissions.".into())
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

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    #[test]
    fn ranked_player_receives_one_targeted_action_without_shell_interpolation() {
        let mut calls = 0;
        dispatch("linux","pause",|cmd,read,timeout|{
            calls+=1;
            assert_eq!(cmd.get_program(),"playerctl");
            if read {
                assert_eq!(timeout,2);
                assert_eq!(cmd.get_args().next().unwrap(),"--all-players");
                return Ok("Paused|A||A||||\nPlaying|B|org.mpris.MediaPlayer2.B.instance123|Name ' ;|||0|0".replace('|',"\x1f"));
            }
            assert_eq!(timeout,3);
            assert_eq!(cmd.get_args().collect::<Vec<_>>(),["--player","B.instance123","pause"]);
            Ok(String::new())
        }).unwrap();
        assert_eq!(calls, 2);
    }

    #[test]
    fn invalid_targets_never_become_playerctl_options_or_shell_commands() {
        for bad in ["--help", "x,other", "bad; name", "../other", ""] {
            dispatch("linux", "play", |cmd, read, _| {
                if read {
                    return Ok(format!("Playing|B|org.mpris.MediaPlayer2.{bad}|Name|||0|0")
                        .replace('|', "\x1f"));
                }
                assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["play"]);
                Ok(String::new())
            })
            .unwrap();
        }
        assert!(dispatch("linux", "play;", |_, _, _| panic!("unknown action")).is_err());
    }

    #[test]
    fn explicit_transport_never_degrades_to_a_toggle() {
        for (key, method) in [("play", "TryPlayAsync"), ("pause", "TryPauseAsync")] {
            let cmd = plan("windows", key).unwrap();
            let source = cmd.get_args().last().unwrap().to_str().unwrap();
            assert!(source.contains(method));
            assert!(!source.contains("SendMessageTimeout"));
            let cmd = plan("macos", key).unwrap();
            let source = cmd.get_args().last().unwrap().to_str().unwrap();
            assert!(source.contains(&format!("player.{key}();")));
            assert!(!source.contains("player.playpause()"));
        }
        let mut count = 0;
        let result = dispatch("windows", "next-track", |cmd, read, _| {
            count += 1;
            assert!(!read);
            let script = cmd.get_args().last().unwrap().to_str().unwrap();
            assert!(script.contains("TrySkipNextAsync"));
            assert!(script.contains("exit 0"));
            Err("timeout".into())
        });
        assert!(result.is_err());
        assert_eq!(count, 1);
    }
}
