//! Row navigation follows the visible viewport, even after pointer scrolling.
use super::{Deck, egui};
use egui::{Key, Modifiers};

#[derive(Default)]
pub(super) struct Viewport {
    first: usize,
    page: usize,
}

impl Viewport {
    pub(super) fn update(&mut self, offset: f32, height: f32) {
        self.first = (offset / 36.).ceil() as usize;
        self.page = ((height / 36.).floor() as usize).max(1);
    }
    fn step(&self, key: Key, current: usize, count: usize) -> usize {
        let last = count.saturating_sub(1);
        let page = self.page.max(1);
        let first = self.first.min(last);
        let bottom = (first + page - 1).min(last);
        let visible = (first..=bottom).contains(&current);
        let base = if visible { current } else { first };
        match key {
            Key::Home => 0,
            Key::End => last,
            Key::PageUp => base.saturating_sub(page),
            Key::PageDown => (base + page).min(last),
            Key::ArrowUp if !visible => bottom,
            Key::ArrowDown if !visible => first,
            Key::ArrowUp => current.saturating_sub(1),
            _ => (current + 1).min(last),
        }
    }
}

impl Deck {
    pub(super) fn move_selection(&mut self, ui: &egui::Ui) {
        let hit = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        let prev = hit(Modifiers::SHIFT, Key::Tab);
        if prev || hit(Modifiers::NONE, Key::Tab) {
            self.category = (self.category + if prev { 4 } else { 1 }) % 5;
            self.selected = None;
            self.scroll = true;
            self.filter();
            return;
        }
        let mut step = None;
        for k in [Key::ArrowUp, Key::ArrowDown] {
            let up = k == Key::ArrowUp;
            if hit(Modifiers::COMMAND, k) {
                step = Some(if up { Key::Home } else { Key::End });
                break;
            }
            if hit(Modifiers::ALT, k) {
                step = Some(if up { Key::PageUp } else { Key::PageDown });
                break;
            }
            let ctrl = if up {
                [Key::P, Key::K]
            } else {
                [Key::N, Key::J]
            };
            if hit(Modifiers::NONE, k)
                || cfg!(target_os = "macos") && ctrl.iter().any(|&key| hit(Modifiers::CTRL, key))
            {
                step = Some(k);
                break;
            }
        }
        let key = step.or_else(|| {
            [Key::Home, Key::End, Key::PageUp, Key::PageDown]
                .into_iter()
                .find(|&k| hit(Modifiers::NONE, k))
        });
        if let Some(k) = key {
            let old = self
                .visible
                .iter()
                .position(|&id| Some(id) == self.selected)
                .unwrap_or_default();
            let new = self.viewport.step(k, old, self.visible.len());
            self.selected = self.visible.get(new).copied();
            self.scroll = true;
            self.links.confirming = None;
            self.confirm = None;
            self.notice.clear();
        }
    }
}

#[test]
fn offscreen_selection_returns_to_current_viewport() {
    let mut v = Viewport::default();
    v.update(73., 188.);
    assert_eq!(v.step(Key::ArrowDown, 0, 21), 3);
    assert_eq!(v.step(Key::ArrowUp, 20, 21), 7);
    assert_eq!(v.step(Key::PageDown, 20, 21), 8);
    assert_eq!(v.step(Key::PageUp, 7, 21), 2);
    assert_eq!(v.step(Key::Home, 20, 21), 0);
    assert_eq!(v.step(Key::End, 1, 21), 20);
    assert_eq!(v.step(Key::ArrowUp, 0, 0), 0);
}

#[test]
fn tab_wraps_filters_and_empty_results_keep_deck_shortcuts() {
    let app = super::Launcher::new(Default::default(), true);
    let mut deck = Deck::default();
    let ctx = egui::Context::default();
    let press = |deck: &mut Deck, key, modifiers| {
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                physical_key: None,
            }],
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| deck.show(ui, &app));
        });
        assert!(output.platform_output.commands.is_empty());
    };
    press(&mut deck, Key::End, Modifiers::NONE);
    assert_eq!(deck.selected, Some(8));
    press(&mut deck, Key::ArrowUp, Modifiers::COMMAND);
    assert_eq!(deck.selected, Some(0));
    press(&mut deck, Key::Tab, Modifiers::SHIFT);
    assert_eq!(deck.category, 4);
    press(&mut deck, Key::Tab, Modifiers::NONE);
    assert_eq!(deck.category, 0);
    press(&mut deck, Key::Tab, Modifiers::NONE);
    assert_eq!(deck.category, 1);
    assert!(deck.visible.is_empty());
    press(&mut deck, Key::D, Modifiers::COMMAND);
    assert!(deck.preview);
    assert!(deck.queue.is_empty());
}
