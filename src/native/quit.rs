//! Request normal application shutdown after a deliberate local confirmation.
use super::{Command, Result, UNAVAILABLE, cmd, execute, powershell};

pub fn bulk(key: &str) -> bool {
    matches!(key, "quit-all-apps" | "quit-all-other-apps")
}

fn plan(os: &str, key: &str, exempt: Option<u32>) -> Result<Command> {
    let host = std::process::id();
    let (mode, pid) = match (key, exempt) {
        ("quit-all-apps", None) => ("all", 0),
        ("quit-all-other-apps", Some(pid)) if pid > 0 && pid != host => ("others", pid),
        _ => return Err("Summon from the app you want to keep open.".into()),
    };
    match os {
        "macos" => Ok(cmd(
            "/usr/bin/osascript",
            &[
                "-l",
                "JavaScript",
                "-e",
                include_str!("quit_mac.js"),
                "--",
                mode,
                &pid.to_string(),
                &host.to_string(),
            ],
        )),
        "windows" => Ok(powershell(&format!(
            "& {{\n{}\n}} -Mode {mode} -ExemptPid {pid} -SelfPid {host}",
            include_str!("quit_windows.ps1")
        ))),
        _ => Err(UNAVAILABLE.into()),
    }
}

fn status(raw: &str) -> Result<String> {
    let mut fields = raw.split_whitespace().map(str::parse::<u32>);
    let (Some(Ok(requests)), Some(Ok(skipped)), Some(Ok(failed)), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err("Invalid quit report".into());
    };
    let summary = format!("Quit requests {requests} · skipped {skipped} · failed {failed}");
    if failed > 0 {
        Err(summary)
    } else {
        Ok(summary)
    }
}

/// The caller must confirm locally and revalidate the original foreground PID.
pub fn confirmed(key: &str, exempt: Option<u32>) -> Result<String> {
    status(&execute(
        plan(std::env::consts::OS, key, exempt)?,
        None,
        true,
        30,
    )?)
}

#[test]
fn an_unknown_origin_never_degrades_to_all() {
    for os in ["macos", "windows"] {
        for pid in [None, Some(0), Some(std::process::id())] {
            assert!(plan(os, "quit-all-other-apps", pid).is_err());
        }
        assert!(plan(os, "quit-all-apps", Some(3)).is_err());
        assert!(plan(os, "quit-all-apps", None).is_ok());
        assert!(plan(os, "quit-all-other-apps", Some(std::process::id() + 1)).is_ok());
    }
    assert!(plan("linux", "quit-all-apps", None).is_err());
    assert!(status("0 0 1").is_err());
    assert!(status("1 2 0").is_ok());
    assert!(status("1 2 0 extra").is_err());
    for key in ["quit-all-apps", "quit-all-other-apps"] {
        assert!(super::run(key).is_err());
    }
}
