//! Restore through the window manager. Do not move the keyboard focus
//! directly or assume an XWayland window is the compositor's active window.
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window},
    rust_connection::RustConnection,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Owner {
    window: Window,
    pid: u32,
}

struct Display {
    client: RustConnection,
    root: Window,
    active: Atom,
    pid: Atom,
}

impl Display {
    fn open() -> Option<Self> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
        {
            return None;
        }
        let (client, index) = x11rb::connect(None).ok()?;
        let root = client.setup().roots.get(index)?.root;
        let atom = |name| {
            let id = client.intern_atom(true, name).ok()?.reply().ok()?.atom;
            (id != x11rb::NONE).then_some(id)
        };
        let active = atom(b"_NET_ACTIVE_WINDOW")?;
        let pid = atom(b"_NET_WM_PID")?;
        Some(Self {
            client,
            root,
            active,
            pid,
        })
    }

    fn property(&self, window: Window, atom: Atom, kind: AtomEnum) -> Option<u32> {
        let reply = self
            .client
            .get_property(false, window, atom, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        if reply.type_ != u32::from(kind) || reply.bytes_after != 0 {
            return None;
        }
        reply.value32()?.next().filter(|v| *v != 0)
    }

    fn owner(&self, window: Window) -> Option<Owner> {
        Some(Owner {
            window,
            pid: self.property(window, self.pid, AtomEnum::CARDINAL)?,
        })
    }

    fn foreground(&self) -> Option<Owner> {
        self.owner(self.property(self.root, self.active, AtomEnum::WINDOW)?)
    }
}

pub struct Target {
    display: Display,
    previous: Owner,
}

pub fn capture() -> Option<Target> {
    capture_from(Display::open()?)
}

fn capture_from(display: Display) -> Option<Target> {
    let previous = display.foreground()?;
    (previous.pid != std::process::id()).then_some(Target { display, previous })
}

fn activation(
    atom: Atom,
    previous: Owner,
    verified: Option<Owner>,
    current: Option<Owner>,
) -> Option<ClientMessageEvent> {
    let current = current?;
    if current.pid != std::process::id()
        || previous.pid == current.pid
        || verified != Some(previous)
    {
        return None;
    }
    Some(ClientMessageEvent::new(
        32,
        previous.window,
        atom,
        [2, CURRENT_TIME, current.window, 0, 0],
    ))
}

pub fn restore(target: Target, still_hidden: impl Fn() -> bool) {
    let Target { display, previous } = target;
    let Some(message) = activation(
        display.active,
        previous,
        display.owner(previous.window),
        display.foreground(),
    ) else {
        return;
    };
    if still_hidden() {
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        if let Ok(cookie) = display
            .client
            .send_event(false, display.root, mask, message)
        {
            let _ = cookie.check();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activation_needs_both_original_pid_and_foreground_ownership() {
        let ours = Owner {
            window: 11,
            pid: std::process::id(),
        };
        let previous = Owner {
            window: 7,
            pid: ours.pid + 1,
        };
        let recycled = Owner {
            pid: ours.pid + 2,
            ..previous
        };
        for (verified, active) in [
            (None, Some(ours)),
            (Some(recycled), Some(ours)),
            (Some(previous), Some(recycled)),
            (Some(previous), None),
        ] {
            assert!(activation(33, previous, verified, active).is_none());
        }
        let event = activation(33, previous, Some(previous), Some(ours)).unwrap();
        assert_eq!(event.window, 7);
        assert_eq!(event.type_, 33);
        assert_eq!(event.data.as_data32(), [2, CURRENT_TIME, 11, 0, 0]);
    }

    // Use private, unmapped windows for the simulated WM. Never select
    // events on or change properties of the X server's actual root.
    #[test]
    #[ignore = "requires an isolated Xvfb session"]
    fn x11_focus_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        use x11rb::{
            protocol::{
                Event,
                xproto::{CreateWindowAux, PropMode, WindowClass},
            },
            wrapper::ConnectionExt as _,
        };
        assert_eq!(std::env::var("SILEX_TEST_XVFB").as_deref(), Ok("1"));
        let (wm, index) = x11rb::connect(None)?;
        let screen = &wm.setup().roots[index];
        let active = wm.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
        let pid = wm.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
        let existing = wm
            .get_property(false, screen.root, active, AtomEnum::ANY, 0, 1)?
            .reply()?;
        assert_eq!(existing.type_, x11rb::NONE, "requires an isolated display");
        let root = wm.generate_id()?;
        let previous = wm.generate_id()?;
        let launcher = wm.generate_id()?;
        for window in [root, previous, launcher] {
            let (parent, mask) = if window == root {
                (screen.root, EventMask::SUBSTRUCTURE_NOTIFY)
            } else {
                (root, EventMask::NO_EVENT)
            };
            wm.create_window(
                screen.root_depth,
                window,
                parent,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().event_mask(mask),
            )?
            .check()?;
        }
        let ours = std::process::id();
        for (window, value) in [(previous, ours + 1), (launcher, ours)] {
            wm.change_property32(PropMode::REPLACE, window, pid, AtomEnum::CARDINAL, &[value])?
                .check()?;
        }
        let foreground = |id| -> Result<(), Box<dyn std::error::Error>> {
            wm.change_property32(PropMode::REPLACE, root, active, AtomEnum::WINDOW, &[id])?
                .check()?;
            Ok(())
        };
        let display = || Display {
            root,
            ..Display::open().unwrap()
        };
        foreground(previous)?;
        let target = capture_from(display()).unwrap();
        foreground(launcher)?;
        assert!(capture_from(display()).is_none());
        restore(target, || true);
        let mut messages = Vec::new();
        while let Some(event) = wm.poll_for_event()? {
            if let Event::ClientMessage(message) = event {
                messages.push(message);
            }
        }
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].window, previous);
        assert_eq!(messages[0].type_, active);
        assert_eq!(
            messages[0].data.as_data32(),
            [2, CURRENT_TIME, launcher, 0, 0]
        );
        foreground(previous)?;
        let stale = capture_from(display()).unwrap();
        foreground(launcher)?;
        wm.change_property32(
            PropMode::REPLACE,
            previous,
            pid,
            AtomEnum::CARDINAL,
            &[ours + 2],
        )?
        .check()?;
        restore(stale, || true);
        assert!(wm.poll_for_event()?.is_none());
        Ok(())
    }
}
