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
fn terminal(path: &std::ffi::OsStr, sid: &str) -> Option<Command> {
    use std::os::unix::fs::PermissionsExt;
    let find = |name: &str| {
        std::env::split_paths(path)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(name))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
    };
    let binary = find("opencode")?;
    for name in [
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
    ] {
        if let Some(program) = find(name) {
            let mut cmd = Command::new(program);
            let prefix: &[&str] = match name {
                "xdg-terminal-exec" | "foot" | "kitty" => &[],
                "wezterm" => &["start", "--"],
                "gnome-terminal" => &["--"],
                _ => &["-e"],
            };
            cmd.args(prefix).arg(binary).args(["--session", sid]);
            return Some(cmd);
        }
    }
    None
}

fn launch(sid: &str, stop: &Cancel) -> Res<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    let link = format!("opencode://session/{sid}");
    #[cfg(target_os = "linux")]
    {
        // Avoid sending an unregistered scheme to the default web browser.
        if checked(
            Command::new("xdg-mime").args(["query", "default", "x-scheme-handler/opencode"]),
            None,
            1024,
            stop,
            2,
        )
        .is_ok_and(|bytes| !bytes.trim_ascii().is_empty())
            && checked(Command::new("xdg-open").arg(&link), None, 4096, stop, 5).is_ok()
        {
            return Ok(());
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut cmd = terminal(&path, sid).ok_or(FAILED)?;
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
        assert!(terminal(dir.as_os_str(), &id).is_none());
        make(
            "wezterm",
            "#!/bin/sh\n[ \"$1\" = start ] && [ \"$2\" = -- ] || exit 2\nshift 2\nexec \"$@\"\n",
        );
        let out = terminal(dir.as_os_str(), &id)
            .unwrap()
            .env_clear()
            .output()
            .unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, format!("--session\n{id}\n").as_bytes());
    }
}
