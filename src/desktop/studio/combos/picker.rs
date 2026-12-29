//! Use a stable eight-column viewport and decode only visible bitmap strikes.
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
impl Grid {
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
            self.form(ui, app, query);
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
        if key(Modifiers::COMMAND, Key::K) {
            self.menu = !self.menu;
        }
        let mut add = !self.menu && key(Modifiers::SHIFT, Key::Enter);
        let mut copy = !self.menu && !add && key(Modifiers::NONE, Key::Enter);
        let mut paste = false;
        let mut edit = false;
        let mut make = false;
        let input = ui.put(
            rect(48., 11., 538., 34.),
            egui::TextEdit::singleline(query)
                .char_limit(256)
                .font(FontId::proportional(19. * scale))
                .hint_text(RichText::new("Search emoji...").color(dim))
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
        if let Some(value) = combos::run(query) {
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
                self.edit(&value);
            }
        }
        if self.loaded_query.as_ref() != Some(query) {
            self.hits = self.store.search(query, 4096);
            self.loaded_query = Some(query.clone());
            self.scroll = 0.;
        }
        let top = if self.draft.is_empty() { 56. } else { 102. };
        let view = rect(12., top, 726., 410. - top);
        if !self.draft.is_empty() {
            p.rect_filled(rect(12., 56., 726., 38.), 8., tile);
            self.cache
                .paint(&p, rect(22., 57., 218., 36.), &self.draft, 26. * scale, ink);
            let ctl = |x, label: &str| {
                text(x, 75., Align2::CENTER_CENTER, 13., label, ink);
                ui.interact(
                    rect(x - 48., 57., 96., 36.),
                    ui.id().with(("draft", label)),
                    Sense::click(),
                )
                .clicked()
            };
            if ctl(453., "Undo") {
                combos::pop(&mut self.draft);
            }
            if ctl(549., "Clear") {
                self.draft.clear();
            }
            if ctl(663., "Name combo") && !self.draft.is_empty() {
                self.edit(&self.draft.clone());
            }
        }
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
                if ui.input(|i| i.key_pressed(k)) {
                    *selected = move_cursor(*selected, k, self.hits.len());
                    let y = (*selected / COLS) as f32 * 72.;
                    self.scroll = self.scroll.clamp((y + 66. - (410. - top)).max(0.), y);
                }
            }
            let dy = ui.input(|i| {
                if i.pointer.hover_pos().is_some_and(|pt| view.contains(pt)) {
                    i.smooth_scroll_delta.y
                } else {
                    0.
                }
            });
            let max = (self.hits.len().div_ceil(COLS) as f32 * 72. - 6. - (410. - top)).max(0.);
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
        let first = (self.scroll / 72.) as usize * COLS;
        let grid = p.with_clip_rect(view);
        for (i, (title, glyph)) in self.hits.iter().enumerate().skip(first).take(6 * COLS) {
            let area = rect(
                12. + (i % COLS) as f32 * 91.5,
                top + (i / COLS) as f32 * 72. - self.scroll,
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
            self.cache.paint(&grid, area, glyph, 36. * scale, ink);
            if hit.clicked() {
                *selected = i;
                add = ui.input(|i| i.modifiers.shift);
                copy = !add;
            }
        }
        if let Some((title, glyph)) = self.hits.get(*selected).cloned() {
            let saved = self.store.name(&glyph).is_some();
            let w = if saved { 72. } else { 23. };
            self.cache
                .paint(&p, rect(17., 423., w, 28.), &glyph, 17. * scale, ink);
            let title = if !self.message.is_empty() {
                self.message.clone()
            } else if saved {
                format!("{title}   ·   Combo")
            } else {
                title
            };
            p.with_clip_rect(rect(21. + w, 417., 321. - w, 40.)).text(
                pos(23. + w, 438.),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(12. * scale),
                dim,
            );
            let button = |x: f32, w: f32, label: &str, color| {
                let r = rect(x, 422., w, 32.);
                let hit = ui.interact(r, ui.id().with(("emoji-footer", label)), Sense::click());
                if hit.hovered() {
                    p.rect_filled(r, 6., tile);
                }
                text(x + w / 2., 438., Align2::CENTER_CENTER, 12., label, color);
                hit.clicked()
            };
            if button(420., 122., "Make a Combo...", dim) {
                make = true;
            }
            copy |= button(548., 75., "Copy  Enter", ink);
            if button(
                627.,
                105.,
                if cfg!(target_os = "macos") {
                    "Actions  Cmd K"
                } else {
                    "Actions  Ctrl K"
                },
                dim,
            ) {
                self.menu = !self.menu;
            }
            if self.menu && was_menu {
                let response = egui::Area::new("emoji-actions".into())
                    .movable(false)
                    .order(egui::Order::Foreground)
                    .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -40.))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_width(216.);
                            copy |= ui.button("Copy").clicked();
                            if !app.demo
                                && crate::clipboard_os::SUPPORTED
                                && app.options.get("clipboard.enabled")
                                    != Some(&serde_json::Value::Bool(false))
                            {
                                paste = ui.button("Paste in 3s").clicked();
                            }
                            add |= ui.button("Add to combo    Shift + Enter").clicked();
                            edit = saved && ui.button("Edit combo").clicked();
                        });
                    })
                    .response;
                if response.clicked_elsewhere() {
                    self.menu = false;
                }
            }
            if add || make || edit || paste || copy {
                self.menu = false;
            }
            if add || make {
                self.append(&glyph);
                if make {
                    query.clear();
                }
            } else if edit {
                self.edit(&glyph);
            } else if paste {
                self.message = crate::clipboard_os::paste_back(ui.ctx(), app, &glyph)
                    .map_or_else(|e| e, |()| "Switch to the target within 3 seconds".into());
            } else if copy {
                if app.demo {
                    self.message = "Demo · clipboard unchanged".into();
                } else {
                    ui.ctx().copy_text(glyph);
                    self.message = "Copied".into();
                }
            }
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
