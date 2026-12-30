//! Shared named-field prompt. Neither editing nor preview reads the clipboard,
//! opens a URL or updates usage. Submission rechecks the source separately.
use super::{Entry, egui, productivity::forms};
use egui::Key;
use silex::{Action, Row};

pub(crate) struct Prompt {
    pub(crate) original: Entry,
    pub(crate) link: bool,
    form: forms::Form,
    pub(crate) values: Vec<String>,
    pub(crate) query: String,
    pub(crate) selected: usize,
    focus: bool,
    pub(crate) error: String,
}

impl Prompt {
    pub(crate) fn new(row: &Row, search: &str) -> Option<Self> {
        let (template, link) = match (row.kind, &row.action) {
            ("snippet", Action::Copy(text)) => (text, false),
            ("quicklink", Action::Open(url)) => (url, true),
            _ => return None,
        };
        let query = search
            .split_once(' ')
            .filter(|(key, _)| key.to_lowercase() == row.detail.to_lowercase())
            .map_or("", |(_, s)| s.trim());
        Self::from_entry(
            (row.detail.clone(), row.title.clone(), template.clone()),
            link,
            query,
            false,
        )
    }

    pub(super) fn from_entry(
        original: Entry,
        link: bool,
        query: &str,
        allow_query_only: bool,
    ) -> Option<Self> {
        let mut form = forms::collect(&original.2);
        form.query &= link;
        if form.fields.is_empty() && !(allow_query_only && form.query) {
            return None;
        }
        let query = if form.query {
            query.trim().to_owned()
        } else {
            String::new()
        };
        // A prefix argument has already supplied the query. Only ask for missing fields.
        form.query &= query.is_empty();
        let values = form
            .fields
            .iter()
            .map(|f| f.default.clone().unwrap_or_default())
            .collect();
        Some(Self {
            original,
            link,
            form,
            values,
            query,
            selected: 0,
            focus: true,
            error: String::new(),
        })
    }

    fn missing(&self) -> Option<(usize, &str)> {
        self.form
            .fields
            .iter()
            .zip(&self.values)
            .enumerate()
            .find(|(_, (f, v))| f.required() && v.trim().is_empty())
            .map(|(i, (field, _))| (i, field.name.as_str()))
            .or_else(|| {
                (self.form.query && self.query.trim().is_empty())
                    .then_some((self.values.len(), "Search query"))
            })
    }

    pub(crate) fn ready(&self) -> bool {
        self.missing().is_none()
    }

    pub(crate) fn validate(&mut self) -> bool {
        if let Some((index, name)) = self.missing() {
            self.error = format!("Enter {name}");
            self.selected = index;
            self.focus = true;
            false
        } else {
            true
        }
    }

    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.original.1);
        let count = self.values.len() + usize::from(self.form.query);
        let direction = ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::SHIFT, Key::Tab) {
                count.saturating_sub(1)
            } else if i.consume_key(egui::Modifiers::NONE, Key::Tab) {
                1
            } else {
                0
            }
        });
        if direction != 0 && count > 0 {
            self.selected = (self.selected + direction) % count;
            self.focus = true;
        }
        for index in 0..count {
            let (name, required, value) = if let Some(field) = self.form.fields.get(index) {
                (
                    field.name.as_str(),
                    field.required(),
                    &mut self.values[index],
                )
            } else {
                ("Search query", true, &mut self.query)
            };
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.label(name);
                if !required {
                    ui.weak("Optional");
                }
            });
            let id = ui.id().with(("template-field", index));
            if self.focus && self.selected == index {
                ui.memory_mut(|m| m.request_focus(id));
                self.focus = false;
            }
            let edit = ui.add(
                egui::TextEdit::singleline(value)
                    .id(id)
                    .char_limit(4096)
                    .desired_width(f32::INFINITY),
            );
            if edit.clicked() {
                self.selected = index;
            }
            if edit.changed() {
                self.error.clear();
            }
        }
        if self.form.overflow {
            ui.weak("Only the first three named fields are filled. Later fields stay literal.");
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
        } else if self.ready()
            && let Ok(preview) = forms::render(
                &self.original.2,
                self.link.then_some(&self.query),
                &self.values,
            )
        {
            ui.add(egui::Label::new(egui::RichText::new(preview).weak()).truncate());
        }
    }
}
