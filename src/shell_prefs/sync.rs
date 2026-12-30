//! One path for the Settings editor, shell commands and tray actions.
use super::{Launcher, Path, Profile, ShellPrefs, Style, egui};
use serde_json::Value;
use silex::settings::registry::{SHELL_KEYS, save_shell};

impl Profile {
    fn values(self) -> [Value; 4] {
        [
            self.dock.into(),
            self.menu.into(),
            self.style.label().to_ascii_lowercase().into(),
            self.thread.into(),
        ]
    }

    pub(super) fn publish(self, app: &mut Launcher) {
        for ((key, value), default) in SHELL_KEYS
            .into_iter()
            .zip(self.values())
            .zip(Self::default().values())
        {
            if value == default {
                app.options.remove(key);
            } else {
                app.options.insert(key.into(), value);
            }
        }
    }

    pub(super) fn save(self, home: &Path, previous: Self) -> Result<(), String> {
        save_shell(&home.join("config"), previous.values(), self.values())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Menu,
    Dock,
    Icon,
}

fn transaction(
    old: Profile,
    next: Profile,
    mut native: impl FnMut(Step, Profile) -> Result<(), String>,
    persist: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let mut applied = Vec::new();
    let result = (|| {
        let icon = old.style != next.style || old.thread != next.thread || (next.dock && !old.dock);
        for (step, changed) in [
            (Step::Menu, old.menu != next.menu),
            (Step::Dock, old.dock != next.dock),
            (Step::Icon, icon),
        ] {
            if changed {
                native(step, next)?;
                applied.push(step);
            }
        }
        persist()
    })();
    if let Err(error) = result {
        let mut restored = true;
        for step in applied.into_iter().rev() {
            restored &= native(step, old).is_ok();
        }
        return Err(if restored {
            error
        } else {
            "Could not restore every desktop change. Restart Silex to reload saved settings.".into()
        });
    }
    Ok(())
}

impl ShellPrefs {
    pub(crate) fn set_option(
        &mut self,
        ctx: &egui::Context,
        app: &mut Launcher,
        key: &str,
        value: &Value,
    ) -> Result<(), String> {
        let mut next = self.profile;
        match (key, value) {
            ("menu_bar_icon", Value::Bool(enabled)) => next.menu = *enabled,
            ("dock_icon", Value::Bool(enabled)) => next.dock = *enabled,
            ("app_icon_thread", Value::Bool(enabled)) => next.thread = *enabled,
            ("app_icon", Value::String(style)) if style == "velvet" => next.style = Style::Velvet,
            ("app_icon", Value::String(style)) if style == "vamp" => next.style = Style::Vamp,
            _ => return Err("Unknown desktop appearance choice.".into()),
        }
        self.apply(ctx, app, next)
    }

    pub(super) fn apply(
        &mut self,
        ctx: &egui::Context,
        app: &mut Launcher,
        next: Profile,
    ) -> Result<(), String> {
        let old = self.profile;
        if !app.demo {
            transaction(
                old,
                next,
                |step, profile| match step {
                    Step::Menu => self.set_menu(ctx, profile.menu),
                    #[cfg(target_os = "macos")]
                    Step::Dock => super::platform::dock(profile.dock),
                    #[cfg(not(target_os = "macos"))]
                    Step::Dock => Err("The Dock is available on macOS.".into()),
                    Step::Icon => Self::icon(ctx, profile),
                },
                || next.save(&app.home, old),
            )?;
        }
        self.profile = next;
        next.publish(app);
        self.message = if app.demo {
            "Preview updated."
        } else {
            "Saved."
        }
        .into();
        if next.thread != old.thread {
            self.previews.clear();
        }
        ctx.request_repaint();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_menu_dock_and_icon_roll_back_in_reverse_order() {
        let old = Profile::default();
        let next = Profile {
            dock: true,
            menu: true,
            ..old
        };
        let mut calls = Vec::new();
        let failed = transaction(
            old,
            next,
            |step, profile| {
                calls.push((step, profile));
                Ok(())
            },
            || Err("conflict".into()),
        );
        assert_eq!(failed, Err("conflict".into()));
        assert_eq!(
            calls,
            [
                (Step::Menu, next),
                (Step::Dock, next),
                (Step::Icon, next),
                (Step::Icon, old),
                (Step::Dock, old),
                (Step::Menu, old),
            ]
        );
        calls.clear();
        let denied = transaction(
            old,
            next,
            |step, profile| {
                calls.push((step, profile));
                if step == Step::Dock {
                    Err("denied".into())
                } else {
                    Ok(())
                }
            },
            || panic!("must not persist a rejected native change"),
        );
        assert_eq!(denied, Err("denied".into()));
        assert_eq!(
            calls,
            [(Step::Menu, next), (Step::Dock, next), (Step::Menu, old)]
        );
    }

    #[test]
    fn stale_or_invalid_shell_group_never_writes_a_partial_update() {
        let root =
            std::env::temp_dir().join(format!("silex-shell-sync-{}", getrandom::u64().unwrap()));
        let config = root.join("config");
        let file = config.join("control-settings.json");
        let old = Profile::default();
        let new = Profile {
            dock: true,
            menu: true,
            style: Style::Velvet,
            thread: true,
        };
        silex::settings::registry::command(
            &config,
            false,
            "set",
            &["accent".into(), "teal".into()],
        )
        .unwrap();
        new.save(&root, old).unwrap();
        let before = std::fs::read(&file).unwrap();
        let saved = silex::settings::registry::overrides(&config).unwrap();
        assert_eq!(saved["accent"], "teal");
        assert_eq!(saved["app_icon"], "velvet");
        assert!(old.save(&root, old).is_err());
        let mut invalid = old.values();
        invalid[3] = "bogus".into();
        assert!(save_shell(&config, new.values(), invalid).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn demo_editor_and_command_share_profile_without_host_effects() {
        let mut app = Launcher::new(Default::default(), true);
        let ctx = egui::Context::default();
        let mut shell = ShellPrefs::default();
        for (key, value) in [
            ("app_icon", Value::from("velvet")),
            ("app_icon_thread", Value::Bool(true)),
            ("menu_bar_icon", Value::Bool(true)),
            ("dock_icon", Value::Bool(true)),
        ] {
            shell.set_option(&ctx, &mut app, key, &value).unwrap();
            assert_eq!(app.options[key], value);
            assert_eq!(Profile::load(&app), shell.profile);
        }
        assert_eq!(shell.profile.style, Style::Velvet);
        shell.apply(&ctx, &mut app, Profile::default()).unwrap();
        assert!(SHELL_KEYS.iter().all(|k| !app.options.contains_key(*k)));
        assert_eq!(Profile::load(&app), shell.profile);
    }
}
