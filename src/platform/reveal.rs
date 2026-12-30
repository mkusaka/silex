//! Show one explicitly chosen file in the platform file manager.
use std::{
    path::Path,
    process::{Command, Stdio},
};

const WINDOWS: &str = include_str!("reveal.ps1");
const INVALID: &str = "Select an existing local file or application.";

fn plan(os: &str, target: &str) -> Result<Command, String> {
    if target.chars().any(char::is_control) {
        return Err(INVALID.into());
    }
    if os == "windows" {
        let path = target.replace('/', "\\");
        if !matches!(path.as_bytes(), [letter, b':', b'\\', _, ..] if letter.is_ascii_alphabetic())
            || path[3..].contains([':', '"', '<', '>', '|', '*', '?'])
            || path[3..]
                .split('\\')
                .any(|part| matches!(part, "" | "." | ".."))
        {
            return Err(INVALID.into());
        }
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            &format!("{WINDOWS}\nInvoke-SilexReveal"),
        ])
        .env("SILEX_REVEAL_PATH", path);
        return Ok(cmd);
    }
    if !target.starts_with('/') || target.starts_with("//") {
        return Err(INVALID.into());
    }
    match os {
        "macos" => {
            let mut cmd = Command::new("/usr/bin/open");
            cmd.args(["-R", target]);
            Ok(cmd)
        }
        "linux" => {
            let mut cmd = Command::new("xdg-open");
            cmd.arg(Path::new(target).parent().ok_or(INVALID)?);
            Ok(cmd)
        }
        _ => Err(INVALID.into()),
    }
}

/// Returns after dispatch. The Windows bridge checks local drive and file
/// availability before resolving one shortcut or selecting an item.
pub fn reveal(target: &str) -> Result<(), String> {
    let mut cmd = plan(std::env::consts::OS, target)?;
    if !cfg!(windows) && !Path::new(target).exists() {
        return Err(INVALID.into());
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the file manager.")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reveal_is_selection_only_and_never_interpolates_paths() {
        let file = "/fixture/Some App.app";
        let mac = plan("macos", file).unwrap();
        assert_eq!(mac.get_program(), "/usr/bin/open");
        assert_eq!(mac.get_args().collect::<Vec<_>>(), ["-R", file]);
        let path = r"Q:\Synthetic files\A & B's ($entry).lnk";
        let win = plan("windows", path).unwrap();
        assert!(
            !win.get_args()
                .any(|arg| arg.to_string_lossy().contains(path))
        );
        assert!(
            win.get_envs()
                .any(|(key, val)| key == "SILEX_REVEAL_PATH" && val.is_some_and(|v| v == path))
        );
        for bad in [
            "shell:AppsFolder\\x",
            r"\\remote\share\app",
            r"Q:\..\file",
            r"Q:\file:stream",
            "Q:file",
        ] {
            assert!(plan("windows", bad).is_err());
        }
        for os in ["windows", "macos", "linux"] {
            for bad in ["https://example.invalid", "relative", "/bad\nentry"] {
                assert!(plan(os, bad).is_err());
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn linux_opens_only_the_containing_directory() {
        let cmd = plan("linux", "/fixture/archive.desktop/folder/file.desktop").unwrap();
        assert_eq!(cmd.get_program(), "xdg-open");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["/fixture/archive.desktop/folder"]
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_compiles_selection_and_only_exercises_mock_resolvers() {
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            &format!("{WINDOWS}\n{}", include_str!("reveal_mock.ps1")),
        ]);
        let result = crate::native::execute_bounded::<1024>(cmd, None, true, 60).unwrap();
        assert_eq!(result.trim(), "ok");
    }
}
