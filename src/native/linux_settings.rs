//! Fixed Linux helper choices. Session names affect order only.
use super::{Result, cmd};
use std::{io, process::Command};

pub(super) fn candidates(key: &str, desktop: &str) -> Vec<Command> {
    let names = desktop.split(':').map(str::trim).collect::<Vec<_>>();
    let has = |name: &str| names.iter().any(|s| s.eq_ignore_ascii_case(name));
    let plasma = has("kde") || has("plasma");
    if key == "camera" {
        return if plasma {
            ["kamoso", "snapshot", "cheese"]
        } else {
            ["snapshot", "cheese", "kamoso"]
        }
        .map(|name| cmd(name, &[]))
        .into();
    }
    let (panel, kcm, standalone) = match key {
        "audio" => ("sound", "kcm_pulseaudio", "pavucontrol"),
        "bluetooth" => ("bluetooth", "kcm_bluetooth", "blueman-manager"),
        _ => return vec![],
    };
    let mut choices = vec![];
    if plasma {
        choices.push(cmd("kcmshell6", &[kcm]));
        choices.push(cmd("kcmshell5", &[kcm]));
    }
    let gnome = has("gnome") || has("ubuntu") || desktop.trim().is_empty();
    if gnome {
        choices.push(cmd("gnome-control-center", &[panel]));
    }
    choices.push(cmd(standalone, &[]));
    if !gnome {
        choices.push(cmd("gnome-control-center", &[panel]));
    }
    choices
}

pub(super) fn open(
    key: &str,
    desktop: &str,
    mut spawn: impl FnMut(Command) -> io::Result<String>,
) -> Result<String> {
    for command in candidates(key, desktop) {
        match spawn(command) {
            Ok(message) => return Ok(message),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Err("Could not start the selected desktop application.".into()),
        }
    }
    Err(match key {
        "audio" => {
            "No sound settings application found. Check your desktop settings or pavucontrol."
        }
        "bluetooth" => "No Bluetooth manager found. Check your desktop settings or Blueman.",
        "camera" => "No camera application found. Check Snapshot, Cheese or Kamoso.",
        _ => "Unknown desktop settings panel.",
    }
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_helpers_are_ordered_by_desktop_and_never_interpolate_names() {
        for (key, desktop, program, args) in [
            (
                "audio",
                "ubuntu:GNOME",
                "gnome-control-center",
                vec!["sound"],
            ),
            (
                "bluetooth",
                "kDe:plasma",
                "kcmshell6",
                vec!["kcm_bluetooth"],
            ),
            ("audio", "Plasma", "kcmshell6", vec!["kcm_pulseaudio"]),
            ("camera", "KDE", "kamoso", vec![]),
            ("bluetooth", "XFCE", "blueman-manager", vec![]),
            ("audio", "custom --option", "pavucontrol", vec![]),
        ] {
            let command = candidates(key, desktop).remove(0);
            assert_eq!(command.get_program(), program);
            assert!(command.get_args().eq(args));
        }
        assert!(candidates("unknown", "GNOME").is_empty());
    }
    #[test]
    fn fallback_only_when_an_executable_is_absent() {
        let mut count = 0;
        let result = open("audio", "gnome", |command| {
            count += 1;
            if command.get_program() == "pavucontrol" {
                Ok("requested".into())
            } else {
                Err(io::ErrorKind::NotFound.into())
            }
        });
        assert_eq!(result.unwrap(), "requested");
        assert_eq!(count, 2);
        let mut attempted = vec![];
        let result = open("bluetooth", "kde", |command| {
            attempted.push(command.get_program().to_owned());
            Err(io::ErrorKind::PermissionDenied.into())
        });
        assert!(result.is_err());
        assert_eq!(attempted.len(), 1);
        assert!(open("camera", "", |_| Err(io::ErrorKind::NotFound.into())).is_err());
    }
}
