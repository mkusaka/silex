//! Preserve IME candidate navigation before reading launcher shortcuts.
use eframe::egui::{Context, Event, Id, ImeEvent, Key, ViewportCommand};

#[cfg(feature = "hotkeys")]
mod summon;
#[cfg(feature = "hotkeys")]
pub use summon::Shortcut;

fn stop_preview(ctx: &Context) {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    if let Some(cancel) = ctx.data(|d| d.get_temp::<Arc<AtomicBool>>(Id::new("silex-camera-stop")))
    {
        cancel.store(true, Ordering::Release);
    }
}

pub fn set_visible(ctx: &Context, show: bool) {
    if !show {
        stop_preview(ctx)
    }
    #[cfg(feature = "hotkeys")]
    summon::sync_visibility(ctx, show);
    ctx.send_viewport_cmd(ViewportCommand::Visible(show));
    if show {
        ctx.send_viewport_cmd(ViewportCommand::Focus)
    }
    ctx.request_repaint();
}

fn filter(events: &mut Vec<Event>, mut active: bool) -> bool {
    let mut guard = active;
    for event in events.iter() {
        match event {
            Event::Ime(ImeEvent::Preedit(s)) => {
                active = !s.is_empty();
                guard |= active;
            }
            Event::Ime(ImeEvent::Commit(_)) => {
                active = false;
                guard = true;
            }
            Event::Ime(ImeEvent::Disabled) | Event::WindowFocused(false) => {
                active = false;
            }
            _ => {}
        }
    }
    if guard {
        events.retain(|event| {
            !matches!(
                event,
                Event::Key {
                    pressed: true,
                    key: Key::Enter | Key::Escape | Key::ArrowUp | Key::ArrowDown | Key::Tab,
                    ..
                }
            ) && !matches!(event,Event::Key{pressed:true,key:Key::K,modifiers,..}if modifiers.command)
        });
    }
    active
}

pub fn guard_ime(ctx: &Context) {
    let id = Id::new("silex-ime-preedit");
    let active = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let next = ctx.input_mut(|input| filter(&mut input.events, active) && input.focused);
    if active != next {
        ctx.data_mut(|d| d.insert_temp(id, next));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(key: Key) -> Event {
        Event::Key {
            key,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn candidate_selection_and_commit_keep_text_and_suppress_actions() {
        let mut events = vec![
            press(Key::ArrowDown),
            Event::Ime(ImeEvent::Preedit("に".into())),
        ];
        assert!(filter(&mut events, false));
        assert_eq!(events.len(), 1);
        let mut events = vec![
            press(Key::Enter),
            Event::Ime(ImeEvent::Commit("日本".into())),
        ];
        assert!(!filter(&mut events, true));
        assert!(matches!(&events[..],[Event::Ime(ImeEvent::Commit(s))] if s=="日本"));
        let mut events = vec![press(Key::Enter)];
        assert!(!filter(&mut events, false));
        assert_eq!(events.len(), 1);
    }
    #[test]
    fn cancel_and_blur_end_preedit_without_dismissing_panel() {
        for end in [
            Event::Ime(ImeEvent::Disabled),
            Event::Ime(ImeEvent::Preedit(String::new())),
            Event::WindowFocused(false),
        ] {
            let mut events = vec![end, press(Key::Escape)];
            assert!(!filter(&mut events, true));
            assert_eq!(events.len(), 1);
        }
    }

    #[test]
    fn editor_commits_once_without_activating_search() {
        use eframe::egui;
        let ctx = Context::default();
        let mut text = String::new();
        let mut frame = |events| {
            let input = egui::RawInput {
                focused: true,
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                guard_ime(ctx);
                assert!(!ctx.input(|i| i.key_pressed(Key::Enter)));
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.text_edit_singleline(&mut text).request_focus();
                });
            });
        };
        frame(vec![]);
        frame(vec![]);
        frame(vec![
            Event::Ime(ImeEvent::Enabled),
            Event::Ime(ImeEvent::Preedit("にほん".into())),
        ]);
        frame(vec![
            press(Key::Enter),
            Event::Ime(ImeEvent::Commit("日本".into())),
        ]);
        assert_eq!(text, "日本");
    }
}
