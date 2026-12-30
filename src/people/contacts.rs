//! Browse an in-memory contact snapshot without loading remote photos.
mod actions;
pub(crate) mod root;
use super::{People, contact_values, field};
use eframe::egui::{self, Key, Modifiers, RichText};
use serde_json::Value;

fn company(row: &Value) -> String {
    [field(row, "title"), field(row, "organization")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn subtitle(row: &Value) -> String {
    let line = company(row);
    [
        line.as_str(),
        row["emails"][0].as_str().unwrap_or_default(),
        row["phones"][0].as_str().unwrap_or_default(),
    ]
    .into_iter()
    .find(|s| !s.is_empty() && *s != field(row, "name"))
    .unwrap_or_default()
    .to_owned()
}

fn birthday(value: &str) -> String {
    use chrono::NaiveDate;
    if let Some(rest) = value.strip_prefix("--") {
        if let Ok(d) = NaiveDate::parse_from_str(&format!("2000-{rest}"), "%Y-%m-%d") {
            return d.format("%B %-d").to_string();
        }
    } else if let Ok(d) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return d.format("%B %-d, %Y").to_string();
    }
    value.to_owned()
}

fn detail(ui: &mut egui::Ui, row: &Value, demo: bool, notice: &mut String) {
    let name = field(row, "name");
    let line = company(row);
    ui.horizontal(|ui| {
        ui.heading(if name.is_empty() { "Contact" } else { name });
        if !demo {
            actions::show(ui, row, notice);
            ui.menu_button("Copy", |ui| {
                for (label, value) in contact_values(row) {
                    if ui.button(format!("{label} · {value}")).clicked() {
                        ui.ctx().copy_text(value.to_owned());
                        ui.close();
                    }
                }
            });
        }
    });
    if line != name && !line.is_empty() {
        ui.weak(line);
    }
    ui.add_space(8.);
    let mut fields = contact_values(row);
    fields.sort_by_key(|(label, _)| label != "Birthday");
    for (label, value) in fields {
        if label == "Name" {
            continue;
        }
        ui.weak(RichText::new(&label).size(11.));
        if label == "Birthday" {
            ui.label(birthday(value));
        } else {
            ui.label(value);
        }
        ui.add_space(2.);
    }
}

// At the reference width the list occupies x=12..318 and the card
// x=346..731. Keep the same proportions when the host window narrows.
fn panes(area: egui::Rect) -> [egui::Rect; 2] {
    let scale = area.width() / 719.;
    [
        egui::Rect::from_min_max(
            area.min,
            egui::pos2(area.left() + 306. * scale, area.bottom()),
        ),
        egui::Rect::from_min_max(egui::pos2(area.left() + 334. * scale, area.top()), area.max),
    ]
}

impl People {
    pub(super) fn contacts_panel(
        &mut self,
        ui: &mut egui::Ui,
        app: &silex::Launcher,
        changed: bool,
    ) {
        let opening_from_root = std::mem::take(&mut self.from_root);
        if let Some(pending) = &self.opening_contact {
            match pending.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100)),
                result => {
                    self.opening_contact = None;
                    self.notice = if matches!(result, Ok(true)) {
                        "Opened contact"
                    } else {
                        "Cannot open this card. Read a fresh snapshot."
                    }
                    .into();
                }
            }
        }
        let search_id = ui.make_persistent_id("contacts-search");
        let selecting = ui.memory(|m| m.has_focus(search_id))
            && egui::TextEdit::load_state(ui.ctx(), search_id)
                .and_then(|state| state.cursor.char_range())
                .is_some_and(|r| !r.is_empty());
        if !app.demo
            && !opening_from_root
            && !changed
            && !selecting
            && let Some(row) = self.rows.get(self.selected)
        {
            actions::copy(ui, row, &mut self.notice);
        }
        let before = self.selected;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.selected = self.selected.saturating_sub(1);
            }
        });
        // egui computes directional focus before widgets see the events.
        // Keep typing in the search box after a keyboard selection.
        if before != self.selected {
            ui.memory_mut(|m| {
                m.move_focus(egui::FocusDirection::None);
                m.request_focus(search_id);
            });
        }
        let native = self
            .source
            .loaded
            .as_ref()
            .filter(|s| !app.demo && s.can_open_contact());
        let ready = native.is_some()
            && !opening_from_root
            && self.opening_contact.is_none()
            && !changed
            && !self.rows.is_empty();
        let mut open = ready
            && ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Enter)
                    || i.consume_key(Modifiers::COMMAND, Key::O)
            });
        let mut refresh = changed || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R));
        ui.horizontal(|ui| {
            let controls = if app.demo {
                0.
            } else if native.is_some() {
                150.
            } else {
                85.
            };
            let width = (ui.available_width() - controls).max(60.);
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(search_id)
                    .desired_width(width)
                    .hint_text("Search Contacts"),
            );
            if self.focus {
                search.request_focus();
                self.focus = false;
            }
            refresh |= search.changed();
            if !app.demo {
                refresh |= ui.button("Refresh").clicked();
                if native.is_some() {
                    open |= ui.add_enabled(ready, egui::Button::new("Open")).clicked();
                }
            }
        });
        if open
            && !refresh
            && let Some(snapshot) = native
            && let Some(selected) = self.rows.get(self.selected)
        {
            self.opening_contact = snapshot.open_contact(selected);
            if self.opening_contact.is_some() {
                self.notice = "Opening contact…".into();
                ui.ctx().request_repaint();
            } else {
                self.notice = "Cannot identify a unique contact. Read a fresh snapshot.".into();
            }
        }
        if refresh {
            self.selected = 0;
            self.refresh(app);
        }
        if !self.notice.is_empty() {
            ui.weak(&self.notice);
        }
        if self.rows.is_empty() {
            ui.weak("No matches");
            return;
        }
        ui.add_space(8.);
        let height = ui.available_height().min(344.);
        let (_, area) = ui.allocate_space(egui::vec2(ui.available_width(), height));
        let [list, card] = panes(area);
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            egui::ScrollArea::vertical()
                .id_salt("contacts-list")
                .max_height(height)
                .show_rows(ui, 36., self.rows.len(), |ui, visible| {
                    if before != self.selected && !visible.contains(&self.selected) {
                        let stride = 36. + ui.spacing().item_spacing.y;
                        let dy = (self.selected as f32 - visible.start as f32) * stride;
                        let target = ui.cursor().min + egui::vec2(0., dy);
                        ui.scroll_to_rect(
                            egui::Rect::from_min_size(target, egui::vec2(1., 36.)),
                            None,
                        );
                    }
                    for i in visible {
                        let row = &self.rows[i];
                        let title = field(row, "name");
                        let sub = subtitle(row);
                        let (rect, response) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 36.),
                            egui::Sense::click(),
                        );
                        let selected = i == self.selected;
                        let paint = ui.painter_at(rect);
                        if selected || response.hovered() {
                            let color = if selected {
                                ui.visuals().selection.bg_fill
                            } else {
                                ui.visuals().widgets.hovered.bg_fill
                            };
                            paint.rect_filled(rect, 8, color);
                        }
                        let center = egui::pos2(rect.left() + 19., rect.center().y);
                        let accent = ui.visuals().hyperlink_color;
                        paint.circle_filled(center, 11., accent.gamma_multiply(0.22));
                        paint.circle_filled(center - egui::vec2(0., 3.), 3., accent);
                        paint.rect_filled(
                            egui::Rect::from_center_size(
                                center + egui::vec2(0., 4.),
                                egui::vec2(12., 6.),
                            ),
                            3,
                            accent,
                        );
                        let pos = |dy| egui::pos2(rect.left() + 38., rect.center().y + dy);
                        paint.text(
                            pos(if sub.is_empty() { 0. } else { -7. }),
                            egui::Align2::LEFT_CENTER,
                            title,
                            egui::FontId::proportional(13.),
                            ui.visuals().text_color(),
                        );
                        if !sub.is_empty() {
                            paint.text(
                                pos(7.),
                                egui::Align2::LEFT_CENTER,
                                sub,
                                egui::FontId::proportional(11.),
                                ui.visuals().weak_text_color(),
                            );
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                selected,
                                title,
                            )
                        });
                        if response.clicked() {
                            self.selected = i;
                        }
                        if before != self.selected && i == self.selected {
                            response.scroll_to_me(None);
                        }
                    }
                });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(card), |ui| {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .corner_radius(10)
                .inner_margin(14)
                .show(ui, |ui| {
                    ui.set_min_height((height - 28.).max(1.));
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt("contacts-detail")
                        .max_height((height - 28.).max(1.))
                        .show(ui, |ui| {
                            detail(ui, &self.rows[self.selected], app.demo, &mut self.notice)
                        });
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pane_edges_follow_the_reference_and_scale_inside_the_window() {
        let area = egui::Rect::from_min_max(egui::pos2(12., 64.), egui::pos2(731., 408.));
        let [left, right] = panes(area);
        assert_eq!(
            (left.right(), right.left(), right.width()),
            (318., 346., 385.)
        );
        let [left, right] = panes(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(360., 250.),
        ));
        assert!(left.right() < right.left() && right.right() == 360.);
    }

    #[test]
    fn cursor_tracks_one_card_and_search_resets_it() {
        let mut app = silex::Launcher::new(Default::default(), true);
        app.mode = "contacts".into();
        let mut panel = People::default();
        let ctx = egui::Context::default();
        let mut frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &app));
                },
            );
            (
                panel.selected,
                panel.rows.len(),
                field(&panel.rows[panel.selected], "name").to_owned(),
            )
        };
        assert_eq!(frame(vec![]), (0, 6, "Ada Example".into()));
        let down = egui::Event::Key {
            key: Key::ArrowDown,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(frame(vec![down]), (1, 6, "Grace Sample".into()));
        assert_eq!(
            frame(vec![egui::Event::Text("apollo".into())]),
            (0, 1, "Margaret Mock".into())
        );
    }

    #[test]
    fn role_precedes_organization_and_organization_only_uses_email() {
        assert_eq!(
            subtitle(&json!({"name":"Ada","title":"Engineer","organization":"Engines"})),
            "Engineer · Engines"
        );
        assert_eq!(
            subtitle(
                &json!({"name":"Studio","organization":"Studio","emails":["team@example.org"]})
            ),
            "team@example.org"
        );
        assert_eq!(birthday("--02-29"), "February 29");
        assert_eq!(birthday("1992-02-29"), "February 29, 1992");
        assert_eq!(birthday("unknown"), "unknown");
    }
}
