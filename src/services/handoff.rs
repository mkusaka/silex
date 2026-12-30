//! Ownership of one completed local quick session. No prompt, URL or provider
//! credential is passed on a command line.
use super::*;

const FAILED: &str = "Cannot launch OpenCode. Check the app or terminal installation.";

/// Created only for a confirmed local session with an ID chosen by this process.
/// Until handed off, dropping it schedules the same cleanup as a one-shot request.
pub struct QuickSession {
    sid: String,
    cleanup: Option<String>,
}

impl QuickSession {
    pub(super) fn new(sid: String, url: String) -> Self {
        Self {
            sid,
            cleanup: Some(url),
        }
    }

    /// Call only in response to explicit user confirmation on the desktop.
    pub fn open(&mut self, stop: &Cancel) -> Result<(), String> {
        if self.cleanup.is_none() || !valid_id(&self.sid) {
            return Err("No local session available.".into());
        }
        launch(&self.sid, stop)?;
        self.cleanup = None;
        Ok(())
    }
}

impl Drop for QuickSession {
    fn drop(&mut self) {
        if let Some(url) = self.cleanup.take() {
            let _ = std::thread::Builder::new()
                .name("silex-cleanup".into())
                .spawn(move || {
                    let _ = request(&url, None, &Cancel::default(), "DELETE", 3);
                });
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("ses_switchblade_quick_ai")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(target_os = "linux")]
fn registered(mut query: impl FnMut(&mut Command) -> Res<Vec<u8>>) -> bool {
    const SCHEME: &str = "x-scheme-handler/opencode";
    if query(Command::new("xdg-mime").args(["query", "default", SCHEME]))
        .is_ok_and(|bytes| !bytes.trim_ascii().is_empty())
    {
        return true;
    }
    query(
        Command::new("gio")
            .env("LC_ALL", "C")
            .args(["mime", SCHEME]),
    )
    .is_ok_and(|bytes| {
        String::from_utf8_lossy(&bytes).lines().any(|line| {
            line.starts_with("Default application for ")
                && line.contains(SCHEME)
                && line
                    .split_once(':')
                    .is_some_and(|(_, app)| !app.trim().is_empty())
        })
    })
}

#[cfg(target_os = "linux")]
fn terminal(
    path: &std::ffi::OsStr,
    home: Option<&Path>,
    preferred: Option<&Path>,
    sid: &str,
    executable: impl Fn(&Path) -> bool,
) -> Option<Command> {
    if !valid_id(sid) {
        return None;
    }
    let find = |name: &Path| {
        if name.is_absolute() {
            return executable(name).then(|| name.to_owned());
        }
        // TERMINAL names one executable. Never interpret an argument string.
        if name.file_name() != Some(name.as_os_str()) {
            return None;
        }
        std::env::split_paths(path)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(name))
            .find(|p| executable(p))
    };
    let binary = find(Path::new("opencode")).or_else(|| {
        home.filter(|dir| dir.is_absolute())
            .into_iter()
            .flat_map(|dir| {
                [
                    dir.join(".opencode/bin/opencode"),
                    dir.join(".local/bin/opencode"),
                ]
            })
            .chain([
                PathBuf::from("/usr/local/bin/opencode"),
                PathBuf::from("/usr/bin/opencode"),
            ])
            .find(|p| executable(p))
    })?;
    let candidates = [
        "xdg-terminal-exec",
        "ghostty",
        "kitty",
        "alacritty",
        "foot",
        "wezterm",
        "konsole",
        "gnome-terminal",
        "x-terminal-emulator",
        "xterm",
    ];
    let program = preferred
        .into_iter()
        .chain(candidates.iter().map(Path::new))
        .find_map(find)?;
    let prefix: &[&str] = match program.file_name()?.to_str() {
        Some("xdg-terminal-exec" | "foot") => &[],
        Some("wezterm") => &["start", "--"],
        Some("gnome-terminal") => &["--"],
        _ => &["-e"],
    };
    let mut cmd = Command::new(program);
    for key in ["ARGV0", "APPIMAGE", "APPDIR", "OWD"] {
        cmd.env_remove(key);
    }
    cmd.args(prefix).arg(binary).args(["--session", sid]);
    Some(cmd)
}

#[cfg(target_os = "linux")]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn launch(sid: &str, stop: &Cancel) -> Res<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    let link = format!("opencode://session/{sid}");
    #[cfg(target_os = "linux")]
    {
        // Avoid sending an unregistered scheme to the default web browser.
        if registered(|command| checked(command, None, 4096, stop, 2))
            && checked(Command::new("xdg-open").arg(&link), None, 4096, stop, 5).is_ok()
        {
            return Ok(());
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let preferred = std::env::var_os("TERMINAL").map(PathBuf::from);
        let mut cmd = terminal(
            &path,
            home.as_deref(),
            preferred.as_deref(),
            sid,
            executable,
        )
        .ok_or(FAILED)?;
        if stop.load(Ordering::Relaxed) {
            return Err(STOP.into());
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| FAILED)?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let name = if cfg!(windows) {
            "explorer.exe"
        } else {
            "/usr/bin/open"
        };
        checked(Command::new(name).arg(link), None, 4096, stop, 5)
            .map(|_| ())
            .map_err(|_| FAILED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_accepts_only_owned_identifier_format() {
        let id = format!("ses_switchblade_quick_ai{}", "a".repeat(32));
        assert!(valid_id(&id));
        assert!(!valid_id(&format!("{id}/..")));
        assert!(!valid_id(&id.replace('a', ";")));
        assert!(!valid_id("ses_another"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn gio_requires_a_default_not_a_list_of_possible_handlers() {
        assert!(registered(|cmd| {
            assert_eq!(cmd.get_program(), "xdg-mime");
            Ok(b"example.desktop".to_vec())
        }));
        for (reply, expected) in [
            (
                "Default application for “x-scheme-handler/opencode”: local.desktop",
                true,
            ),
            ("Registered applications:\n local.desktop", false),
            (
                "Default application for “text/plain”: editor.desktop",
                false,
            ),
            (
                "Default application for “x-scheme-handler/opencode”: ",
                false,
            ),
        ] {
            assert_eq!(
                registered(|cmd| {
                    if cmd.get_program() == "xdg-mime" {
                        return Err("missing".into());
                    }
                    assert_eq!(cmd.get_program(), "gio");
                    assert!(
                        cmd.get_envs()
                            .any(|(k, v)| k == "LC_ALL" && v.is_some_and(|s| s == "C"))
                    );
                    assert_eq!(
                        cmd.get_args().collect::<Vec<_>>(),
                        ["mime", "x-scheme-handler/opencode"]
                    );
                    Ok(reply.as_bytes().to_vec())
                }),
                expected
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn preferred_terminal_uses_literal_arguments_and_searches_user_cli_locations() {
        let id = format!("ses_switchblade_quick_ai{}", "b".repeat(32));
        let plan = |preferred: &str, programs: &[&str]| {
            terminal(
                "relative:/fixture/bin".as_ref(),
                Some(Path::new("/fixture/home")),
                Some(Path::new(preferred)),
                &id,
                |path| programs.iter().any(|name| path == Path::new(name)),
            )
        };
        let cli = "/fixture/home/.opencode/bin/opencode";
        let local = "/fixture/home/.local/bin/opencode";
        let kitty = "/fixture/bin/kitty";
        let foot = "/fixture/tools with spaces/foot";
        let cmd = plan(foot, &[kitty, foot, cli, local]).unwrap();
        assert_eq!(cmd.get_program(), foot);
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), [cli, "--session", &id]);
        for key in ["ARGV0", "APPIMAGE", "APPDIR", "OWD"] {
            assert!(cmd.get_envs().any(|(k, v)| k == key && v.is_none()));
        }
        for invalid in ["kitty --hold", "relative/foot", "sh -c echo"] {
            let cmd = plan(invalid, &[kitty, local, "relative/foot"]).unwrap();
            assert_eq!(cmd.get_program(), kitty);
            assert_eq!(
                cmd.get_args().collect::<Vec<_>>(),
                ["-e", local, "--session", &id]
            );
        }
        let system = "/usr/local/bin/opencode";
        let cmd = plan(
            "gnome-terminal",
            &[system, kitty, "/fixture/bin/gnome-terminal"],
        )
        .unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["--", system, "--session", &id]
        );
        assert!(plan("kitty", &[kitty]).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn isolated_terminal_receives_only_session_id() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("silex oc {}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let make = |name: &str, script: &str| {
            let file = dir.join(name);
            fs::write(&file, script).unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
        };
        let id = format!("ses_switchblade_quick_ai{}", "b".repeat(32));
        make("opencode", "#!/bin/sh\nprintf '%s\\n' \"$@\"\n");
        assert!(terminal(dir.as_os_str(), None, None, &id, executable).is_none());
        make(
            "wezterm",
            "#!/bin/sh\n[ \"$1\" = start ] && [ \"$2\" = -- ] || exit 2\nshift 2\nexec \"$@\"\n",
        );
        let out = terminal(dir.as_os_str(), None, None, &id, executable)
            .unwrap()
            .env_clear()
            .output()
            .unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, format!("--session\n{id}\n").as_bytes());
    }
}
