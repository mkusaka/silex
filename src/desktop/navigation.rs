//! Switchblade's NavStep precedence for root results, inspector fields, settings and Actions.
use super::{Key, egui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

fn chord(key: Key, m: egui::Modifiers, windows: bool, menu: bool) -> Option<Step> {
    // egui maps physical Ctrl to command on Linux and Windows. Never steal
    // Ctrl+K from Actions. A distinct Ctrl modifier is available on macOS.
    let control = !windows && m.ctrl && !m.command && !m.alt;
    if menu && m.command && m.shift && matches!(key, Key::ArrowUp | Key::ArrowDown) {
        return None; // reserved for Move Favorite
    }
    match key {
        Key::Home => Some(Step::First),
        Key::End => Some(Step::Last),
        Key::ArrowUp if m.command => Some(Step::First),
        Key::ArrowDown if m.command => Some(Step::Last),
        Key::PageUp => Some(Step::PageUp),
        Key::PageDown => Some(Step::PageDown),
        Key::ArrowUp if m.alt => Some(Step::PageUp),
        Key::ArrowDown if m.alt => Some(Step::PageDown),
        Key::ArrowUp => Some(Step::Up),
        Key::ArrowDown => Some(Step::Down),
        Key::P | Key::K if control => Some(Step::Up),
        Key::N | Key::J if control => Some(Step::Down),
        _ => None,
    }
}

fn event(event: &egui::Event, menu: bool) -> Option<Step> {
    match event {
        egui::Event::Key {
            key,
            modifiers,
            pressed: true,
            ..
        } => chord(*key, *modifiers, cfg!(windows), menu),
        _ => None,
    }
}

pub(super) fn read(ctx: &egui::Context, menu: bool) -> Option<Step> {
    if ctx
        .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
        .unwrap_or(false)
    {
        return None;
    }
    ctx.input(|i| {
        if i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))) {
            return None;
        }
        i.events.iter().rev().find_map(|e| event(e, menu))
    })
}

/// Defer removal until widgets that inspect physical Home/End have seen them.
/// The search editor must never process the same chord as a text command.
pub(super) fn consume(ctx: &egui::Context, menu: bool) {
    ctx.input_mut(|i| i.events.retain(|e| event(e, menu).is_none()));
}

// On Windows, text_input.blood gives plain Home/End to a nonempty
// query (and Shift+Home/End to text selection) before list navigation.
fn filter_edit(event: &egui::Event, editing: bool, windows: bool) -> bool {
    windows
        && matches!(event, egui::Event::Key {
        key: Key::Home | Key::End, pressed: true, modifiers: m, ..
    } if !m.command && !m.ctrl && !m.alt && (editing || m.shift))
}

impl Step {
    pub(crate) fn filtered_list(ctx: &egui::Context, editing: bool) -> Option<Self> {
        let step = read(ctx, false)?;
        if ctx.input(|input| {
            !input.focused
                || input.events.iter().any(|e| {
                    matches!(e, egui::Event::Text(_) | egui::Event::Paste(_))
                        || filter_edit(e, editing, cfg!(windows))
                })
        }) {
            return None;
        }
        consume(ctx, false);
        Some(step)
    }

    pub(super) fn apply(self, index: usize, count: usize, page: usize) -> usize {
        let last = count.saturating_sub(1);
        let index = index.min(last);
        match self {
            Step::Up => index.saturating_sub(1),
            Step::Down => (index + 1).min(last),
            Step::PageUp => index.saturating_sub(page.max(1)),
            Step::PageDown => index.saturating_add(page.max(1)).min(last),
            Step::First => 0,
            Step::Last => last,
        }
    }
}

/// Record fully visible rows from the last paint. Tall answer cards and
/// section headings therefore reduce the page without counting as extra rows.
#[derive(Default, Clone, Copy)]
pub(crate) struct Page {
    first: usize,
    count: usize,
    manual: bool,
}

impl Page {
    pub(crate) fn fixed(first: usize, count: usize) -> Self {
        Self {
            first,
            count,
            manual: true,
        }
    }

