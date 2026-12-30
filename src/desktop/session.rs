//! Hooks shared by the launcher and clipboard search fields.
use super::{Panel, egui};
use silex::dev_session::{Session, Snapshot};
use std::time::Instant;

#[derive(Default)]
pub(crate) struct SearchView {
    cursor: usize,
    scroll: i64,
    restoring: bool,
    restore_scroll: bool,
    pub(crate) enabled: bool,
}
impl SearchView {
    pub(crate) fn restore(&mut self, s: &Snapshot) {
        *self = Self {
            cursor: s.cursor,
            scroll: s.scroll,
            restoring: true,
            restore_scroll: true,
            enabled: true,
        };
    }
    pub(crate) fn edit(&mut self, response: &egui::Response, query: &str) {
        if !self.enabled {
            return;
        }
        let Some(mut state) = egui::TextEdit::load_state(&response.ctx, response.id) else {
            return;
        };
        if std::mem::take(&mut self.restoring) {
            let i = query[..query.floor_char_boundary(self.cursor)]
                .chars()
                .count();
            let cursor = egui::text::CCursor::new(i);
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
            egui::TextEdit::store_state(&response.ctx, response.id, state);
            response.request_focus();
            response.ctx.request_repaint();
        } else if let Some(range) = state.cursor.char_range() {
            self.cursor = query
                .char_indices()
                .nth(range.primary.index)
                .map(|(i, _)| i)
                .unwrap_or(query.len());
        }
    }
    pub(crate) fn list(&mut self) -> egui::ScrollArea {
        let list = egui::ScrollArea::vertical();
        if std::mem::take(&mut self.restore_scroll) {
            list.vertical_scroll_offset(self.scroll as f32 / 100.)
        } else {
            list
        }
    }
    pub(crate) fn offset(&mut self, y: f32) {
        self.scroll = (y * 100.).round() as i64;
    }
    pub(crate) fn capture(&self, s: &mut Snapshot, query: &str, selected: usize) {
        s.query = query.to_owned();
        s.cursor = self.cursor;
        s.scroll = self.scroll;
        s.selected = selected;
    }
}
impl Panel {
    pub(super) fn restore_view(&mut self, s: &Snapshot) {
        if self.app.mode == "clipboard" {
            self.deck.restore(&self.app, s);
        } else {
            self.query = s.query.clone();
            self.refresh();
            self.selected = s.selected.min(self.rows.len().saturating_sub(1));
        }
        self.search_view.restore(s);
    }
    pub(super) fn start_session(&mut self, session: Session) {
        self.restore_view(&session.initial);
        self.session = Some(session);
    }
    pub(super) fn tick_session(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let mut state = session.initial.clone();
        state.mode = self.app.mode.clone();
        state.files = state.mode == "file";
        if state.mode == "clipboard" {
            self.deck.snapshot(&mut state);
        } else {
            self.search_view
                .capture(&mut state, &self.query, self.selected);
        }
        ctx.input(|i| {
            if let Some(rect) = i.viewport().outer_rect {
                state.origin = Some((
                    (rect.min.x * 100.).round() as i64,
                    (rect.min.y * 100.).round() as i64,
                ));
            }
            if let Some(rect) = i.viewport().inner_rect {
                state.height = (rect.height().round() as u32).clamp(56, 460);
            }
        });
        match session.tick(state, Instant::now()) {
            Ok(Some(delay)) => ctx.request_repaint_after(delay),
            Ok(None) => {}
            Err(e) => self.notice = e,
        }
    }
}

#[test]
fn restores_byte_caret_before_typing_and_flushes_clipboard_filter() {
    use silex::Launcher;
    let home = std::env::temp_dir().join(format!("silex-dev-ui-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    for mode in ["root", "clipboard"] {
        let mut app = Launcher::new(home.clone(), true);
        let mut session = Session::open(&app, mode).unwrap();
        session.initial.mode = mode.into();
        session.initial.filter = 2;
        session.initial.query = "éx".into();
        session.initial.cursor = 2;
        session.initial.enter(&mut app).unwrap();
        let mut panel = Panel::new(app);
        panel.start_session(session);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |c| panel.draw(c));
        let input = egui::RawInput {
            events: vec![egui::Event::Text("a".into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |c| {
            panel.draw(c);
            panel.tick_session(c);
        });
        drop(panel);
        let app = Launcher::new(home.clone(), true);
        let restored = Session::open(&app, mode).unwrap().initial.clone();
        assert_eq!(restored.query, "éax", "{mode}");
        assert_eq!(restored.cursor, 3);
        assert_eq!(restored.filter, 2);
    }
    std::fs::remove_dir_all(home).unwrap();
}
