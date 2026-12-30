//! Pin a single selected instance. Recheck identity before presenting review
//! and immediately before delivery. No numeric kill, shell, or group fallback.
use super::review::Target;
use rustix::process::{Pid, PidfdFlags, Signal, geteuid, getuid, pidfd_open, pidfd_send_signal};
use std::os::fd::OwnedFd;

fn value<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
}

fn identity(target: &Target, uid: u32, status: &str, stat: &str) -> Option<()> {
    let (pid, tail) = stat.split_once(" (")?;
    let (name, fields) = tail.rsplit_once(')')?;
    let fields = fields.split_whitespace().collect::<Vec<_>>();
    let number = |i: usize| fields.get(i)?.parse::<u64>().ok();
    unprivileged(status, uid)?;
    if !name.is_ascii()
        || !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        || target.pid <= 1
        || target.pid != pid.parse::<u64>().ok()?
        || name != target.name
        || value(status, "Name:")? != name
        || !matches!(*fields.first()?, "R" | "S" | "D" | "T" | "I")
        || number(1)? <= 1
        || number(3)? == target.pid
        || number(19)? == 0
        || number(19)? != target.start?
        || value(status, "TracerPid:")? != "0"
        || value(status, "Tgid:")?.parse::<u64>().ok()? != target.pid
    {
        return None;
    }
    Some(())
}

fn unprivileged(status: &str, uid: u32) -> Option<()> {
    let ids = |key| {
        value(status, key)?
            .split_whitespace()
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .ok()
    };
    let groups = ids("Gid:")?;
    if uid == 0
        || ids("Uid:")? != [uid; 4]
        || groups.len() != 4
        || groups[0] == 0
        || groups != [groups[0]; 4]
    {
        return None;
    }
    for key in ["CapEff:", "CapPrm:", "CapAmb:", "CapInh:"] {
        if u64::from_str_radix(value(status, key)?, 16).ok()? != 0 {
            return None;
        }
    }
    Some(())
}

fn excluded_ancestor(
    target: u64,
    mut current: u64,
    mut parent: impl FnMut(u64) -> Option<u64>,
) -> bool {
    for _ in 0..64 {
        if current == target {
            return true;
        }
        if current == 1 {
            return false;
        }
        let Some(next) = parent(current) else {
            return true;
        };
        current = next;
    }
    true
}

fn check(target: &Target) -> Option<()> {
    let uid = getuid();
    let caller = std::fs::read_to_string("/proc/self/status").ok()?;
    unprivileged(&caller, uid.as_raw())?;
    if value(&caller, "Tgid:")?.parse::<u32>().ok()? != std::process::id()
        || uid != geteuid()
        || uid.as_raw() == 0
        || excluded_ancestor(target.pid, std::process::id().into(), |pid| {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
            value(&status, "PPid:")?.parse().ok()
        })
    {
        return None;
    }
    let read = |entry: &str| std::fs::read_to_string(format!("/proc/{}/{entry}", target.pid)).ok();
    identity(target, uid.as_raw(), &read("status")?, &read("stat")?)
}

pub(super) struct Pinned(OwnedFd);
impl Pinned {
    pub(super) fn open(target: &Target) -> Option<Self> {
        let pid = Pid::from_raw(i32::try_from(target.pid).ok()?)?;
        let fd = pidfd_open(pid, PidfdFlags::empty()).ok()?;
        check(target)?;
        Some(Self(fd))
    }

    pub(super) fn send(self, target: &Target) -> Option<()> {
        deliver(target, check, |signal| {
            pidfd_send_signal(self.0, signal).ok()
        })
    }
}
fn deliver(
    target: &Target,
    check: impl FnOnce(&Target) -> Option<()>,
    send: impl FnOnce(Signal) -> Option<()>,
) -> Option<()> {
    check(target)?;
    send(if target.force {
        Signal::KILL
    } else {
        Signal::TERM
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const STATUS: &str = "Name: worker\nTgid: 44\nTracerPid: 0\nGid: 1000 1000 1000 1000\nUid: 1000 1000 1000 1000\nCapEff: 0\nCapInh: 0\nCapAmb: 0\nCapPrm: 0";
    const STAT: &str = "44 (worker) S 20 33 40 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 912";
    #[test]
    fn rejected_identity_never_reaches_mock_signal() {
        let mut target = Target {
            pid: 44,
            name: "worker".into(),
            start: Some(912),
            force: false,
        };
        for (uid, status, stat) in [
            (0, STATUS.to_owned(), STAT.to_owned()),
            (1000, STATUS.replace("1000 1000", "1000 0"), STAT.to_owned()),
            (
                1000,
                STATUS.replace("CapPrm: 0", "CapPrm: a"),
                STAT.to_owned(),
            ),
            (
                1000,
                STATUS.replace("TracerPid: 0", "TracerPid: 5"),
                STAT.to_owned(),
            ),
            (1000, STATUS.to_owned(), STAT.replace("worker", "replaced")),
            (1000, STATUS.to_owned(), STAT.replace("912", "913")),
            (1000, STATUS.to_owned(), STAT.replace(" 40 ", " 44 ")),
            (1000, STATUS.to_owned(), STAT.replace(" 20 ", " 1 ")),
            (1000, STATUS.to_owned(), String::new()),
        ] {
            assert!(
                deliver(
                    &target,
                    |t| identity(t, uid, &status, &stat),
                    |_| panic!("unexpected delivery")
                )
                .is_none()
            );
        }
        for signal in [Signal::TERM, Signal::KILL] {
            target.force = signal == Signal::KILL;
            let mut calls = vec![];
            deliver(
                &target,
                |t| identity(t, 1000, STATUS, STAT),
                |s| {
                    calls.push(s);
                    Some(())
                },
            )
            .unwrap();
            assert_eq!(calls, [signal]);
        }
        assert!(excluded_ancestor(4, 10, |pid| pid.checked_sub(2)));
        assert!(excluded_ancestor(4, 10, |_| None));
        assert!(excluded_ancestor(4, 10, |_| Some(10)));
        assert!(!excluded_ancestor(4, 10, |_| Some(1)));
    }
}
