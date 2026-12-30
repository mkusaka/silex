//! AppKit operations tied to the application from which Silex was summoned.
use super::{Command, Result, cmd, execute};
use std::time::{SystemTime, UNIX_EPOCH};

const SCRIPT: &str = include_str!("front_mac.js");
const QUIT: &str = include_str!("quit_mac.js");
const UNKNOWN: &str = "Summon from the application you want to target.";

pub(super) fn plan(key: &str, origin: Option<(u32, SystemTime)>) -> Result<Command> {
    let host = std::process::id();
    let (pid, before) = match (key, origin) {
        ("unhide-all", None) => (0, 0),
        ("hide-others" | "restart-frontmost", Some((pid, date)))
            if pid != host && (1..=i32::MAX as u32).contains(&pid) =>
        {
            let stamp = date
                .duration_since(UNIX_EPOCH)
                .map_err(|_| UNKNOWN)?
                .as_millis();
            if !(1..=9_007_199_254_740_991).contains(&stamp) {
                return Err(UNKNOWN.into());
            }
            (pid, stamp)
        }
        _ => return Err(UNKNOWN.into()),
    };
    let (policy, _) = QUIT.split_once("function run(argv)").ok_or(UNKNOWN)?;
    Ok(cmd(
        "/usr/bin/osascript",
        &[
            "-l",
            "JavaScript",
            "-e",
            &format!("{policy}\n{SCRIPT}"),
            "--",
            key,
            &pid.to_string(),
            &host.to_string(),
            &before.to_string(),
        ],
    ))
}

fn status(key: &str, raw: &str) -> Result<String> {
    if key == "restart-frontmost" {
        return match raw.trim() {
            "started" => Ok("Requested application restart".into()),
            "declined" => Err("The app stayed open. Check for a save prompt.".into()),
            "failed" => Err("The app closed but could not reopen.".into()),
            _ => Err(UNKNOWN.into()),
        };
    }
    let mut fields = raw.split_whitespace().map(str::parse::<u32>);
    let (Some(Ok(count)), Some(Ok(errors)), None) = (fields.next(), fields.next(), fields.next())
    else {
        return Err(UNKNOWN.into());
    };
    let noun = if count == 1 { "app" } else { "apps" };
    let summary = match (key, count) {
        ("hide-others", 0) => "No other apps to hide".into(),
        ("hide-others", _) => format!("Hid {count} other {noun}"),
        ("unhide-all", 0) => "No hidden apps".into(),
        ("unhide-all", _) => format!("Unhid {count} {noun}"),
        _ => return Err(UNKNOWN.into()),
    };
    if errors > 0 {
        Err(format!("{summary} · failed {errors}"))
    } else {
        Ok(summary)
    }
}

/// Call after validating the summon generation and reviewing a restart.
pub fn perform(key: &str, origin: Option<(u32, SystemTime)>) -> Result<String> {
    if !cfg!(target_os = "macos") {
        return Err(UNKNOWN.into());
    }
    status(key, &execute(plan(key, origin)?, None, true, 15)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unhide_is_allowed_without_a_captured_identity() {
        let target = std::process::id() + 1;
        let now = UNIX_EPOCH + std::time::Duration::from_secs(100);
        for key in ["restart-frontmost", "hide-others"] {
            for bad in [
                None,
                Some((0, now)),
                Some((std::process::id(), now)),
                Some((target, UNIX_EPOCH)),
            ] {
                assert!(plan(key, bad).is_err());
            }
            let request = plan(key, Some((target, now))).unwrap();
            let args = request.get_args().collect::<Vec<_>>();
            assert_eq!(args[5], key);
            assert_eq!(args[8], "100000");
            let script = args[3].to_str().unwrap();
            assert_eq!(script.matches("function run(argv)").count(), 1);
            assert!(!script.contains("frontmostApplication"));
            assert!(!script.contains("forceTerminate"));
        }
        assert!(plan("unhide-all", None).is_ok());
        assert!(plan("unhide-all", Some((target, now))).is_err());
        assert!(plan("other", None).is_err());
    }
    #[test]
    fn counts_and_restart_failures_are_not_conflated() {
        assert_eq!(status("hide-others", "1 0").unwrap(), "Hid 1 other app");
        assert_eq!(status("unhide-all", "4 0").unwrap(), "Unhid 4 apps");
        assert!(status("hide-others", "0 2").is_err());
        assert!(status("hide-others", "1 0 extra").is_err());
        assert!(status("restart-frontmost", "declined").is_err());
        assert!(status("restart-frontmost", "started").is_ok());
    }
}
