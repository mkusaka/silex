//! Linux session-aware color picking. Environment values never become arguments.
use super::{Command, Path, ProviderError, Result, cmd, color, env, provider};

fn hyprland(signature: &str, runtime: Option<&Path>, socket: impl Fn(&Path) -> bool) -> bool {
    if signature.is_empty()
        || signature.len() > 255
        || matches!(signature, "." | "..")
        || !signature
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return false;
    }
    let check = |root: &Path| socket(&root.join("hypr").join(signature).join(".socket.sock"));
    runtime.filter(|dir| dir.is_absolute()).is_some_and(check) || check(Path::new("/tmp"))
}

#[cfg(unix)]
fn is_socket(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    path.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
}

#[cfg(not(unix))]
fn is_socket(_: &Path) -> bool {
    false
}

pub(super) fn candidates(desktop: &str, wayland: bool, x11: bool, hypr: bool) -> Vec<Command> {
    let desktop = desktop.to_ascii_lowercase();
    let gnome = ["gnome", "unity", "pantheon", "budgie"]
        .iter()
        .any(|name| desktop.contains(*name));
    let mut choices = Vec::new();
    if wayland && hypr {
        choices.push(cmd("hyprpicker", &[]));
    } else if !wayland && x11 {
        choices.push(cmd("xcolor", &[]));
    }
    let zenity = || cmd("zenity", &["--color-selection"]);
    if gnome {
        choices.push(zenity());
    }
    choices.push(cmd("kdialog", &["--getcolor"]));
    choices.push(cmd("kcolorchooser", &["--print"]));
    if !gnome {
        choices.push(zenity());
    }
    choices.push(cmd("gpick", &["-p", "-s", "-o"]));
    choices
}

fn normalize(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Color selection cancelled".into());
    }
    // GTK can include opacity. The copied value is always opaque RGB.
    if let Some(rgba) = text.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        let (rgb, alpha) = rgba.rsplit_once(',').ok_or("Invalid color")?;
        let alpha = alpha.trim().parse::<f32>().map_err(|_| "Invalid opacity")?;
        if !(0.0..=1.0).contains(&alpha) {
            return Err("Invalid opacity".into());
        }
        return color("linux", rgb);
    }
    color("linux", text)
}

fn select(
    choices: Vec<Command>,
    mut run: impl FnMut(Command) -> std::result::Result<String, ProviderError>,
) -> Result<String> {
    for command in choices {
        let hyprpicker = command.get_program() == "hyprpicker";
        match run(command) {
            Ok(output) => return normalize(&output),
            Err(ProviderError::Missing(_)) => continue,
            Err(ProviderError::Exit(Some(1))) if !hyprpicker => {
                return Err("Color selection cancelled".into());
            }
            Err(ProviderError::Exit(Some(124))) => return Err("Color selection timed out".into()),
            Err(ProviderError::Exit(Some(_))) => continue,
            Err(error) => return Err(error.message()),
        }
    }
    Err("No working color picker found. Check your desktop's color tools.".into())
}

pub(super) fn pick() -> Result<String> {
    let present = |key| env::var_os(key).is_some_and(|value| !value.is_empty());
    let wayland =
        present("WAYLAND_DISPLAY") || env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    let hypr = wayland
        && hyprland(
            &env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default(),
            env::var_os("XDG_RUNTIME_DIR").as_deref().map(Path::new),
            is_socket,
        );
    let choices = candidates(
        &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        wayland,
        present("DISPLAY"),
        hypr,
    );
    select(choices, |command| provider::<128>(command, None, true, 120))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_picker_commands_follow_session_order() {
        for (desktop, wayland, x11, hypr, expected) in [
            (
                "ubuntu:GNOME",
                false,
                true,
                false,
                "xcolor zenity kdialog kcolorchooser gpick",
            ),
            (
                "bUdGiE",
                true,
                true,
                false,
                "zenity kdialog kcolorchooser gpick",
            ),
            (
                "KDE",
                true,
                true,
                true,
                "hyprpicker kdialog kcolorchooser zenity gpick",
            ),
            (
                "unknown --flag",
                false,
                false,
                false,
                "kdialog kcolorchooser zenity gpick",
            ),
        ] {
            let choices = candidates(desktop, wayland, x11, hypr);
            let programs: Vec<_> = choices
                .iter()
                .map(|c| c.get_program().to_str().unwrap())
                .collect();
            assert_eq!(programs.join(" "), expected);
            for c in choices {
                let args: &[&str] = match c.get_program().to_str().unwrap() {
                    "xcolor" | "hyprpicker" => &[],
                    "kdialog" => &["--getcolor"],
                    "kcolorchooser" => &["--print"],
                    "zenity" => &["--color-selection"],
                    "gpick" => &["-p", "-s", "-o"],
                    _ => panic!("unexpected picker"),
                };
                assert!(c.get_args().eq(args.iter().map(std::ffi::OsStr::new)));
            }
        }
    }

    #[test]
    fn socket_probes_use_only_local_instance_names() {
        for signature in ["", ".", "..", "../instance", "bad/name", "bad\\name"] {
            assert!(!hyprland(signature, None, |_| panic!("unexpected probe")));
        }
        assert!(hyprland("abc_42", None, |p| p
            == Path::new("/tmp/hypr/abc_42/.socket.sock")));
        let runtime = if cfg!(windows) {
            Path::new(r"C:\fixture")
        } else {
            Path::new("/fixture")
        };
        assert!(hyprland("abc_42", Some(runtime), |p| p
            == runtime.join("hypr/abc_42/.socket.sock")));
        assert!(!hyprland("abc_42", Some(runtime), |_| false));
    }

    #[test]
    fn failures_fall_back_but_cancellation_never_opens_another_dialog() {
        let result = select(candidates("GNOME", true, true, true), |c| {
            match c.get_program().to_str().unwrap() {
                "hyprpicker" => Err(ProviderError::Exit(Some(1))),
                "zenity" => Err(ProviderError::Missing(String::new())),
                "kdialog" => Err(ProviderError::Exit(Some(2))),
                "kcolorchooser" => Ok("#aBc123\n".into()),
                _ => panic!("unexpected retry"),
            }
        });
        assert_eq!(result.unwrap(), "#ABC123");
        for failure in [
            Ok(String::new()),
            Ok("invalid".into()),
            Err(ProviderError::Exit(Some(1))),
            Err(ProviderError::Exit(Some(124))),
            Err(ProviderError::Exit(None)),
            Err(ProviderError::Failure("denied".into())),
        ] {
            let mut first = Some(failure);
            assert!(
                select(candidates("GNOME", true, false, false), |_| first
                    .take()
                    .expect("retried"))
                .is_err()
            );
        }
    }

    #[test]
    fn gtk_alpha_does_not_change_rgb_or_accept_invalid_channels() {
        assert_eq!(normalize("rgba(12, 255, 0, 0.5)\n").unwrap(), "#0CFF00");
        for invalid in [
            "rgba(0,0,0,2)",
            "rgba(0,0,0,NaN)",
            "rgba(0,0,0)",
            "rgba(1,2,256,1)",
        ] {
            assert!(normalize(invalid).is_err());
        }
    }
}
