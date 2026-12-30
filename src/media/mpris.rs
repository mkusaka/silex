//! MPRIS fallback for hosts without a usable playerctl. Never activate a service.
use super::{NowPlaying, Playback, now_s, provider, snapshot_command};
use serde_json::Value;
use std::{process::Command, time::Instant};

const PATH: &str = "/org/mpris/MediaPlayer2";
const INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

fn instance(bus: &str) -> Option<&str> {
    let name = bus.strip_prefix("org.mpris.MediaPlayer2.")?;
    (bus.len() <= 255
        && !name.starts_with('-')
        && name.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        }))
    .then_some(name)
}

fn busctl(args: &[&str]) -> Command {
    let mut cmd = Command::new("busctl");
    cmd.args(["--user", "--auto-start=no", "--timeout=1s", "--no-pager"])
        .args(args);
    cmd
}

fn from_dbus(bus: &str, raw: &str, now: i64) -> Option<NowPlaying> {
    let data: Value = serde_json::from_str(raw).ok()?;
    if data["type"] != "a{sv}" {
        return None;
    }
    let props = &data["data"][0];
    let metadata = &props["Metadata"]["data"];
    let text = |value: &Value| provider::clean(value.as_str().unwrap_or_default());
    Some(NowPlaying {
        playback: Playback::parse(props["PlaybackStatus"]["data"].as_str()?),
        app: instance(bus)?.into(),
        bundle: bus.into(),
        art_path: text(&metadata["mpris:artUrl"]["data"]),
        title: text(&metadata["xesam:title"]["data"]),
        artist: text(&metadata["xesam:artist"]["data"][0]),
        album: text(&metadata["xesam:album"]["data"]),
        pos_ms: props["Position"]["data"].as_i64().unwrap_or_default() / 1000,
        dur_ms: metadata["mpris:length"]["data"]
            .as_i64()
            .unwrap_or_default()
            / 1000,
        synced_s: now,
        fetched_s: now,
        ..NowPlaying::default()
    })
}

pub(super) enum Source {
    Playerctl,
    Bus,
}

fn properties(name: &str) -> Command {
    busctl(&[
        "--json=short",
        "call",
        name,
        PATH,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        "s",
        INTERFACE,
    ])
}

pub(super) fn displayed(
    key: &str,
    bundle: &str,
    execute: &mut impl FnMut(Command, bool, u64) -> Result<String, String>,
) -> Option<Command> {
    instance(bundle)?;
    let cmd = super::linux(key)?;
    if let Ok(raw) = execute(snapshot_command("linux")?, true, 1)
        && let Some(track) = provider::linux_rows(&raw, now_s()).find(|t| t.bundle == bundle)
    {
        return track
            .is_active()
            .then(|| target(key, cmd, Some((track, Source::Playerctl))));
    }
    let raw = execute(properties(bundle), true, 1).ok()?;
    let track = from_dbus(bundle, &raw, now_s())?;
    track
        .is_active()
        .then(|| target(key, cmd, Some((track, Source::Bus))))
}

pub(super) fn select(
    execute: &mut impl FnMut(Command, bool, u64) -> Result<String, String>,
    budget: u64,
) -> Option<(NowPlaying, Source)> {
    let started = Instant::now();
    if let Ok(raw) = execute(snapshot_command("linux")?, true, 1)
        && let Some(track) = provider::linux(&raw, now_s())
        && instance(&track.bundle).is_some()
    {
        return Some((track, Source::Playerctl));
    }
    let list = execute(
        busctl(&["--acquired", "--no-legend", "--full", "list"]),
        true,
        1,
    )
    .ok()?;
    let mut names: Vec<_> = list
        .lines()
        .filter_map(|line| line.split_ascii_whitespace().next())
        .filter(|s| instance(s).is_some())
        .take(16)
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut best = None;
    let mut rank = None;
    for name in names {
        if started.elapsed().as_secs() >= budget {
            break;
        }
        let query = properties(name);
        let Ok(raw) = execute(query, true, 1) else {
            continue;
        };
        let Some(track) = from_dbus(name, &raw, now_s()) else {
            continue;
        };
        let score = Some((track.playback, !track.title.is_empty()));
        if score > rank {
            rank = score;
            best = Some((track, Source::Bus));
            if score == Some((Playback::Playing, true)) {
                break;
            }
        }
    }
    best
}

pub(super) fn target(
    key: &str,
    command: Command,
    selected: Option<(NowPlaying, Source)>,
) -> Command {
    let Some((track, source)) = selected else {
        return command;
    };
    let Some(player) = instance(&track.bundle) else {
        return command;
    };
    match source {
        Source::Playerctl => {
            let mut cmd = Command::new("playerctl");
            cmd.args(["--player", player]).args(command.get_args());
            cmd
        }
        Source::Bus => {
            let method = match key {
                "play" => "Play",
                "pause" => "Pause",
                "play-pause" => "PlayPause",
                "next-track" => "Next",
                "previous-track" => "Previous",
                _ => return command,
            };
            busctl(&["call", &track.bundle, PATH, INTERFACE, method])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dbus_fallback_never_autostarts_and_only_sends_to_the_selected_player() {
        let mut operations = 0;
        super::super::dispatch("linux","next-track",|cmd,read,_|{
            if cmd.get_program()=="playerctl" {
                assert!(read);
                return Err("missing".into());
            }
            assert_eq!(cmd.get_program(),"busctl");
            let args=cmd.get_args().map(|s|s.to_str().unwrap()).collect::<Vec<_>>();
            assert!(args.contains(&"--auto-start=no"));
            if args.contains(&"list"){
                return Ok("org.mpris.MediaPlayer2.B 1\norg.other\norg.mpris.MediaPlayer2.A 2\n".into())
            }
            if read{
                assert!(args.contains(&"GetAll"));
                let state=if args.contains(&"org.mpris.MediaPlayer2.A"){"Paused"}else{"Playing"};
                return Ok(serde_json::json!({"type":"a{sv}","data":[{"PlaybackStatus":{"type":"s","data":state},
                    "Metadata":{"type":"a{sv}","data":{"xesam:title":{"type":"s","data":"Song"}}}}]}).to_string());
            }
            operations+=1;
            assert!(args.contains(&"org.mpris.MediaPlayer2.B"));
            assert_eq!(args.last(),Some(&"Next"));
            Ok(String::new())
        }).unwrap();
        assert_eq!(operations, 1);
    }
    #[test]
    fn busctl_variants_and_microseconds_are_decoded_without_shell_parsing() {
        let data = r#"{"type":"a{sv}","data":[{"PlaybackStatus":{"type":"s","data":"Paused"},
        "Position":{"type":"x","data":1543000},"Metadata":{"type":"a{sv}","data":{
        "xesam:title":{"type":"s","data":"Track"},"xesam:artist":{"type":"as","data":["A","B"]},
        "mpris:length":{"type":"x","data":57100000}}}}]}"#;
        let np = from_dbus("org.mpris.MediaPlayer2.demo", data, 1).unwrap();
        assert_eq!(np.copy_text(), "Track — A");
        assert_eq!(np.time_label(500), "0:01 / 0:57");
        assert!(from_dbus("org.other", data, 1).is_none());
        assert!(from_dbus("org.mpris.MediaPlayer2.demo", "{}", 1).is_none());
    }
}
