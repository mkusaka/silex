//! A held primary action must never approve its own confirmation.
use super::egui;
use egui::{Event, Key};

// Egui synthesizes a click on focused buttons for Enter and Space, including
// repeats. Remove unsafe presses before either button processes them. Keep
// releases, pointer clicks and explicit accessibility actions intact.
fn default_enter(ui: &mut egui::Ui) -> bool {
    let composing = ui.data(|d| {
        d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
            .unwrap_or(false)
    });
    let enabled = ui.is_enabled() && !composing;
    let enter = ui.input_mut(|input| {
        let allow = enabled
            && input.focused
            && !input
                .events
                .iter()
                .any(|event| matches!(event, Event::Ime(_)));
        input.events.retain(|event| {
            !matches!(event, Event::Key {
                key: Key::Enter | Key::Space, pressed: true, repeat, modifiers, ..
            } if !allow || *repeat || !modifiers.is_none())
        });
        input.key_pressed(Key::Enter)
    });
    // A focused Cancel or other keyboard control owns its own Enter.
    enter && ui.memory(|m| m.focused().is_none())
}

pub(super) fn buttons(ui: &mut egui::Ui) -> Option<bool> {
    let enter = default_enter(ui);
    let confirm = ui.button("Confirm action");
    let cancel = ui.button("Cancel");
    if cancel.clicked() {
        Some(false)
    } else if confirm.clicked() || enter {
        Some(true)
    } else {
        None
    }
}

/// The frame that first displays a failure may still carry the action or
/// navigation that preceded it. Only a fresh press may start a new worker.
pub(super) fn retry(ui: &mut egui::Ui, ready: bool) -> bool {
    if !ready {
        ui.ctx().request_repaint();
        ui.add_enabled(false, egui::Button::new("Retry command"));
        return false;
    }
    let enter = default_enter(ui);
    let idle = ui.memory(|m| m.focused().is_none());
    let composing = ui.data(|d| {
        d.get_temp::<bool>(egui::Id::new("silex-ime-preedit"))
            .unwrap_or(false)
    });
    let shortcut = ui.input_mut(|input| {
        if !input.focused
            || !ui.is_enabled()
            || composing
            || input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::Ime(_)
                        | Event::Text(_)
                        | Event::Key {
                            key: Key::ArrowUp
                                | Key::ArrowDown
                                | Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Tab
                                | Key::PageUp
                                | Key::PageDown,
                            pressed: true,
                            ..
                        }
                )
            })
        {
            input.events.retain(|event| {
                !matches!(
                    event,
                    Event::Key {
                        key: Key::Enter | Key::Space,
                        pressed: true,
                        ..
                    }
                )
            });
            return false;
        }
        if !idle {
            return false;
        }
        let mut reload = enter;
        input.events.retain(|event| {
            if let Event::Key {
                key: Key::R,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.matches_exact(egui::Modifiers::COMMAND)
            {
                reload |= !repeat;
                return false;
            }
            true
        });
        reload
    });
    ui.button("Retry command").clicked() || shortcut
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, modifiers: egui::Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            modifiers,
            pressed,
            repeat: false,
            physical_key: None,
        }
    }

    fn frame(ctx: &egui::Context, events: Vec<Event>, focus: Option<bool>) -> Option<bool> {
        let mut result = None;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(approve) = focus {
                        let confirm = ui.button("Confirm action");
                        let cancel = ui.button("Cancel");
                        if approve {
                            confirm.request_focus();
                        } else {
                            cancel.request_focus();
                        }
                    } else {
                        result = buttons(ui);
                    }
                });
            },
        );
        result
    }

    #[test]
    fn a_held_primary_key_cannot_reconfirm_even_on_the_focused_button() {
        for trigger in [Key::Enter, Key::Space] {
            let ctx = egui::Context::default();
            let press = || key(trigger, egui::Modifiers::NONE, true);
            frame(&ctx, vec![press()], Some(true));
            // Egui computes repeats from the preceding raw press.
            assert_eq!(frame(&ctx, vec![press()], None), None);
            frame(&ctx, vec![key(trigger, egui::Modifiers::NONE, false)], None);
            assert_eq!(frame(&ctx, vec![press()], None), Some(true));
        }
    }

    #[test]
    fn fresh_enter_obeys_focus_modifiers_and_composition() {
        for (focus, modified, composing, expected) in [
            (None, false, false, Some(true)),
            (Some(false), false, false, Some(false)),
            (Some(true), true, false, None),
            (Some(true), false, true, None),
            (None, true, false, None),
        ] {
            let ctx = egui::Context::default();
            frame(&ctx, Vec::new(), focus);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("silex-ime-preedit"), composing));
            let modifiers = if modified {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            assert_eq!(
                frame(&ctx, vec![key(Key::Enter, modifiers, true)], None),
                expected
            );
        }
    }

    #[test]
    fn retry_requires_an_armed_error_and_a_fresh_isolated_press() {
        use egui::Modifiers;
        for (key_code, mods) in [(Key::Enter, Modifiers::NONE), (Key::R, Modifiers::COMMAND)] {
            let ctx = egui::Context::default();
            let press = || key(key_code, mods, true);
            let release = || key(key_code, mods, false);
            let run = |ready, events| {
                let mut activated = false;
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| activated = retry(ui, ready));
                    },
                );
                activated
            };
            assert!(!run(false, vec![press()]));
            assert!(!run(true, vec![press()]));
            assert!(!run(true, vec![release()]));
            assert!(!run(
                true,
                vec![key(Key::ArrowDown, Modifiers::NONE, true), press()]
            ));
            assert!(!run(
                true,
                vec![release(), key(Key::ArrowDown, Modifiers::NONE, false)]
            ));
            assert!(run(true, vec![press()]));
        }
    }
}
