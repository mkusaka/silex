//! Only entered after the user requests interactive region selection.
use super::{Cancel, Command, MAX, Ordering, Res, checked, geometry, private_png};
use std::env;

fn order(wayland: bool, x11: bool, desktop: &str) -> &'static [&'static str] {
    if !wayland {
        return if x11 {
            &[
                "maim",
                "scrot",
                "flameshot",
                "spectacle",
                "gnome-screenshot",
                "xfce4-screenshooter",
                "import",
            ]
        } else {
            &[]
        };
    }
    let name = desktop.to_ascii_lowercase();
    if name.contains("kde") || name.contains("plasma") {
        &["spectacle", "flameshot", "grim", "gnome-screenshot"]
    } else if ["gnome", "unity", "pantheon", "budgie"]
        .iter()
        .any(|de| name.contains(*de))
    {
        &["gnome-screenshot", "flameshot", "spectacle", "grim"]
    } else {
        &["grim", "spectacle", "gnome-screenshot", "flameshot"]
    }
}

fn locate(name: &str) -> Option<Command> {
    // Resolve only fixed picker names under absolute search directories.
    env::split_paths(&env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| {
            path.metadata().is_ok_and(|metadata| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                metadata.is_file()
            })
        })
        .map(Command::new)
}

fn select(
    tools: &[&str],
    mut available: impl FnMut(&str) -> Option<Command>,
    mut run: impl FnMut(&mut Command, usize, u64) -> Res<Vec<u8>>,
) -> Res<Vec<u8>> {
    if tools.is_empty() {
        return Err("Screen OCR needs an active Wayland or X11 display.".into());
    }
    for &tool in tools {
        let Some(mut command) = available(tool) else {
            continue;
        };
        // Never open another picker after cancellation or an ambiguous exit.
        let image = match tool {
            "grim" => {
                let Some(mut slurp) = available("slurp") else {
                    continue;
                };
                let selection = run(&mut slurp, 128, 60)?;
                let bounds = std::str::from_utf8(&selection)
                    .map_err(|_| "Invalid selection.")?
                    .trim();
                if !geometry(bounds) {
                    return Err("Select a nonempty region up to 32 megapixels.".into());
                }
                run(command.args(["-g", bounds, "-"]), MAX, 15)?
            }
            "flameshot" => run(command.args(["gui", "--raw"]), MAX, 60)?,
            "maim" => run(command.arg("-s"), MAX, 60)?,
            "import" => run(command.args(["-silent", "png:-"]), MAX, 60)?,
            _ => {
                let flags: &[&str] = match tool {
                    "spectacle" => &["-b", "-n", "-r", "-o"],
                    "gnome-screenshot" => &["-a", "-f"],
                    "scrot" => &["-s"],
                    "xfce4-screenshooter" => &["-r", "-s"],
                    _ => return Err("Unknown region selector.".into()),
                };
                private_png(|path| run(command.args(flags).arg(path), 4096, 60))?
            }
        };
        if image.is_empty() {
            return Err("No screen region selected.".into());
        }
        return Ok(image);
    }
    Err("No compatible region picker. Choose an image file instead.".into())
}

pub(super) fn region(stop: &Cancel) -> Res<Vec<u8>> {
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled.".into());
    }
    let present = |key| env::var_os(key).is_some_and(|v| !v.is_empty());
    let wayland =
        present("WAYLAND_DISPLAY") || env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    let tools = order(
        wayland,
        present("DISPLAY"),
        &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
    );
    select(tools, locate, |cmd, cap, seconds| {
        checked(cmd, None, cap, stop, seconds)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    fn fixture(name: &str) -> Option<Command> {
        Some(Command::new(name))
    }

    #[test]
    fn desktop_preferences_and_display_boundaries() {
        assert_eq!(order(true, true, "KDE:Plasma")[0], "spectacle");
        assert_eq!(order(true, true, "ubuntu:GNOME")[0], "gnome-screenshot");
        assert_eq!(order(true, false, "sway")[0], "grim");
        assert_eq!(order(false, true, "GNOME")[0], "maim");
        assert!(
            select(
                order(false, false, ""),
                |_| panic!("unexpected probe"),
                |_, _, _| unreachable!()
            )
            .is_err()
        );
    }

    #[test]
    fn stdout_tools_require_a_selection_and_never_repeat_a_cancelled_capture() {
        for (tool, args) in [
            ("maim", vec!["-s"]),
            ("flameshot", vec!["gui", "--raw"]),
            ("import", vec!["-silent", "png:-"]),
        ] {
            let mut count = 0;
            let result = select(&[tool, "scrot"], fixture, |cmd, cap, timeout| {
                count += 1;
                assert_eq!(cmd.get_program(), tool);
                assert!(cmd.get_args().eq(args.iter().map(std::ffi::OsStr::new)));
                assert_eq!((cap, timeout), (MAX, 60));
                Ok(Vec::new())
            });
            assert!(result.is_err());
            assert_eq!(count, 1);
        }
    }

    #[test]
    fn incomplete_grim_pair_falls_back_before_launch_and_bad_geometry_stops() {
        let output = select(
            order(true, false, "sway"),
            |name| (name == "grim" || name == "flameshot").then(|| Command::new(name)),
            |cmd, _, _| {
                assert_eq!(cmd.get_program(), "flameshot");
                Ok(vec![1])
            },
        )
        .unwrap();
        assert_eq!(output, [1]);
        for selection in ["", "0,0 99999x99999", "-2,10 40x40\n"] {
            let mut count = 0;
            let result = select(&["grim", "flameshot"], fixture, |cmd, _, _| {
                count += 1;
                if count == 1 {
                    assert_eq!(cmd.get_program(), "slurp");
                    return Ok(selection.as_bytes().to_vec());
                }
                assert_eq!(cmd.get_program(), "grim");
                assert!(cmd.get_args().eq(["-g", "-2,10 40x40", "-"]));
                Ok(vec![1])
            });
            assert_eq!(result.is_ok(), count == 2);
            assert_eq!(count, if selection.starts_with("-2") { 2 } else { 1 });
        }
    }

    #[test]
    fn private_output_is_cleaned_after_success_and_cancellation() {
        for (tool, flags) in [
            ("spectacle", "-b -n -r -o"),
            ("gnome-screenshot", "-a -f"),
            ("scrot", "-s"),
            ("xfce4-screenshooter", "-r -s"),
        ] {
            for cancel in [true, false] {
                let mut folder = PathBuf::new();
                let result = select(&[tool], fixture, |cmd, cap, timeout| {
                    assert_eq!((cap, timeout), (4096, 60));
                    let mut args: Vec<_> = cmd.get_args().collect();
                    let path = PathBuf::from(args.pop().unwrap());
                    assert!(args.into_iter().eq(flags.split_whitespace()));
                    folder = path.parent().unwrap().to_owned();
                    assert_eq!(path, folder.join("selection.png"));
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        assert_eq!(
                            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
                            0o700
                        );
                    }
                    fs::write(&path, b"synthetic").unwrap();
                    if cancel {
                        Err("cancelled".into())
                    } else {
                        Ok(Vec::new())
                    }
                });
                assert!(!folder.as_os_str().is_empty() && !folder.exists());
                if cancel {
                    assert!(result.is_err());
                } else {
                    assert_eq!(result.unwrap(), b"synthetic");
                }
            }
        }
    }
}
