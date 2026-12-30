//! Toggle the default input once. Readback failure must never retry a toggle.
use super::{Command, Mutex, ProviderError, Result, cmd, provider};

const PULSE: &str = "@DEFAULT_SOURCE@";
const WIRE: &str = "@DEFAULT_AUDIO_SOURCE@";
const UNKNOWN: &str = "Microphone toggle sent. Check the default input in sound settings.";

fn command(program: &str, args: &[&str]) -> Command {
    let mut command = cmd(program, args);
    command.env("LC_ALL", "C");
    command
}

pub(super) fn plan() -> Command {
    command("pactl", &["set-source-mute", PULSE, "toggle"])
}

fn wire_state(text: &str) -> Option<bool> {
    let level = text.trim().strip_prefix("Volume: ")?;
    let value = level.strip_suffix(" [MUTED]");
    let n = value.unwrap_or(level).parse::<f32>().ok()?;
    (n.is_finite() && n >= 0.0).then_some(value.is_some())
}

fn change(
    mut run: impl FnMut(Command) -> std::result::Result<String, ProviderError>,
) -> Result<String> {
    let muted = match run(plan()) {
        Ok(_) => run(command("pactl", &["get-source-mute", PULSE]))
            .ok()
            .and_then(|value| match value.trim() {
                "Mute: yes" => Some(true),
                "Mute: no" => Some(false),
                _ => None,
            }),
        Err(ProviderError::Missing(_)) => {
            run(command("wpctl", &["set-mute", WIRE, "toggle"])).map_err(ProviderError::message)?;
            run(command("wpctl", &["get-volume", WIRE]))
                .ok()
                .and_then(|value| wire_state(&value))
        }
        Err(error) => return Err(error.message()),
    };
    Ok(match muted {
        Some(true) => "Default microphone muted",
        Some(false) => "Default microphone unmuted",
        None => UNKNOWN,
    }
    .into())
}

pub(super) fn toggle() -> Result<String> {
    static BUSY: Mutex<()> = Mutex::new(());
    let _guard = BUSY
        .try_lock()
        .map_err(|_| "A microphone change is already in progress")?;
    change(|command| provider::<256>(command, None, true, 5))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> String {
        assert!(
            command
                .get_envs()
                .any(|(key, value)| key == "LC_ALL" && value == Some("C".as_ref()))
        );
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|arg| arg.to_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn pulse_toggle_reads_default_input_and_reports_both_states() {
        for (reply, expected) in [
            ("Mute: yes\n", "Default microphone muted"),
            ("Mute: no", "Default microphone unmuted"),
            ("Mute: no\nMute: yes", UNKNOWN),
            ("", UNKNOWN),
        ] {
            let mut calls = Vec::new();
            let notice = change(|command| {
                calls.push(args(&command));
                Ok(reply.into())
            })
            .unwrap();
            assert_eq!(notice, expected);
            assert_eq!(
                calls,
                [
                    "pactl set-source-mute @DEFAULT_SOURCE@ toggle",
                    "pactl get-source-mute @DEFAULT_SOURCE@",
                ]
            );
        }
    }

    #[test]
    fn wireplumber_is_used_only_when_pulse_could_not_start() {
        let mut calls = Vec::new();
        let notice = change(|command| {
            calls.push(args(&command));
            match calls.len() {
                1 => Err(ProviderError::Missing(String::new())),
                2 => Ok(String::new()),
                3 => Ok("Volume: 0.82 [MUTED]\n".into()),
                _ => panic!("retried microphone action"),
            }
        })
        .unwrap();
        assert_eq!(
            calls,
            [
                "pactl set-source-mute @DEFAULT_SOURCE@ toggle",
                "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
                "wpctl get-volume @DEFAULT_AUDIO_SOURCE@",
            ]
        );
        assert_eq!(notice, "Default microphone muted");
        assert_eq!(wire_state("Volume: 0.00"), Some(false));
        for value in [
            "Volume: nan",
            "Volume: inf",
            "Volume: -1",
            "Volume: 0.5 [UNKNOWN]",
        ] {
            assert_eq!(wire_state(value), None);
        }
    }

    #[test]
    fn a_failed_command_or_lost_readback_never_runs_a_second_toggle() {
        for failure in [
            ProviderError::Exit(Some(1)),
            ProviderError::Failure("timeout".into()),
        ] {
            let mut first = Some(failure);
            assert!(change(|_| Err(first.take().expect("retried toggle"))).is_err());
        }
        let mut count = 0;
        let notice = change(|_| {
            count += 1;
            match count {
                1 => Ok(String::new()),
                2 => Err(ProviderError::Missing(String::new())),
                _ => panic!("retried after successful toggle"),
            }
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(notice, UNKNOWN);
    }
}
