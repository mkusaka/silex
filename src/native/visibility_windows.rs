//! Remember only top-level windows this instance asked Windows to minimize.
use super::{Command, Result, execute_bounded, powershell};
use std::{
    collections::BTreeSet,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const HELPERS: &str = include_str!("quit_windows.ps1");
const TYPES: &str = include_str!("visibility_windows.cs");
const SCRIPT: &str = include_str!("visibility_windows.ps1");
const INVALID: &str = "Invalid window response.";
const ORIGIN: &str = "Summon from the application to keep visible.";
const MAX: usize = 4096;
static TRACKED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(super) fn plan(key: &str, origin: Option<(u32, SystemTime)>) -> Result<Command> {
    let host = std::process::id();
    let (action, pid, cutoff) = match (key, origin) {
        ("unhide-all", None) => ("restore", 0, 0),
        ("hide-others", Some((pid, when)))
            if pid != host && (1..=i32::MAX as u32).contains(&pid) =>
        {
            let ticks = when
                .duration_since(UNIX_EPOCH)
                .map_err(|_| ORIGIN)?
                .as_nanos()
                / 100;
            (
                "hide",
                pid,
                i64::try_from(ticks + 116_444_736_000_000_000).map_err(|_| ORIGIN)?,
            )
        }
        _ => return Err(ORIGIN.into()),
    };
    let (_, shared) = HELPERS.split_once("# BEGIN pure policy").ok_or(INVALID)?;
    let (policy, _) = shared.split_once("# END window helpers").ok_or(INVALID)?;
    Ok(powershell(&format!(
        "{policy}\nAdd-Type -TypeDefinition @'\n{TYPES}\n'@\n& {{\n{SCRIPT}\n}} -Mode {action} -ExemptPid {pid} -SelfPid {host} -Cutoff {cutoff}"
    )))
}

fn update(tracked: &mut BTreeSet<String>, restore: bool, raw: &str) -> Result<String> {
    let mut lines = raw.lines();
    let mut counts = lines
        .next()
        .ok_or(INVALID)?
        .split_whitespace()
        .map(str::parse::<usize>);
    let (Some(Ok(count)), Some(Ok(_)), Some(Ok(failed)), None) =
        (counts.next(), counts.next(), counts.next(), counts.next())
    else {
        return Err(INVALID.into());
    };
    let mut changed = BTreeSet::new();
    for line in lines {
        let mut numbers = line.split(' ').map(str::parse::<u64>);
        let (Some(Ok(pid)), Some(Ok(started)), Some(Ok(hwnd)), Some(Ok(thread)), None) = (
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
        ) else {
            return Err(INVALID.into());
        };
        if !(1..=i32::MAX as u64).contains(&pid)
            || !(1..=i64::MAX as u64).contains(&started)
            || !(1..=i64::MAX as u64).contains(&hwnd)
            || !(1..=u32::MAX as u64).contains(&thread)
            || line != format!("{pid} {started} {hwnd} {thread}")
            || (restore && !tracked.contains(line))
            || !changed.insert(line.to_owned())
            || changed.len() > MAX
        {
            return Err(INVALID.into());
        }
    }
    if count != changed.len() {
        return Err(INVALID.into());
    }
    if restore {
        // Discard unmatched receipts after a completed scan. A later manual
        // minimize should not reactivate a stale restoration request.
        if failed == 0 {
            tracked.clear()
        } else {
            tracked.retain(|s| !changed.contains(s));
        }
    } else {
        tracked.extend(changed);
        while tracked.len() > MAX {
            tracked.pop_first();
        }
    }
    let verb = if restore { "Restore" } else { "Minimize" };
    if failed > 0 {
        return Err(format!("{verb} requests {count} · failed {failed}"));
    }
    Ok(format!("{verb} requests {count}"))
}

pub fn perform(key: &str, origin: Option<(u32, SystemTime)>) -> Result<String> {
    if !cfg!(windows) {
        return Err(ORIGIN.into());
    }
    let command = plan(key, origin)?;
    let restore = key == "unhide-all";
    let mut tracked = TRACKED
        .try_lock()
        .map_err(|_| "Another window operation is in progress.")?;
    if restore && tracked.is_empty() {
        return Ok("No windows minimized by Silex".into());
    }
    let input = if restore {
        tracked.iter().cloned().collect::<Vec<_>>().join("\n")
    } else {
        String::new()
    };
    let raw = execute_bounded::<524288>(command, Some(input.as_bytes()), true, 30)?;
    update(&mut tracked, restore, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_reviewed_numeric_receipts_are_restorable() {
        let mut tracked = BTreeSet::new();
        update(&mut tracked, false, "1 0 0\n42 999 888 2\r\n").unwrap();
        for invalid in [
            "1 0 0",
            "0 0 0\n42 999 888 2",
            "1 0 0\n42 999 888 3",
            "1 0 0\n42 999 888 2 extra",
            "2 0 0\n42 999 888 2\n42 999 888 2",
        ] {
            assert!(update(&mut tracked, true, invalid).is_err());
            assert_eq!(tracked.len(), 1);
        }
        update(&mut tracked, true, "0 2 0").unwrap();
        assert!(tracked.is_empty());
    }
    #[test]
    fn two_windows_from_one_process_have_independent_restore_receipts() {
        let mut tracked = BTreeSet::new();
        update(&mut tracked, false, "2 0 0\n42 999 104 88\n42 999 204 88").unwrap();
        assert_eq!(tracked.len(), 2);
        assert!(update(&mut tracked, true, "1 0 1\n42 999 104 88").is_err());
        assert_eq!(tracked, BTreeSet::from(["42 999 204 88".to_owned()]));
        update(&mut tracked, true, "1 0 0\n42 999 204 88").unwrap();
        assert!(tracked.is_empty());
    }
    #[test]
    fn visibility_commands_never_include_close_or_ambient_focus() {
        assert!(plan("hide-others", None).is_err());
        let command = plan("unhide-all", None).unwrap();
        let script = command.get_args().last().unwrap().to_str().unwrap();
        assert!(script.contains("ShowWindowAsync"));
        assert!(!script.contains("CloseMainWindow"));
        assert!(!script.contains("GetForegroundWindow"));
        assert!(!script.contains("UndoMinimizeALL"));
    }
}
