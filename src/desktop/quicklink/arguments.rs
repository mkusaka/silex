//! Named arguments stay in the form. Validate the saved row again before
//! copying or opening anything, even when the same keyword still exists.
use super::*;
use silex::productivity::{editor, forms};

pub(in crate::desktop) struct Prompt {
    original: (String, String, String),
    link: bool,
    form: forms::Form,
    values: Vec<String>,
    query: String,
    selected: usize,
    focus: bool,
    error: String,
}

impl Prompt {
    fn new(row: &Row, search: &str) -> Option<Self> {
        let (template, link) = match (row.kind, &row.action) {
            ("snippet", Action::Copy(text)) => (text, false),
            ("quicklink", Action::Open(url)) => (url, true),
            _ => return None,
        };
        let mut form = forms::collect(template);
        if form.fields.is_empty() {
            return None;
        }
        form.query &= link;
        let query = search
            .split_once(' ')
            .filter(|(key, _)| form.query && key.to_lowercase() == row.detail.to_lowercase())
            .map_or("", |(_, s)| s.trim())
            .to_owned();
        let values = form
            .fields
            .iter()
            .map(|f| f.default.clone().unwrap_or_default())
            .collect();
        Some(Self {
            original: (row.detail.clone(), row.title.clone(), template.clone()),
            link,
            form,
            values,
            query,
            selected: 0,
            focus: true,
            error: String::new(),
        })
    }

    fn ready(&self) -> bool {
        (!self.form.query || !self.query.trim().is_empty())
            && self
                .form
                .fields
                .iter()
                .zip(&self.values)
                .all(|(f, v)| !f.required() || !v.trim().is_empty())
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.original.1);
        let offset = usize::from(self.form.query);
        let count = self.values.len() + offset;
        let direction = ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::SHIFT, Key::Tab) {
                count - 1
            } else if i.consume_key(egui::Modifiers::NONE, Key::Tab) {
                1
            } else {
                0
            }
        });
        if direction != 0 {
            self.selected = (self.selected + direction) % count;
            self.focus = true;
        }
        for index in 0..count {
            let (name, required, value) = if self.form.query && index == 0 {
                ("Query", true, &mut self.query)
            } else {
                let i = index - offset;
                let field = &self.form.fields[i];
                (field.name.as_str(), field.required(), &mut self.values[i])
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
        }
    }
}

impl Panel {
    pub(in crate::desktop) fn begin_arguments(&mut self, row: &Row) -> bool {
        let Some(form) = Prompt::new(row, &self.query) else {
            return false;
        };
        self.arguments = Some(form);
        self.actions = false;
        true
    }

    pub(in crate::desktop) fn arguments_tick(
        &mut self,
        ctx: &egui::Context,
        enter: bool,
        escape: bool,
    ) -> bool {
        let Some(mut prompt) = self.arguments.take() else {
            return false;
        };
        if self.app.mode != "root" {
            return false;
        }
        if escape {
            ctx.request_repaint();
            return true;
        }
        let mut cancel = false;
        let mut copy = false;
        let mut submit = enter;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.studio.color())
                    .corner_radius(18)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                prompt.draw(ui);
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    let ready = prompt.ready();
                    copy = ui
                        .add_enabled(
                            ready,
                            egui::Button::new(if prompt.link {
                                "Copy URL"
                            } else {
                                "Copy snippet"
                            }),
                        )
                        .clicked();
                    if prompt.link {
                        submit |= ui.add_enabled(ready, egui::Button::new("Open")).clicked();
                    }
                });
            });
        if cancel {
            ctx.request_repaint();
            return true;
        }
        if submit || copy {
            if !prompt.ready() {
                prompt.error = "Fill in all required fields.".into();
            } else if self.app.demo {
                self.notice = "Demo · template action disabled".into();
                return true;
            } else {
                let mode = if prompt.link {
                    "quicklinks"
                } else {
                    "snippets"
                };
                match editor::resolve_form(
                    &self.app.home.join("config"),
                    mode,
                    &prompt.original,
                    &prompt.query,
                    &prompt.values,
                ) {
                    Ok(value) => {
                        if prompt.link && !copy {
                            self.activate_row(
                                ctx,
                                Row {
                                    kind: "quicklink",
                                    key: String::new(),
                                    title: prompt.original.1,
                                    detail: prompt.original.0,
                                    action: Action::Open(value),
                                },
                            );
                        } else {
                            ctx.copy_text(value);
                            self.notice = "Copied".into();
                        }
                        return true;
                    }
                    Err(e) => prompt.error = e,
                }
            }
        }
        self.arguments = Some(prompt);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> Row {
        Row { kind:"quicklink", key:"quicklink:repo".into(), title:"Repository".into(), detail:"repo".into(), action:Action::Open(r#"https://example.test/{argument name="Owner"}/{argument name="Branch" default="main"}?q={query}"#.into()) }
    }

    #[test]
    fn prefix_prefills_query_and_required_fields_gate_submit() {
        let mut prompt = Prompt::new(&link(), "REPO ice & snow").unwrap();
        assert_eq!(prompt.query, "ice & snow");
        assert_eq!(prompt.values, ["", "main"]);
        assert!(!prompt.ready());
        prompt.values[0] = "team".into();
        assert!(prompt.ready());
        prompt.query.clear();
        assert!(!prompt.ready());
        let snippet = Row {
            kind: "snippet",
            action: Action::Copy(r#"Hi {argument name="Name"}"#.into()),
            ..link()
        };
        let mut snippet = Prompt::new(&snippet, "").unwrap();
        assert!(!snippet.link && !snippet.ready());
        snippet.values[0] = "Sam".into();
        assert!(snippet.ready());
    }

    #[test]
    fn tab_cycles_fields_and_escape_discards_the_form_offline() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        assert!(panel.begin_arguments(&link()));
        let ctx = egui::Context::default();
        for (modifiers, expected) in [
            (egui::Modifiers::SHIFT, 2),
            (egui::Modifiers::NONE, 0),
            (egui::Modifiers::NONE, 1),
        ] {
            let input = egui::RawInput {
                modifiers,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key: Key::Tab,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                    .into(),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| panel.draw(ctx));
            assert!(out.platform_output.commands.is_empty());
            assert_eq!(panel.arguments.as_ref().unwrap().selected, expected);
        }
        assert!(panel.arguments_tick(&ctx, false, true));
        assert!(panel.arguments.is_none());
    }
}
