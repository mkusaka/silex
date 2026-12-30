//! Use a stable eight-column viewport and decode only visible bitmap strikes.
use super::actions::Action;
use super::*;
use egui::{Align2, Color32, FontId, Modifiers, Rect, Sense, Stroke, vec2};
const COLS: usize = 8;

fn move_cursor(i: usize, key: Key, count: usize) -> usize {
    let last = count.saturating_sub(1);
    match key {
        Key::ArrowUp => i.saturating_sub(COLS),
        Key::ArrowDown => i.saturating_add(COLS),
        Key::ArrowLeft => i.saturating_sub(1),
        Key::ArrowRight => i.saturating_add(1),
        Key::PageUp => i.saturating_sub(COLS * 5),
        Key::PageDown => i.saturating_add(COLS * 5),
        Key::Home => 0,
        Key::End => last,
        _ => i,
    }
    .min(last)
}
#[derive(Clone, Copy)]
pub(super) struct Layout {
    count: usize,
    pinned: usize,
}

impl Layout {
    fn split(self) -> usize {
        self.pinned.div_ceil(COLS)
    }
    fn rows(self) -> usize {
        self.split() + (self.count - self.pinned).div_ceil(COLS)
    }
    fn cell(self, i: usize) -> (usize, usize) {
        if i < self.pinned {
            (i / COLS, i % COLS)
        } else {
            let n = i - self.pinned;
            (self.split() + n / COLS, n % COLS)
        }
    }
    fn bounds(self, row: usize) -> std::ops::Range<usize> {
        let (start, end) = if row < self.split() {
            (row * COLS, self.pinned)
        } else {
            (self.pinned + (row - self.split()) * COLS, self.count)
        };
        start..(start + COLS).min(end)
    }
    fn y(self, row: usize) -> f32 {
        let headers = if self.pinned == 0 {
            0
        } else if row < self.split() {
            1
        } else {
            2
        };
        row as f32 * 72. + headers as f32 * 26.
    }
    fn visible_row(self, scroll: f32) -> usize {
        let mut row = ((scroll / 72.) as usize).min(self.rows().saturating_sub(1));
        while row > 0 && self.y(row - 1) + 66. > scroll {
            row -= 1;
        }
        row
    }
    pub(super) fn reveal(self, selected: usize, scroll: f32, height: f32) -> f32 {
        let (row, _) = self.cell(selected);
        let y = self.y(row);
        let start = if self.pinned > 0 && (row == 0 || row == self.split()) {
            y - 26.
        } else {
            y
        };
        scroll.clamp((y + 66. - height).max(0.), start)
    }
    fn step(self, i: usize, k: Key, top: usize, page: usize) -> usize {
        if self.pinned == 0 {
            return move_cursor(i, k, self.count);
        }
        let last = self.count - 1;
        let (row, col) = self.cell(i);
        let visible = (top..top + page).contains(&row);
        let first = self.bounds(top).start;
        let end = self.bounds((top + page - 1).min(self.rows() - 1)).end - 1;
        let delta = match k {
            Key::Home => return 0,
            Key::End => return last,
            Key::ArrowRight | Key::ArrowLeft | Key::ArrowDown if !visible => return first,
            Key::ArrowUp if !visible => return end,
            Key::ArrowLeft => return i.saturating_sub(1),
            Key::ArrowRight => return (i + 1).min(last),
            Key::ArrowUp => -1,
            Key::ArrowDown => 1,
            Key::PageUp => -(page as isize),
            Key::PageDown => page as isize,
            _ => return i,
        };
        let (r, c) = if visible { (row, col) } else { (top, 0) };
        let next = r.saturating_add_signed(delta).min(self.rows() - 1);
        let range = self.bounds(next);
        (range.start + c).min(range.end - 1)
    }
}

impl Grid {
    pub(super) fn rebuild(&mut self, query: &str) {
        self.hits = self.store.search(query, 4096);
        self.pinned = if query.trim().is_empty() {
            self.favorites.promote(&mut self.hits)
        } else {
            0
        };
        self.loaded_query = Some(query.to_owned());
    }
    pub(super) fn layout(&self) -> Layout {
        Layout {
            count: self.hits.len(),
            pinned: self.pinned,
        }
    }
    pub(super) fn favorite(
        &mut self,
        app: &Launcher,
        query: &str,
        selected: &mut usize,
        glyph: &str,
        title: &str,
    ) {
        if self.unreadable_favorites {
            self.message = "Cannot overwrite unreadable emoji-favorites.tsv".into();
            return;
        }
        match self.favorites.toggle(&app.home, app.demo, glyph) {
            Err(e) => self.message = e,
            Ok(pinned) => {
                self.message = format!(
                    "{} {glyph} {title}",
                    if pinned { "Pinned" } else { "Unpinned" }
                );
                self.rebuild(query);
                if (pinned || !query.trim().is_empty())
                    && let Some(i) = self.hits.iter().position(|(t, g)| t == title && g == glyph)
                {
                    *selected = i;
                }
                *selected = (*selected).min(self.hits.len().saturating_sub(1));
                self.scroll = self.layout().reveal(*selected, self.scroll, 354.);
            }
        }
    }

