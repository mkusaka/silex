//! An explicit launcher action switches the process's active summon key.
//! Never change system shortcut preferences or silently displace an item key.
use super::{HotKey, Launcher, Shortcut, bindings, parse};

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
    activate: impl FnOnce(u32),
    new: HotKey,
    register: impl FnOnce(HotKey) -> bool,
    save: impl FnOnce() -> bool,
    unregister: impl FnOnce(HotKey) -> bool,
    cleanup: &mut Vec<HotKey>,
) -> Result<(), &'static str> {
    if current.id() == new.id() {
        // The active fallback can differ from the saved preference.
        return save()
            .then_some(())
            .ok_or("Could not save shortcut · previous shortcut retained");
    }
    if !register(new) {
        return Err("Shortcut unavailable · previous shortcut retained");
    }
    let saved = save();
    let release = if saved {
        activate(new.id());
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

// Welcome compares saved portable slugs. With only a legacy text binding
// (or an unreadable registry), leave it to the actual active listener.
fn refresh_preference(
    app: &mut Launcher,
    registry: Result<serde_json::Map<String, serde_json::Value>, String>,
) -> bool {
    app.options.remove("summon_hotkey");
    let Ok(mut registry) = registry else {
        return false;
    };
    if let Some(value) = registry.remove("summon_hotkey") {
        app.options.insert("summon_hotkey".into(), value);
    }
    true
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
        self.set_summon(app, label)
            .unwrap_or_else(|message| message)
    }

    pub(crate) fn set_summon(&mut self, app: &mut Launcher, spec: &str) -> Result<String, String> {
        if app.demo {
            return Err("Demo · shortcut changes disabled".into());
        }
        let label = silex::settings::shortcut(spec)?;
        let key = parse(&label)?;
        if cfg!(target_os = "macos")
            && key != self.key
            && key == parse("Super+Space")?
            && silex::settings::default_shortcut() != "Super+Space"
        {
            return Err("Spotlight owns Command+Space · shortcut unchanged".into());
        }
        let saved = bindings::load(&app.home.join("config"))
            .map_err(|_| "Cannot verify saved item shortcuts")?;
        if self.items.contains(&key)
            || saved
                .values()
                .any(|s| parse(s).is_ok_and(|binding| binding == key))
        {
            return Err("Shortcut already reserved · previous shortcut retained".into());
        }
        let mut persisted = false;
        let manager = &self.manager;
        let mut delivered = true;
        let result = replace(
            &mut self.key,
            |id| {
                delivered = super::LISTENER.lock().is_ok_and(|mut guard| {
                    guard.as_mut().is_some_and(|listener| {
                        listener.change_summon(id, &mut self.routes).is_ok()
                    })
                });
            },
            key,
            |k| manager.register(k).is_ok(),
            || {
                persisted =
                    silex::settings::cli(&["hotkey".into(), spec.into()], &app.home).is_ok();
                persisted
            },
            |k| manager.unregister(k).is_ok(),
            &mut self.items,
        );
        let refreshed = !persisted || {
            let registry = silex::settings::registry::overrides(&app.home.join("config"));
            refresh_preference(app, registry)
        };
        if !delivered {
            return Err("Shortcut saved · restart to reconnect the listener".into());
        }
        let warning = if refreshed {
            ""
        } else {
            " · Could not reread Settings. Welcome uses the active shortcut."
        };
        result
            .map(|()| format!("Summon shortcut · {label}{warning}"))
            .map_err(|message| format!("{message}{warning}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn refreshing_welcome_preserves_portable_slugs_and_falls_back_on_read_errors() {
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("appearance".into(), "dark".into());
        let mut stored = serde_json::Map::new();
        stored.insert("summon_hotkey".into(), "cmd+space".into());
        assert!(refresh_preference(&mut app, Ok(stored.clone())));
        assert_eq!(app.options["summon_hotkey"], "cmd+space");
        assert!(refresh_preference(&mut app, Ok(Default::default())));
        assert!(!app.options.contains_key("summon_hotkey"));
        assert!(refresh_preference(&mut app, Ok(stored)));
        assert!(!refresh_preference(&mut app, Err("read failed".into())));
        assert!(!app.options.contains_key("summon_hotkey"));
        assert_eq!(app.options["appearance"], "dark");
    }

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
        let active = Cell::new(old.id());
        let mut cleanup = vec![];
        assert!(
            replace(
                &mut current,
                |id| active.set(id),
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
                |id| active.set(id),
                new,
                |_| true,
                || false,
                |k| k == new,
                &mut cleanup
            )
            .is_err()
        );
        assert_eq!(current, old);
        assert_eq!(active.get(), old.id());
        assert!(cleanup.is_empty());
        replace(
            &mut current,
            |id| active.set(id),
            new,
            |_| true,
            || true,
            |k| {
                assert_eq!(active.get(), new.id());
                k == old
            },
            &mut cleanup,
        )
        .unwrap();
        assert_eq!(current, new);
        assert!(
            replace(
                &mut current,
                |id| active.set(id),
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
        assert_eq!(active.get(), old.id());
    }

    #[test]
    fn saving_the_active_fallback_does_not_register_or_release_it() {
        let key = parse("Alt+Space").unwrap();
        let active = Cell::new(key.id());
        let mut current = key;
        let mut cleanup = vec![];
        for saved in [false, true] {
            let result = replace(
                &mut current,
                |id| active.set(id),
                key,
                |_| panic!("register"),
                || saved,
                |_| panic!("release"),
                &mut cleanup,
            );
            assert_eq!(result.is_ok(), saved);
            assert_eq!(active.get(), key.id());
            assert!(cleanup.is_empty());
        }
    }
}
