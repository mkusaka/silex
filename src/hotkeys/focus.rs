//! Capture only on explicit summon. Remember an application or window
//! identity, never its title, typed text, or selection.
#[cfg(target_os = "macos")]
mod platform {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
    pub struct Target(Retained<NSRunningApplication>);

    pub fn capture() -> Option<Target> {
        let previous = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        (previous != NSRunningApplication::currentApplication() && !previous.isTerminated())
            .then_some(Target(previous))
    }
    pub fn restore(target: Target) {
        if !target.0.isTerminated() && NSRunningApplication::currentApplication().isActive() {
            target
                .0
                .activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
}

#[cfg(target_os = "linux")]
fn output(mut command: std::process::Command) -> Option<String> {
    use std::{
        process::Stdio,
        time::{Duration, Instant},
    };
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let end = Instant::now() + Duration::from_millis(200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return String::from_utf8(child.wait_with_output().ok()?.stdout).ok();
            }
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(4)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::process::Command;
    pub struct Target {
        window: u64,
        pid: u32,
    }
    fn query(args: &[&str]) -> Option<String> {
        let mut cmd = Command::new("xdotool");
        cmd.args(args);
        super::output(cmd)
    }
    fn pid(window: u64) -> Option<u32> {
        query(&["getwindowpid", &window.to_string()])?
            .trim()
            .parse()
            .ok()
    }
    pub fn capture() -> Option<Target> {
        let window = query(&["getactivewindow"])?.trim().parse().ok()?;
        let owner = pid(window)?;
        (window != 0 && owner != 0 && owner != std::process::id())
            .then_some(Target { window, pid: owner })
    }
    pub fn restore(target: Target) {
        std::thread::spawn(move || {
            let current = query(&["getactivewindow"]).and_then(|id| id.trim().parse().ok());
            if current.and_then(pid) == Some(std::process::id())
                && pid(target.window) == Some(target.pid)
            {
                let _ = query(&["windowactivate", &target.window.to_string()]);
            }
        });
    }
}

#[cfg(windows)]
mod platform {
    use winsafe::HWND;

    pub struct Target {
        window: HWND,
        owner: (u32, u32),
    }

    pub fn capture() -> Option<Target> {
        let window = HWND::GetForegroundWindow()?;
        let owner = window.GetWindowThreadProcessId();
        (owner.0 != 0 && owner.1 != 0 && owner.1 != std::process::id())
            .then_some(Target { window, owner })
    }
    pub fn restore(target: Target) {
        let current = HWND::GetForegroundWindow();
        if current.is_some_and(|window| window.GetWindowThreadProcessId().1 == std::process::id())
            && target.window.IsWindow()
            && target.window.GetWindowThreadProcessId() == target.owner
        {
            let _ = target.window.SetForegroundWindow();
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod platform {
    pub struct Target;
    pub fn capture() -> Option<Target> {
        None
    }
    pub fn restore(_: Target) {}
}
pub(super) use platform::{Target, capture, restore};