    pub(in crate::desktop::studio) fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &Launcher,
        query: &mut String,
        selected: &mut usize,
    ) -> bool {
        if !self.ready {
            self.enter(app, query);
        }
        if self.editing {
            self.form(ui, app, query, selected);
            return false;
        }
        let frame = ui.max_rect().expand(12.);
        let scale = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let pos =
            |x: f32, y: f32| frame.min + vec2(x * frame.width() / 750., y * frame.height() / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(pos(x, y), pos(x + w, y + h));
        let p = ui.painter().clone();
        let (ink, dim, tile) = if ui.visuals().dark_mode {
            (
                Color32::from_gray(234),
                Color32::from_rgb(149, 156, 167),
                Color32::from_gray(51),
            )
        } else {
            (
                Color32::from_gray(22),
                Color32::from_gray(88),
                Color32::from_gray(220),
            )
        };
        let text = |x, y, align, size: f32, t: &str, c| {
            p.text(pos(x, y), align, t, FontId::proportional(size * scale), c)
        };
        for y in [24., 32.] {
            p.line_segment([pos(30., y), pos(26., 28.)], Stroke::new(1.5 * scale, ink));
        }
        if ui
            .interact(
                rect(10., 10., 34., 36.),
                ui.id().with("emoji-back"),
                Sense::click(),
            )
            .on_hover_text("Back")
            .clicked()
        {
            return true;
        }
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        let was_menu = self.menu;
        let mut action = self.handle_keys(ui, query);
        let jump = if self.menu {
            None
        } else if key(Modifiers::COMMAND, Key::ArrowUp) {
            Some(Key::Home)
        } else if key(Modifiers::COMMAND, Key::ArrowDown) {
            Some(Key::End)
        } else if cfg!(target_os = "macos") && key(Modifiers::CTRL, Key::P) {
            Some(Key::ArrowUp)
        } else if key(Modifiers::CTRL, Key::N) {
            Some(Key::ArrowDown)
        } else {
            None
        };
        let input = ui.put(
            rect(48., 15., 538., 30.),
            egui::TextEdit::singleline(query)
                .interactive(!self.menu)
                .char_limit(256)
                .font(FontId::proportional(19.5 * scale))
                .hint_text(RichText::new("Search emoji…").color(dim))
                .frame(false),
        );
        if !self.menu {
            input.request_focus();
            self.focus = false;
        }
        if input.changed() {
            *selected = 0;
            self.scroll = 0.;
            if !self.failed {
                self.message.clear();
            }
        }
        if !self.drafting
            && let Some(value) = combos::run(query)
        {
            let offered = rect(609., 15., 118., 27.);
            p.rect_filled(offered, 9., tile);
            text(
                668.,
                28.,
                Align2::CENTER_CENTER,
                13.,
                if self.store.name(&value).is_some() {
                    "Edit combo"
                } else {
                    "Save combo"
                },
                ink,
            );
            if ui
                .interact(offered, ui.id().with("offer-combo"), Sense::click())
                .clicked()
            {
                action = Some(Action::Save);
            }
        }
        if self.loaded_query.as_ref() != Some(query) {
            self.rebuild(query);
            self.scroll = 0.;
        }
        let top = if self.drafting { 102. } else { 56. };
        let view = rect(12., top, 726., 410. - top);
        if self.drafting {
            p.rect_filled(rect(12., 56., 726., 38.), 8., tile);
            let items = combos::clusters(&self.draft).unwrap_or_default();
            for i in 0..6 {
                let slot = rect(22. + i as f32 * 39., 59., 32., 32.);
                p.rect_filled(slot, 6., dim.gamma_multiply(0.16));
                if let Some(g) = items.get(i) {
                    self.cache.paint(&p, slot, g, 23. * scale, ink);
                    if ui
                        .interact(slot, ui.id().with(("slot", i)), Sense::click())
                        .on_hover_text("Remove emoji")
                        .clicked()
                    {
                        action = Some(Action::DropSlot(i));
                    }
                }
            }
            text(
                282.,
                75.,
                Align2::CENTER_CENTER,
                13.,
                &format!("{} / 6", items.len()),
                dim,
            );
            text(
                325.,
                75.,
                Align2::LEFT_CENTER,
                13.,
                "Pick emoji to build a combo",
                ink,
            );
            if !items.is_empty() {
                let save = rect(609., 15., 118., 27.);
                p.rect_filled(save, 9., tile);
                text(668., 28., Align2::CENTER_CENTER, 13., "Save combo", ink);
                if ui
                    .interact(save, ui.id().with("save-draft"), Sense::click())
                    .clicked()
                {
                    action = Some(Action::Save);
                }
            }
        }
        let layout = self.layout();
        *selected = (*selected).min(self.hits.len().saturating_sub(1));
        if !self.menu {
            for k in [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::PageUp,
                Key::PageDown,
                Key::Home,
                Key::End,
            ] {
                if jump.map_or_else(|| ui.input(|i| i.key_pressed(k)), |j| j == k) {
                    *selected = layout.step(
                        *selected,
                        k,
                        layout.visible_row(self.scroll),
                        if self.drafting { 4 } else { 5 },
                    );
                    self.scroll = layout.reveal(*selected, self.scroll, 410. - top);
                }
            }
            let dy = ui.input(|i| {
                if i.pointer.hover_pos().is_some_and(|pt| view.contains(pt)) {
                    i.smooth_scroll_delta.y
                } else {
                    0.
                }
            });
            let max = (layout.y(layout.rows().saturating_sub(1)) + 66. - (410. - top)).max(0.);
            self.scroll = (self.scroll - dy / scale).clamp(0., max);
        }
        if self.hits.is_empty() {
            text(
                375.,
                229.,
                Align2::CENTER_CENTER,
                16.,
                "No matching emoji",
                dim,
            );
        }
        let first = layout.bounds(layout.visible_row(self.scroll)).start;
        let grid = p.with_clip_rect(view);
        if self.pinned > 0 {
            for (row, label) in [(0, "Favorites"), (layout.split(), "All")] {
                if row < layout.rows() {
                    grid.text(
                        pos(18., top + layout.y(row) - 13. - self.scroll),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(13. * scale),
                        dim,
                    );
                }
            }
        }
        for (i, (title, glyph)) in self.hits.iter().enumerate().skip(first).take(7 * COLS) {
            let (row, col) = layout.cell(i);
            let area = rect(
                12. + col as f32 * 91.5,
                top + layout.y(row) - self.scroll,
                85.5,
                66.,
            );
            if !area.intersects(view) {
                continue;
            }
            let hit = ui
                .interact(
                    area.intersect(view),
                    ui.id().with(("emoji", i)),
                    Sense::click(),
                )
                .on_hover_text(title);
            if *selected == i || hit.hovered() {
                grid.rect_filled(
                    area,
                    8.,
                    if *selected == i {
                        tile
                    } else {
                        dim.gamma_multiply(0.14)
                    },
                );
            }
            if *selected == i {
                grid.rect_stroke(
                    area,
                    8.,
                    Stroke::new(0.8 * scale, ink.gamma_multiply(0.12)),
                    egui::StrokeKind::Inside,
                );
            }
            self.cache.paint(
                &grid,
                area.shrink2(vec2(6., 10.) * scale),
                glyph,
                39. * scale,
                ink,
            );
            if hit.clicked() && !self.menu {
                *selected = i;
                action = Some(
                    if self.drafting || ui.input(|i| i.modifiers.shift || i.modifiers.alt) {
                        Action::Add
                    } else {
                        Action::Copy
                    },
                );
            }
        }
        if let Some((title, glyph)) = self.hits.get(*selected).cloned() {
            let saved = self.store.name(&glyph).is_some();
            let w = if saved { 72. } else { 23. };
            self.cache
                .paint(&p, rect(17., 424., w, 28.), &glyph, 17. * scale, ink);
            let title = if !self.message.is_empty() {
                self.message.clone()
            } else {
                title
            };
            let info = p.with_clip_rect(rect(21. + w, 417., 321. - w, 40.));
            let name = info.text(
                pos(20. + w, 438.),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13. * scale),
                ink,
            );
            if saved && self.message.is_empty() {
                info.text(
                    name.right_center(),
                    Align2::LEFT_CENTER,
                    "   ·   Combo",
                    FontId::proportional(13. * scale),
                    dim,
                );
            }
        } else if !self.message.is_empty() {
            text(17., 438., Align2::LEFT_CENTER, 12., &self.message, dim);
        }
        let button = |x: f32, w: f32, label: &str, color| {
            let r = rect(x, 422., w, 32.);
            let hit = ui.interact(r, ui.id().with(("emoji-footer", label)), Sense::click());
            if hit.hovered() {
                p.rect_filled(r, 6., tile);
            }
            text(x + w / 2., 438., Align2::CENTER_CENTER, 13., label, color);
            hit.clicked()
        };
        if self.drafting {
            if button(346., 64., "Cancel", dim) {
                action = Some(Action::Cancel)
            }
            if query.is_empty() && button(410., 74., "Remove", dim) {
                action = Some(Action::Undo)
            }
            if button(484., 64., "Save…", dim) {
                action = Some(Action::Save)
            }
        } else if button(420., 122., "Make a Combo…", dim) {
            action = Some(Action::Make);
        }
        use crate::desktop::results::shortcut;
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect(540., 423., 194., 30.))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        footer.spacing_mut().item_spacing.x = 8.;
        footer.visuals_mut().override_text_color = Some(dim);
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        if shortcut(&mut footer, "Actions", &[modifier, "K"]).clicked() {
            self.menu = !self.menu;
            self.menu_index = 0;
        }
        if self.drafting || !self.hits.is_empty() {
            footer.visuals_mut().override_text_color = Some(ink);
            let label = if self.drafting {
                "Add"
            } else if app.demo {
                "Paste"
            } else {
                "Copy"
            };
            if shortcut(&mut footer, label, &["Enter"]).clicked() {
                action = Some(if self.drafting {
                    Action::Add
                } else {
                    Action::Copy
                });
            }
        }
        if self.menu && was_menu && action != Some(Action::Favorite) {
            action = self.popup(ui, app, query, *selected);
        }
        if let Some(action) = action {
            self.execute(action, ui, app, query, selected);
        }
        false
    }
}
#[test]
fn eight_column_navigation_clamps_incomplete_rows() {
    assert_eq!(move_cursor(2, Key::ArrowDown, 20), 10);
    assert_eq!(move_cursor(10, Key::ArrowUp, 20), 2);
    assert_eq!(move_cursor(14, Key::ArrowDown, 19), 18);
    assert_eq!(move_cursor(0, Key::PageDown, 110), 40);
    assert_eq!(move_cursor(0, Key::End, 0), 0);
}

