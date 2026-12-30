//! Native summon actions. The portable registry editor remains reachable
//! separately from these native chords to avoid translating Windows twice.
use super::{Launcher, Preferences, egui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Record,
    Use(&'static str),
    Reset,
    Portable,
}

fn actions(os: &str, explicit: bool) -> Vec<(&'static str, Action)> {
    let mut rows = vec![("Record Hotkey", Action::Record)];
    match os {
        "macos" => rows.extend([
            ("Use ⌘Space", Action::Use("Super+Space")),
            ("Use ⌥Space", Action::Use("Alt+Space")),
            ("Use ⌃Space", Action::Use("Ctrl+Space")),
        ]),
        "windows" => rows.extend([
            ("Use Alt+Space", Action::Use("Alt+Space")),
            ("Use Ctrl+Space", Action::Use("Ctrl+Space")),
        ]),
        _ => return Vec::new(),
    }
    if explicit {
        rows.push(("Reset to Default", Action::Reset));
    }
    rows.push(("Edit portable preference", Action::Portable));
    rows
}

pub(super) fn toggle(ui: &egui::Ui) -> bool {
    if ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
        .unwrap_or(false)
    {
        return false;
    }
    ui.input_mut(|input| {
        let mut open = false;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::K,
                modifiers: m,
                pressed: true,
                repeat,
                ..
            } = event
                && m.command
                && !m.shift
                && !m.alt
                && !(m.mac_cmd && m.ctrl)
            {
                open |= !*repeat;
                return false;
            }
            true
        });
        open
    })
}

impl Preferences {
    pub(super) fn preset_menu(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Launcher,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        let selected = self.nav.presets.take().unwrap_or_default();
        self.nav.focus = true;
        if !ui.input(|input| input.focused) || toggle(ui) {
            return;
        }
        let explicit = self.nav.summon.get().is_some_and(Option::is_some);
        let rows = actions(std::env::consts::OS, explicit);
        if rows.is_empty() {
            return;
        }
        let mut selected = selected.min(rows.len() - 1);
        let mut enter = false;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                    && modifiers.is_none()
                {
                    match key {
                        egui::Key::ArrowDown => selected = (selected + 1) % rows.len(),
                        egui::Key::ArrowUp => selected = (selected + rows.len() - 1) % rows.len(),
                        egui::Key::Enter => enter |= !*repeat,
                        _ => return true,
                    }
                    return false;
                }
                true
            });
        });
        ui.heading("Summon Hotkey");
        ui.weak(if app.demo {
            "Demo · global shortcuts disabled"
        } else {
            "Choose a preset to apply it immediately or record a custom shortcut."
        });
        let mut chosen = None;
        for (i, (label, action)) in rows.into_iter().enumerate() {
            if ui.selectable_label(i == selected, label).clicked() || (i == selected && enter) {
                chosen = Some(action);
            }
        }
        if ui.button("Back").clicked() {
            return;
        }
        if let Some(action) = chosen {
            self.apply_preset(app, action, apply);
        } else {
            self.nav.presets = Some(selected);
        }
    }

    fn apply_preset(
        &mut self,
        app: &mut Launcher,
        action: Action,
        apply: impl FnOnce(&mut Launcher, &str) -> Result<String, String>,
    ) {
        if app.demo {
            self.report(
                Err("Shortcut changes are disabled in demo mode.".into()),
                "",
            );
            return;
        }
        match action {
            Action::Portable => self.edit(app, "summon_hotkey"),
            Action::Record => {
                self.open_shortcut(false);
                self.recording = true;
            }
            Action::Reset => self.reset_summon(app, apply),
            Action::Use(chord) => {
                if let Some(owner) = self.bindings.owner(app, Some(chord)) {
                    self.report(Err(format!("{chord} is already assigned to {owner}")), "");
                    return;
                }
                self.shortcut = None;
                let _ = self.nav.summon.take();
                match apply(app, chord) {
                    Ok(message) => self.report(Ok(()), &message),
                    Err(message) => self.report(Err(message), ""),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_presets_are_not_portable_windows_slugs() {
        assert!(actions("linux", true).is_empty());
        for (os, keys) in [
            ("windows", vec!["Alt+Space", "Ctrl+Space"]),
            ("macos", vec!["Super+Space", "Alt+Space", "Ctrl+Space"]),
        ] {
            let rows = actions(os, false);
            assert_eq!(rows[0].1, Action::Record);
            assert_eq!(rows.last().unwrap().1, Action::Portable);
            assert!(!rows.iter().any(|(_, action)| *action == Action::Reset));
            assert!(
                actions(os, true)
                    .iter()
                    .any(|(_, action)| *action == Action::Reset)
            );
            let mut app = Launcher::new(Default::default(), true);
            let mut panel = Preferences::default();
            let mut applied = Vec::new();
            for (_, action) in rows {
                panel.apply_preset(&mut app, action, |_, _| panic!("changed demo"));
                app.demo = false;
                panel.apply_preset(&mut app, action, |_, key| {
                    applied.push(key.to_owned());
                    Ok("Applied".into())
                });
                app.demo = true;
            }
            assert_eq!(applied, keys);
            assert!(panel.page == super::super::Page::Option);
            assert_eq!(panel.nav.key, "summon_hotkey");
        }
    }
}
