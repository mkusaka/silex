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
#[path = "focus_x11.rs"]
mod platform;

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
