//! Open With is a local collection snapshot. Filtering must not change the
//! browser saved in the draft until the user explicitly picks a row.
use super::{Editor, Entry, Launcher, egui};
use crate::desktop::navigation::{Page, Step};
use egui::{Id, Key, Modifiers, Ui};
use silex::productivity::editor::browser::{self, Choice};

#[derive(Default)]
pub(super) struct Picker {
    initial: Option<String>,
    rows: Vec<Choice>,
    query: String,
    cursor: usize,
    checked: Option<usize>,
    focus: bool,
}

impl Picker {
    pub(super) fn load(
        &mut self,
        app: &Launcher,
        original: Option<&Entry>,
        saved: &mut String,
    ) -> Result<(), String> {
        if self.initial.is_none() {
            if !app.demo
                && let Some(item) = original
            {
                *saved = browser::saved(&app.home.join("config"), &item.0)?;
            }
            self.initial = Some(saved.clone());
        }
        Ok(())
    }

    pub(super) fn revision<'a>(&'a self, selected: &'a str) -> Option<(&'a str, &'a str)> {
        self.initial.as_deref().map(|value| (value, selected))
    }

    pub(super) fn changed(&self, selected: &str) -> bool {
        self.initial
            .as_deref()
            .is_some_and(|value| value != selected)
    }

    pub(super) fn button(&self, ui: &mut Ui, id: Id, saved: &str) -> bool {
        let label = if saved.is_empty() {
            "System Default"
        } else {
            saved.rsplit(['/', '\\']).next().unwrap_or_default()
        };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().min(245.), 25.),
            egui::Sense::hover(),
        );
        let response = ui.interact(rect, id, egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Open with {label}"))
        });
        let style = ui.style().interact(&response);
        ui.painter().rect_filled(rect, 5., style.weak_bg_fill);
        ui.painter().with_clip_rect(rect).text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.),
            style.text_color(),
        );
        response.clicked()
    }

    pub(super) fn start(&mut self, app: &Launcher, saved: &str) {
        self.rows = browser::choices(app);
        self.query.clear();
        self.checked = browser::resolve(&self.rows, saved);
        if let Some(i) = self.checked
            && i > 1
        {
            let current = self.rows.remove(i);
            self.rows.insert(1, current);
            self.checked = Some(1);
        }
        self.cursor = self.checked.unwrap_or(0);
        self.focus = true;
    }

    pub(super) fn close(&mut self) {
        self.query.clear();
        self.rows.clear();
        self.checked = None;
    }

    fn filtered(&self) -> Vec<usize> {
        let query = self.query.to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let name = row.name.to_lowercase();
                let initials = name
                    .split_whitespace()
                    .filter_map(|part| part.chars().next())
                    .collect::<String>();
                query
                    .split_whitespace()
                    .all(|term| name.contains(term) || initials == term)
                    .then_some(index)
            })
            .collect()
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, saved: &mut String, hover: bool) -> bool {
        ui.heading("Open with");
        let step = Step::filtered_list(ui.ctx(), !self.query.is_empty());
        let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            self.close();
            return true;
        }
        let id = ui.id().with("quicklink-app-filter");
        if std::mem::take(&mut self.focus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let changed = ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(id)
                    .hint_text("Search applications")
                    .char_limit(256),
            )
            .changed();
        let filtered = self.filtered();
        if changed {
            self.cursor = if self.query.is_empty() {
                self.checked.unwrap_or(0)
            } else {
                0
            }
        }
        if let Some(step) = step {
            self.cursor = Page::fixed(0, filtered.len()).advance(step, self.cursor, filtered.len());
        }
        if filtered.is_empty() {
            ui.weak("No matching apps");
        }
        let mut selected = None;
        for (index, &i) in filtered.iter().enumerate() {
            let row = &self.rows[i];
            let title = if Some(i) == self.checked {
                format!("✓  {}", row.name)
            } else {
                row.name.clone()
            };
            let response = ui.add_sized(
                [ui.available_width(), 30.],
                egui::Button::selectable(index == self.cursor, title),
            );
            if response.hovered() || (hover && index == 3) {
                let fill = ui.visuals().strong_text_color().gamma_multiply(0.08);
                ui.painter().rect_filled(response.rect, 7., fill);
                ui.painter().text(
                    response.rect.right_center() - egui::vec2(10., 0.),
                    egui::Align2::RIGHT_CENTER,
                    "↵",
                    egui::FontId::proportional(14.),
                    ui.visuals().strong_text_color(),
                );
            }
            if index == self.cursor && (changed || step.is_some()) {
                response.scroll_to_me(None);
            }
            if response.clicked() || (enter && index == self.cursor) {
                selected = Some(i);
            }
        }
        if let Some(i) = selected {
            if self.checked != Some(i) {
                saved.clone_from(&self.rows[i].target);
            }
            self.close();
            return true;
        }
        false
    }
}

impl Editor {
    pub(super) fn page_supported(&self) -> bool {
        self.mode == "quicklinks" && (self.demo || cfg!(any(windows, target_os = "macos")))
    }

    pub(super) fn start_page(&mut self, app: &mut Launcher) {
        self.actions = false;
        if !self.page_supported() {
            self.notice = "Active page capture is unavailable. Create a Quicklink manually.".into();
        } else if app.set_mode("save-tab").is_ok() {
            self.save_page = true;
        }
    }

    pub(crate) fn return_from_page(&mut self, app: &mut Launcher) -> bool {
        if !self.save_page || app.mode != "save-tab" || app.set_mode("quicklinks").is_err() {
            return false;
        }
        self.save_page = false;
        self.focus = true;
        match super::list(&app.home.join("config"), "quicklinks", app.demo) {
            Ok(entries) => self.entries = entries,
            Err(error) => self.notice = error,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_browser_is_one_step_from_default_and_search_is_isolated() {
        let app = Launcher::new(Default::default(), true);
        let mut picker = Picker::default();
        picker.start(&app, "Safari");
        assert_eq!(picker.checked, Some(1));
        assert_eq!(picker.rows[1].name, "Safari");
        assert_eq!(picker.rows[0].target, "");
        picker.query = "gc".into();
        let filtered = picker.filtered();
        assert_eq!(filtered.len(), 1);
        assert_eq!(picker.rows[filtered[0]].name, "Google Chrome");
        picker.close();
        assert!(picker.rows.is_empty() && picker.query.is_empty());
    }

    #[test]
    fn page_capture_is_routed_to_explicit_review_and_back_to_original_filter() {
        let mut app = Launcher::new(Default::default(), true);
        app.mode = "quicklinks".into();
        let mut editor = Editor {
            mode: app.mode.clone(),
            demo: true,
            filter: "docs".into(),
            ..Default::default()
        };
        editor.start_page(&mut app);
        assert_eq!(app.mode, "save-tab");
        editor.retain_for(&app, true);
        assert!(editor.return_from_page(&mut app));
        assert_eq!(app.mode, "quicklinks");
        assert_eq!(editor.filter, "docs");
        assert!(!editor.save_page && editor.draft.is_none());
        editor.demo = false;
        assert_eq!(
            editor.page_supported(),
            cfg!(any(windows, target_os = "macos"))
        );
    }
}
