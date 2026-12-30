use super::{NowPlaying, Playback, now_s};
use serde_json::Value;
use std::process::Command;

const FORMAT: &str = concat!(
    "{{status}}\x1f{{playerName}}\x1f{{playerBusName}}\x1f{{xesam:title}}\x1f",
    "{{xesam:artist}}\x1f{{xesam:album}}\x1f{{position}}\x1f{{mpris:length}}\x1f{{mpris:artUrl}}"
);

pub(super) fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub(super) fn linux(raw: &str, now: i64) -> Option<NowPlaying> {
    raw.lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\x1f').collect();
            let [state, app, bus, title, artist, album, pos, dur, art @ ..] = fields.as_slice()
            else {
                return None;
            };
            if app.is_empty() || art.len() > 1 {
                return None;
            }
            Some(NowPlaying {
                playback: Playback::parse(state),
                app: clean(app),
                art_path: art.first().copied().unwrap_or_default().into(),
                bundle: if bus.is_empty() {
                    format!("org.mpris.MediaPlayer2.{app}")
                } else {
                    clean(bus)
                },
                title: clean(title),
                artist: clean(artist),
                album: clean(album),
                pos_ms: pos.parse::<i64>().unwrap_or(0) / 1000,
                dur_ms: dur.parse::<i64>().unwrap_or(0) / 1000,
                synced_s: now,
                fetched_s: now,
                ..NowPlaying::default()
            })
        })
        .max_by(|a, b| {
            (a.playback, !a.title.is_empty())
                .cmp(&(b.playback, !b.title.is_empty()))
                .then_with(|| b.bundle.cmp(&a.bundle))
        })
}

pub(super) fn json(raw: &str, now: i64) -> Option<NowPlaying> {
    let row: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let field = |key: &str| clean(row[key].as_str().unwrap_or_default());
    Some(NowPlaying {
        playback: Playback::parse(&field("state")),
        app: field("app"),
        #[cfg(feature = "desktop")]
        artwork: row["artwork"].as_str().and_then(super::artwork::embedded),
        bundle: field("bundle"),
        title: field("title"),
        artist: field("artist"),
        album: field("album"),
        pos_ms: row["position"].as_i64().unwrap_or(0),
        dur_ms: row["duration"].as_i64().unwrap_or(0),
        synced_s: now,
        fetched_s: now,
        ..NowPlaying::default()
    })
}

pub(crate) fn snapshot_command(os: &str) -> Option<Command> {
    let mut cmd;
    match os {
        "linux" => {
            cmd = Command::new("playerctl");
            cmd.args(["--all-players", "metadata", "--format", FORMAT]);
        }
        "macos" => {
            cmd = Command::new("/usr/bin/osascript");
            cmd.args(["-l", "JavaScript", "-e", include_str!("snapshot.js")]);
        }
        "windows" => {
            cmd = Command::new("powershell.exe");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("{}\n{}", WINDOWS_SESSION, include_str!("snapshot.ps1")),
            ]);
        }
        _ => return None,
    }
    Some(cmd)
}

pub(super) const WINDOWS_SESSION: &str = include_str!("session.ps1");

pub fn snapshot() -> Result<NowPlaying, String> {
    let os = std::env::consts::OS;
    if os == "linux" {
        super::mpris::select(
            &mut |cmd, read, timeout| {
                crate::native::execute_bounded::<65536>(cmd, None, read, timeout)
            },
            4,
        )
        .map(|(mut track, _)| {
            #[cfg(feature = "desktop")]
            if track.is_active() {
                track.artwork = super::artwork::local(&track.art_path);
            }
            track.art_path = String::new();
            track
        })
    } else {
        let cmd = snapshot_command(os).ok_or("Unsupported player provider")?;
        let raw = crate::native::execute_bounded::<65536>(cmd, None, true, 5)?;
        json(&raw, now_s())
    }
    .ok_or_else(|| "No media session".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpris_prefers_playing_then_title_then_bus() {
        let raw = concat!(
            "Paused|A|org.mpris.MediaPlayer2.a|Paused track|Artist|||\n",
            "Playing|B|org.mpris.MediaPlayer2.b||Artist|||\n",
            "Playing|D|org.mpris.MediaPlayer2.d|Other|Artist|||\n",
            "Playing|C||Playing track|Artist|Album|11999000|100000000\n",
            "Playing|A|malformed|row\n",
        )
        .replace('|', "\x1f");
        let np = linux(&raw, 120).unwrap();
        assert_eq!(np.title, "Playing track");
        assert_eq!(np.bundle, "org.mpris.MediaPlayer2.C");
        assert_eq!(np.album, "Album");
        assert_eq!(np.pos_ms, 11999);
        assert_eq!(np.time_label(121), "0:12 / 1:40");
        assert!(linux("", 1).is_none());
    }

    #[test]
    fn json_uses_ms_and_treats_unavailable_or_unknown_status_as_inactive() {
        let np=json(r#"{"state":"Paused","title":" 名前 ","artist":"first\nlast","position":5100,"duration":180000}"#, 42).unwrap();
        assert_eq!(np.copy_text(), "名前 — first last");
        assert_eq!(np.time_label(52), "0:05 / 3:00");
        assert!(json("bad", 0).is_none());
        for state in ["stopped", "Closed", "Unknown"] {
            let raw = serde_json::json!({"state":state,"title":"Old track"});
            assert!(!json(&raw.to_string(), 10).unwrap().is_active());
        }
    }

    #[test]
    fn mac_background_reads_require_preexisting_access() {
        let script = include_str!("snapshot.js");
        let gate = script
            .find("AEDeterminePermissionToAutomateTarget(target.aeDesc, wildcard, wildcard, false)")
            .unwrap();
        assert!(gate < script.find("Application(bundle)").unwrap());
        assert!(script.contains("runningApplicationsWithBundleIdentifier"));
        assert!(!script.contains(".activate()"));
    }
}
