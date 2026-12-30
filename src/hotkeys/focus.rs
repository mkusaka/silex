//! Capture only on explicit summon. Remember an application or window
//! identity, never its title, typed text, or selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Foreground {
    pub retry: bool,
    pub hold: bool,
}

#[cfg(any(windows, target_os = "macos", test))]
fn classify(ours: bool, previous: bool, class: Option<&str>) -> Foreground {
    let candidate = class.is_some_and(|class| {
        [
            "IME",
            "MSCTFIME UI",
            "Microsoft.IME.UIManager.CandidateWindow.Host",
        ]
        .iter()
        .any(|name| class.eq_ignore_ascii_case(name))
    });
    Foreground {
        retry: !candidate && (ours || previous),
        hold: ours || candidate,
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn foreground(previous: Option<&Target>) -> Option<Foreground> {
    Some(platform::foreground(previous))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn foreground(_: Option<&Target>) -> Option<Foreground> {
    None
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
    pub struct Target(Retained<NSRunningApplication>);
    impl Target {
        pub(crate) fn dialog_owner(&self) -> Option<(u32, String)> {
            if self.0.isTerminated() {
                return None;
            }
            Some((
                self.0.processIdentifier().try_into().ok()?,
                self.0.bundleIdentifier()?.to_string(),
            ))
        }
    }

    pub fn capture() -> Option<Target> {
        let previous = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        (previous != NSRunningApplication::currentApplication() && !previous.isTerminated())
            .then_some(Target(previous))
    }
    pub(super) fn foreground(previous: Option<&Target>) -> super::Foreground {
        let Some(current) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return super::classify(false, false, None);
        };
        super::classify(
            current == NSRunningApplication::currentApplication(),
            previous.is_some_and(|target| !target.0.isTerminated() && current == target.0),
            None,
        )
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
#[path = "focus_x11.rs"]
mod platform;

#[cfg(windows)]
mod platform {
    use winsafe::HWND;

    pub struct Target {
        window: HWND,
        owner: (u32, u32),
    }

    impl Target {
        pub(crate) fn active_pid(&self) -> Option<u32> {
            (self.window.GetWindowThreadProcessId() == self.owner).then_some(self.owner.1)
        }
    }
    pub fn capture() -> Option<Target> {
        let window = HWND::GetForegroundWindow()?;
        let owner = window.GetWindowThreadProcessId();
        (owner.0 != 0 && owner.1 != 0 && owner.1 != std::process::id())
            .then_some(Target { window, owner })
    }
    pub(super) fn foreground(previous: Option<&Target>) -> super::Foreground {
        let Some(window) = HWND::GetForegroundWindow() else {
            return super::classify(false, false, None);
        };
        let owner = window.GetWindowThreadProcessId();
        super::classify(
            owner.1 == std::process::id(),
            previous.is_some_and(|target| target.window == window && target.owner == owner),
            window.GetClassName().ok().as_deref(),
        )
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

#[test]
fn unrelated_foreground_blocks_retry_and_ime_defers_blur() {
    assert_eq!(
        classify(false, false, None),
        Foreground {
            retry: false,
            hold: false
        }
    );
    assert_eq!(
        classify(true, false, None),
        Foreground {
            retry: true,
            hold: true
        }
    );
    assert_eq!(
        classify(false, true, None),
        Foreground {
            retry: true,
            hold: false
        }
    );
    for class in [
        "ime",
        "MSCTFIME UI",
        "Microsoft.IME.UIManager.CandidateWindow.Host",
    ] {
        assert_eq!(
            classify(false, true, Some(class)),
            Foreground {
                retry: false,
                hold: true
            }
        );
    }
}