#[test]
fn partial_favorite_rows_keep_the_column_and_clip_offscreen_selection() {
    let layout = Layout {
        count: 23,
        pinned: 3,
    };
    assert_eq!(layout.rows(), 4);
    assert_eq!(layout.cell(2), (0, 2));
    assert_eq!(layout.cell(3), (1, 0));
    assert_eq!(layout.bounds(0), 0..3);
    assert_eq!(layout.bounds(1), 3..11);
    assert_eq!(layout.step(2, Key::ArrowRight, 0, 4), 3);
    assert_eq!(layout.step(3, Key::ArrowLeft, 0, 4), 2);
    assert_eq!(layout.step(1, Key::ArrowDown, 0, 4), 4);
    assert_eq!(layout.step(4, Key::ArrowUp, 0, 4), 1);
    assert_eq!(layout.step(9, Key::ArrowUp, 0, 4), 2);
    assert_eq!(layout.step(17, Key::ArrowDown, 0, 4), 22);
    assert_eq!(layout.step(1, Key::PageDown, 0, 2), 12);
    assert_eq!(layout.step(17, Key::PageUp, 2, 2), 2);
    assert_eq!(layout.step(0, Key::ArrowDown, 2, 2), 11);
    assert_eq!(layout.step(0, Key::ArrowUp, 1, 2), 18);
    for count in 0..40 {
        for pinned in 0..=count {
            let layout = Layout { count, pinned };
            let cells: Vec<_> = (0..layout.rows())
                .flat_map(|row| layout.bounds(row))
                .collect();
            assert_eq!(cells, (0..count).collect::<Vec<_>>());
            for i in 0..count {
                let (row, col) = layout.cell(i);
                assert_eq!(layout.bounds(row).nth(col), Some(i));
                assert_eq!(layout.visible_row(layout.y(row)), row);
                let scroll = layout.reveal(i, 0., 354.);
                assert!(layout.y(row) >= scroll && layout.y(row) + 66. <= scroll + 354.);
            }
        }
    }
}
