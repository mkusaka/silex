//! macOS gain fallback. Keep restoration values in memory and bind them
//! to the exact input UID, never to a possibly duplicated display name.
use super::{Result, osascript, read};
use std::{collections::VecDeque, process::Command, sync::Mutex};

static GAINS: Mutex<VecDeque<(String, u8)>> = Mutex::new(VecDeque::new());

pub(super) fn level() -> Command {
    osascript("return input volume of (get volume settings)")
}
fn volume(raw: &str) -> Result<u8> {
    raw.trim()
        .parse::<u8>()
        .ok()
        .filter(|v| *v <= 100)
        .ok_or_else(|| "Cannot read microphone input gain".into())
}
fn current(
    provider: Option<&std::path::Path>,
    query: &mut impl FnMut(Command) -> Result<String>,
) -> Result<Option<String>> {
    let Some(provider) = provider else {
        return Ok(None);
    };
    let mut command = Command::new(provider);
    command.args(["-f", "json", "-c", "-t", "input"]);
    let raw = query(command)?;
    let row: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| "Invalid audio device response")?;
    let uid = row["uid"].as_str().filter(|s| {
        !s.is_empty() && *s != "(null)" && s.len() <= 512 && !s.chars().any(char::is_control)
    });
    if row["type"] != "input" || uid.is_none() {
        return Err("Missing default audio input identity".into());
    }
    Ok(uid.map(str::to_owned))
}

fn change(
    gains: &mut VecDeque<(String, u8)>,
    provider: Option<&std::path::Path>,
    mut query: impl FnMut(Command) -> Result<String>,
) -> Result<String> {
    let uid = current(provider, &mut query)?;
    let old = volume(&query(level())?)?;
    let previous = uid
        .as_ref()
        .and_then(|id| gains.iter().find(|(key, _)| key == id).map(|(_, v)| *v));
    let next = if old > 0 { 0 } else { previous.unwrap_or(75) };
    if current(provider, &mut query)? != uid {
        return Err("Microphone input changed".into());
    }
    // Compare the old reading again in the same script as the write.
    let script = format!(
        "if (input volume of (get volume settings)) is not {old} then error \"Input changed\"\nset volume input volume {next}\nreturn input volume of (get volume settings)"
    );
    let actual = volume(&query(osascript(&script))?)?;
    if current(provider, &mut query)? != uid {
        return Err("Microphone changed during adjustment. Check input settings.".into());
    }
    if (next == 0) != (actual == 0) {
        return Err("Microphone gain did not change. Check input settings.".into());
    }
    if let Some(id) = uid {
        gains.retain(|(key, _)| key != &id);
        if old > 0 {
            gains.push_front((id, old));
            gains.truncate(16);
        }
    }
    Ok(if actual == 0 {
        "Microphone input gain set to zero".into()
    } else {
        format!("Microphone input gain {actual}%")
    })
}

pub(super) fn toggle() -> Result<String> {
    let mut gains = GAINS
        .try_lock()
        .map_err(|_| "A microphone change is already in progress")?;
    // Only missing providers use the fixed-gain fallback. Fail closed on
    // malformed responses, timeouts or a provider disappearing mid-change.
    let provider = std::env::var_os("PATH").and_then(|dirs| {
        std::env::split_paths(&dirs)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("SwitchAudioSource"))
            .find(|p| p.is_file())
    });
    change(&mut gains, provider.as_deref(), read)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(id: &str) -> String {
        serde_json::json!({"type":"input","uid":id,"name":"Microphone"}).to_string()
    }
    fn run(
        gains: &mut VecDeque<(String, u8)>,
        ids: [&str; 3],
        old: u8,
        next: u8,
        reply: u8,
    ) -> Result<String> {
        let provider = (!ids[0].is_empty()).then(|| std::path::Path::new("SwitchAudioSource"));
        let mut ids = ids.into_iter();
        change(gains, provider, |command| {
            if command.get_program() == "SwitchAudioSource" {
                let id = ids.next().unwrap();
                return if id.is_empty() {
                    Err("unavailable".into())
                } else {
                    Ok(sample(id))
                };
            }
            let script = command.get_args().last().unwrap().to_str().unwrap();
            if script.starts_with("return input volume") {
                return Ok(old.to_string());
            }
            assert!(script.contains(&format!("is not {old} then error")));
            assert!(script.contains(&format!("set volume input volume {next}\n")));
            Ok(reply.to_string())
        })
    }
    #[test]
    fn microphones_restore_independent_levels_or_default_without_a_uid() {
        let mut gains = VecDeque::new();
        run(&mut gains, ["A"; 3], 38, 0, 0).unwrap();
        run(&mut gains, ["B"; 3], 91, 0, 0).unwrap();
        run(&mut gains, [""; 3], 0, 75, 75).unwrap();
        run(&mut gains, ["B"; 3], 0, 91, 90).unwrap();
        run(&mut gains, ["A"; 3], 0, 38, 38).unwrap();
        assert!(gains.is_empty());
    }
    #[test]
    fn stale_targets_and_rejected_gain_changes_never_commit_history() {
        let mut gains = VecDeque::new();
        assert!(run(&mut gains, ["A", "", "A"], 51, 0, 0).is_err());
        assert!(run(&mut gains, ["A", "A", "B"], 51, 0, 0).is_err());
        assert!(run(&mut gains, ["A"; 3], 51, 0, 51).is_err());
        assert!(gains.is_empty());
        run(&mut gains, ["A"; 3], 51, 0, 0).unwrap();
        assert!(run(&mut gains, ["A"; 3], 0, 51, 0).is_err());
        let mut seen = 0;
        let result = change(
            &mut gains,
            Some(std::path::Path::new("SwitchAudioSource")),
            |command| {
                if command.get_program() == "SwitchAudioSource" {
                    seen += 1;
                    return Ok(sample(if seen == 1 { "A" } else { "B" }));
                }
                assert_eq!(command.get_args().last(), level().get_args().last());
                Ok("0".into())
            },
        );
        assert!(result.is_err());
        assert_eq!(gains.front().unwrap().1, 51);
        assert!(volume("101").is_err());
        assert!(volume("missing value").is_err());
    }
}
