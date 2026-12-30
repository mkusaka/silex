//! An explicit launcher action switches the process's active summon key.
//! Never change system shortcut preferences or silently displace an item key.
use super::{HotKey, Launcher, Shortcut, bindings, parse};
use std::sync::atomic::Ordering;

fn next(os: &str, current: HotKey, spotlight: bool) -> Result<&'static str, &'static str> {
    let primary = match os {
        "macos" => "Super+Space",
        "windows" => "Ctrl+Space",
        _ => return Err("Summon presets unavailable on this platform"),
    };
    if parse(primary).is_ok_and(|key| key == current) {
        Ok("Alt+Space")
    } else if os == "macos" && spotlight {
        Err("Spotlight owns Command+Space · shortcut unchanged")
    } else {
        Ok(primary)
    }
}

/// Both keys remain registered until the preference write succeeds. The
/// listener changes its accepted ID before we release the old registration.
fn replace(
    current: &mut HotKey,
    active: &std::sync::atomic::AtomicU32,
    new: HotKey,
    register: impl FnOnce(HotKey) -> bool,
    save: impl FnOnce() -> bool,
    unregister: impl FnOnce(HotKey) -> bool,
    cleanup: &mut Vec<HotKey>,
) -> Result<(), &'static str> {
    if !register(new) {
        return Err("Shortcut unavailable · previous shortcut retained");
    }
    let saved = save();
    let release = if saved {
        active.store(new.id(), Ordering::Release);
        std::mem::replace(current, new)
    } else {
        new
    };
    if !unregister(release) {
        // Keep track of the unused key for a second release attempt on exit.
        cleanup.push(release);
        return Err(if saved {
            "Shortcut changed · restart to release the previous binding"
        } else {
            "Could not save shortcut · restart to release the unused binding"
        });
    }
    if !saved {
        return Err("Could not save shortcut · previous shortcut retained");
    }
    Ok(())
}

impl Shortcut {
    pub(crate) fn switch_preset(&mut self, app: &mut Launcher) -> String {
        if app.demo {
            return "Demo · shortcut changes disabled".into();
        }
        let spotlight =
            cfg!(target_os = "macos") && silex::settings::default_shortcut() != "Super+Space";
        let label = match next(std::env::consts::OS, self.key, spotlight) {
            Ok(spec) => spec,
            Err(message) => return message.into(),
        };
        let Ok(key) = parse(label) else {
            return "Invalid shortcut preset".into();
        };
        let Ok(saved) = bindings::load(&app.home.join("config")) else {
            return "Cannot verify saved item shortcuts".into();
        };
        if self.items.contains(&key)
            || saved
                .values()
                .any(|s| parse(s).is_ok_and(|binding| binding == key))
        {
            return "Shortcut already reserved · previous shortcut retained".into();
        }
        let manager = &self.manager;
        let result = replace(
            &mut self.key,
            &self.active,
            key,
            |k| manager.register(k).is_ok(),
            || silex::settings::cli(&["hotkey".into(), label.into()], &app.home).is_ok(),
            |k| manager.unregister(k).is_ok(),
            &mut self.items,
        );
        if self.key == key {
            app.options.insert("summon_hotkey".into(), label.into());
        }
        match result {
            Ok(()) => format!("Summon shortcut · {label}"),
            Err(message) => message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn platform_presets_toggle_without_reassigning_spotlight() {
        let alt = parse("Alt+Space").unwrap();
        let cmd = parse("Super+Space").unwrap();
        let ctrl = parse("Ctrl+Space").unwrap();
        assert_eq!(next("macos", cmd, true), Ok("Alt+Space"));
        assert_eq!(next("macos", alt, false), Ok("Super+Space"));
        assert!(next("macos", alt, true).is_err());
        assert_eq!(next("windows", alt, false), Ok("Ctrl+Space"));
        assert_eq!(next("windows", ctrl, false), Ok("Alt+Space"));
        assert!(next("linux", ctrl, false).is_err());
    }

    #[test]
    fn registration_and_persistence_failures_keep_the_old_dispatch_id() {
        let old = parse("Alt+Space").unwrap();
        let new = parse("Ctrl+Space").unwrap();
        let mut current = old;
        let active = AtomicU32::new(old.id());
        let mut cleanup = vec![];
        assert!(
            replace(
                &mut current,
                &active,
                new,
                |_| false,
                || panic!(),
                |_| panic!(),
                &mut cleanup
            )
            .is_err()
        );
        assert!(
            replace(
                &mut current,
                &active,
                new,
                |_| true,
                || false,
                |k| k == new,
                &mut cleanup
            )
            .is_err()
        );
        assert_eq!(current, old);
        assert_eq!(active.load(Ordering::Acquire), old.id());
        assert!(cleanup.is_empty());
        replace(
            &mut current,
            &active,
            new,
            |_| true,
            || true,
            |k| {
                assert_eq!(active.load(Ordering::Acquire), new.id());
                k == old
            },
            &mut cleanup,
        )
        .unwrap();
        assert_eq!(current, new);
        assert!(
            replace(
                &mut current,
                &active,
                old,
                |_| true,
                || true,
                |_| false,
                &mut cleanup
            )
            .is_err()
        );
        assert_eq!(cleanup, [new]);
        assert_eq!(current, old);
        assert_eq!(active.load(Ordering::Acquire), old.id());
    }
}
