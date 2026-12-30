//! Restart only a reviewed foreground process. No fallthrough to current focus.
use super::{Command, Result, execute, powershell};
use std::time::{SystemTime, UNIX_EPOCH};

const LAUNCHER: &str = include_str!("restart_windows.ps1");
const QUIT: &str = include_str!("quit_windows.ps1");
const ORIGIN: &str = "Summon from the application you want to restart.";

fn plan(target: Option<u32>, host: u32, now: SystemTime) -> Result<Command> {
    let pid = target
        .filter(|p| *p != host && (1..=i32::MAX as u32).contains(p))
        .ok_or(ORIGIN)?;
    let elapsed = now.duration_since(UNIX_EPOCH).map_err(|_| ORIGIN)?;
    // Windows FILETIME counts 100-nanosecond ticks since 1601.
    let cutoff =
        i64::try_from(elapsed.as_nanos() / 100 + 116_444_736_000_000_000).map_err(|_| ORIGIN)?;
    let (_, functions) = QUIT.split_once("# BEGIN pure policy").ok_or(ORIGIN)?;
    let (protected, _) = functions
        .split_once("function Invoke-SilexQuitPlan")
        .ok_or(ORIGIN)?;
    Ok(powershell(&format!(
        "{protected}\n& {{\n{LAUNCHER}\n}} -TargetPid {pid} -SelfPid {host} -Cutoff {cutoff}"
    )))
}

/// Call only after a local confirmation and a fresh check of the summoned
/// window's thread, PID and summon generation.
pub fn confirmed(origin: Option<(u32, SystemTime)>) -> Result<String> {
    if !cfg!(windows) {
        return Err(ORIGIN.into());
    }
    let (pid, reviewed) = origin.ok_or(ORIGIN)?;
    let command = plan(Some(pid), std::process::id(), reviewed)?;
    let raw = execute(command, None, true, 20)?;
    match raw.trim() {
        "started" => Ok("Requested application restart".into()),
        "declined" => Err("The app stayed open. Check for a save prompt.".into()),
        "failed" => Err("The app closed but could not reopen.".into()),
        _ => Err("Cannot safely restart the selected app.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_binds_only_the_reviewed_process_and_excludes_bulk_commands() {
        for target in [None, Some(0), Some(9), Some(u32::MAX)] {
            assert!(plan(target, 9, UNIX_EPOCH).is_err());
        }
        let command = plan(Some(55), 9, UNIX_EPOCH).unwrap();
        let script = command.get_args().last().unwrap().to_str().unwrap();
        assert!(script.contains("function Test-SilexProtectedWindow"));
        assert!(script.ends_with("-TargetPid 55 -SelfPid 9 -Cutoff 116444736000000000"));
        assert_eq!(script.matches(".CloseMainWindow()").count(), 1);
        for excluded in [
            "Invoke-SilexQuitPlan",
            "GetForegroundWindow",
            "Stop-Process",
            ".Kill(",
            "-Verb RunAs",
        ] {
            assert!(!script.contains(excluded));
        }
    }
}