    pub(crate) fn begin(&mut self, ctx: &egui::Context) {
        self.first = 0;
        self.count = 0;
        self.manual |= ctx.input(|i| i.raw_scroll_delta.y != 0.);
    }
    pub(crate) fn row(&mut self, index: usize, rect: egui::Rect, clip: egui::Rect) {
        if rect.top() >= clip.top() && rect.bottom() <= clip.bottom() {
            if self.count == 0 {
                self.first = index;
            }
            self.count += 1;
        }
    }
    pub(crate) fn advance(&mut self, step: Step, index: usize, total: usize) -> usize {
        let size = self.count.max(1);
        let off_screen = std::mem::take(&mut self.manual)
            && self.count > 0
            && !(self.first..self.first + size).contains(&index);
        if off_screen {
            match step {
                Step::Up => return (self.first + size - 1).min(total.saturating_sub(1)),
                Step::Down => return self.first.min(total.saturating_sub(1)),
                _ => {}
            }
        }
        step.apply(if off_screen { self.first } else { index }, total, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers as M;

    #[test]
    fn windows_filter_owns_plain_home_and_end_during_text_edits() {
        for key in [Key::Home, Key::End] {
            let event = |modifiers| egui::Event::Key {
                key,
                physical_key: None,
                modifiers,
                pressed: true,
                repeat: false,
            };
            assert!(filter_edit(&event(M::NONE), true, true));
            assert!(filter_edit(&event(M::SHIFT), false, true));
            assert!(!filter_edit(&event(M::NONE), false, true));
            assert!(!filter_edit(&event(M::COMMAND), true, true));
            assert!(!filter_edit(&event(M::NONE), true, false));
        }
    }

    #[test]
    fn normalized_control_does_not_conflict_with_primary_actions_or_favorites() {
        for (key, step) in [
            (Key::P, Step::Up),
            (Key::K, Step::Up),
            (Key::N, Step::Down),
            (Key::J, Step::Down),
        ] {
            assert_eq!(chord(key, M::CTRL, false, false), Some(step));
            for m in [M::NONE, M::COMMAND, M::COMMAND | M::CTRL, M::ALT | M::CTRL] {
                assert_eq!(chord(key, m, false, false), None);
            }
            assert_eq!(chord(key, M::CTRL, true, false), None);
        }
        assert_eq!(
            chord(Key::ArrowDown, M::ALT | M::COMMAND, false, false),
            Some(Step::Last)
        );
        assert_eq!(
            chord(Key::ArrowUp, M::COMMAND | M::SHIFT, false, true),
            None
        );
    }

    #[test]
    fn page_uses_complete_rows_and_reanchors_after_mouse_scrolling() {
        let mut page = Page {
            manual: true,
            ..Default::default()
        };
        let clip = egui::Rect::from_min_max(egui::pos2(0., 41.), egui::pos2(800., 201.));
        for i in 0..7 {
            page.row(
                i,
                egui::Rect::from_min_size(egui::pos2(0., 40. * i as f32), egui::vec2(800., 40.)),
                clip,
            );
        }
        assert_eq!((page.first, page.count), (2, 3));
        let mut reverse = page;
        assert_eq!(page.advance(Step::Down, 0, 8), 2);
        assert_eq!(reverse.advance(Step::Up, 0, 8), 4);
        assert_eq!(page.advance(Step::PageDown, 2, 8), 5);
        assert_eq!(page.advance(Step::PageDown, 5, 8), 7);
        assert_eq!(page.advance(Step::PageUp, 7, 8), 4);
        assert_eq!(page.advance(Step::Last, 2, 0), 0);
    }

    #[test]
    fn paging_preserves_the_query_and_action_filters() {
        let mut panel = super::super::Panel::new(silex::Launcher::new(Default::default(), true));
        let ctx = egui::Context::default();
        let press = |panel: &mut super::super::Panel, key, modifiers| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(750., 460.),
                )),
                modifiers,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .into(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| panel.draw(ctx));
        };
        press(&mut panel, Key::Home, M::NONE);
        press(&mut panel, Key::PageDown, M::NONE);
        let page = panel.selected;
        assert!(page > 1 && page + 1 < panel.rows.len());
        press(&mut panel, Key::ArrowUp, M::ALT);
        assert_eq!(panel.selected, 0);
        press(&mut panel, Key::ArrowDown, M::COMMAND);
        assert_eq!(panel.selected + 1, panel.rows.len());
        panel.query = "a".into();
        panel.refresh();
        press(&mut panel, Key::End, M::NONE);
        assert_eq!(panel.query, "a");
        assert_eq!(panel.selected + 1, panel.rows.len());
        panel.selected = panel
            .rows
            .iter()
            .position(|row| panel.app.can_favorite(row))
            .unwrap();
        panel.actions = true;
        panel.actions_query = "i".into();
        press(&mut panel, Key::End, M::NONE);
        assert!(panel.menu_index > 0);
        press(&mut panel, Key::Home, M::NONE);
        assert_eq!(panel.menu_index, 0);
        assert_eq!(panel.actions_query, "i");
        assert_eq!(panel.query, "a");
    }
}
