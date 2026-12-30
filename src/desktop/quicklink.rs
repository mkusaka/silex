//! An argument staged by Tab is local until an explicit submit.
//! Retain the original quicklink template, never a previously expanded URL.
mod arguments;
use super::{Action, Key, Panel, RichText, Row, egui, results};
pub(super) use arguments::Prompt;

pub(super) struct Stage {
    template: Row,
    input: String,
    named: bool,
}

impl Stage {
    fn argument(&self) -> Option<&str> {
        let text = self.input.trim();
        (!text.is_empty() && text.len() <= 4096 && !text.chars().any(char::is_control))
            .then_some(text)
    }

    fn resolve(&self) -> Option<Row> {
        let argument = self.argument()?;
        let Action::Open(template) = &self.template.action else {
            return None;
        };
        if self.named {
            return None;
        }
        let url = silex::productivity::resolve(template, argument)?;
        Some(Row {
            action: Action::Open(url),
            ..self.template.clone()
        })
    }
}

impl Panel {
    pub(super) fn quicklink_target(&self) -> Option<&Row> {
        if self.app.mode != "root"
            || self.actions
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.query.starts_with('?')
        {
            return None;
        }
        let keyword = self.query.trim();
        let selected = self.rows.get(self.selected);
        let exact = !keyword.is_empty() && !keyword.chars().any(char::is_whitespace);
        let by_selection = selected.is_some_and(|r| r.kind == "quicklink")
            && silex::services::dictionary::tab_keyword(keyword).is_none();
        if !exact && !by_selection {
            return None;
        }
        let matches = |r: &&Row| {
            r.kind == "quicklink"
                && matches!(&r.action, Action::Open(url) if url.contains("{query}") || !silex::productivity::forms::collect(url).fields.is_empty())
                && !self.app.profile.hidden().contains(&r.key)
        };
        let mut templates = self.app.preference_rows().iter().filter(matches);
        if exact {
            let key = keyword.to_lowercase();
            if let Some(row) = templates.clone().find(|r| r.detail.to_lowercase() == key) {
                return Some(row);
            }
        }
        let row = selected.filter(|_| by_selection)?;
        // Already-expanded queries use the ordinary Enter action.
        if keyword
            .split_once(' ')
            .is_some_and(|(first, _)| first.eq_ignore_ascii_case(&row.detail))
        {
            return None;
        }
        templates.find(|r| r.key == row.key)
    }

    pub(super) fn stage_quicklink(&mut self, template: Row) {
        let (query, named) = match &template.action {
            Action::Open(url) => {
                let form = silex::productivity::forms::collect(url);
                (form.query, !form.fields.is_empty())
            }
            _ => return,
        };
        if !query && self.begin_arguments(&template) {
            return;
        }
        self.query.clear();
        self.notice.clear();
        self.refresh();
        self.quicklink_stage = Some(Stage {
            template,
            named,
            input: String::new(),
        });
    }

    pub(super) fn quicklink_tick(
        &mut self,
        ctx: &egui::Context,
        enter: bool,
        escape: bool,
    ) -> bool {
        let Some(mut stage) = self.quicklink_stage.take() else {
            return false;
        };
        if self.app.mode != "root" {
            return false;
        }
        if escape {
            ctx.request_repaint();
            return true;
        }
        let tab = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab));
        let mut cancel = false;
        let mut submit = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.studio.color())
                    .corner_radius(18)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    cancel = ui.button("‹").on_hover_text("Back").clicked();
                    ui.label(RichText::new(&stage.template.title).strong());
                    let id = ui.id().with("quicklink-query");
                    ui.memory_mut(|m| m.request_focus(id));
                    ui.add(
                        egui::TextEdit::singleline(&mut stage.input)
                            .id(id)
                            .hint_text("Search…")
                            .font(egui::FontId::proportional(19.))
                            .desired_width(f32::INFINITY)
                            .char_limit(4096)
                            .frame(false),
                    );
                });
                ui.separator();
                ui.add_space(10.);
                if stage.argument().is_some() && (stage.named || stage.resolve().is_some()) {
                    submit = ui
                        .selectable_label(
                            true,
                            format!(
                                "Search {} for “{}”",
                                stage.template.title,
                                stage.input.trim()
                            ),
                        )
                        .clicked();
                } else {
                    ui.weak("Enter a search term, or press Tab to go back.");
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
                    ui.horizontal(|ui| {
                        cancel |= results::shortcut(ui, "Back", &["Esc"]).clicked();
                        if !stage.input.trim().is_empty() {
                            submit |= results::shortcut(ui, "Search", &["Enter"]).clicked();
                        }
                    });
                });
            });
        if cancel || tab && stage.input.trim().is_empty() {
            ctx.request_repaint();
            return true;
        }
        if tab
            && !self.app.profile.hidden().contains("command:ai")
            && let Some(prompt) = stage.input.strip_prefix('?')
        {
            self.open_ask_draft(ctx, prompt);
        } else if (enter || submit || tab)
            && stage.named
            && let Some(query) = stage.argument()
            && let Some(prompt) = Prompt::new(
                &stage.template,
                &format!("{} {query}", stage.template.detail),
            )
        {
            self.arguments = Some(prompt);
            ctx.request_repaint();
        } else if (enter || submit || tab)
            && let Some(row) = stage.resolve()
        {
            self.activate_row(ctx, row);
        } else {
            self.quicklink_stage = Some(stage);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_resolves_original_template_once_and_never_dispatches_in_demo() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.query = "GH".into();
        panel.refresh();
        let row = panel.quicklink_target().unwrap().clone();
        assert_eq!(row.detail, "gh");
        panel.stage_quicklink(row);
        assert!(panel.query.is_empty());
        let stage = panel.quicklink_stage.as_mut().unwrap();
        assert!(stage.resolve().is_none());
        stage.input = "a b&c".into();
        let Action::Open(url) = stage.resolve().unwrap().action else {
            panic!()
        };
        assert_eq!(url, "https://github.com/search?q=a%20b%26c");
        stage.input = "new".into();
        let Action::Open(url) = stage.resolve().unwrap().action else {
            panic!()
        };
        assert_eq!(url, "https://github.com/search?q=new");
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.quicklink_tick(ctx, true, false));
        });
        assert!(panel.quicklink_stage.is_none());
        assert!(panel.notice.contains("Demo"));
    }

    #[test]
    fn tab_stages_a_keyword_and_empty_tab_or_escape_exits_without_dispatch() {
        for exit in [Key::Escape, Key::Tab] {
            let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
            let ctx = egui::Context::default();
            panel.query = "gh".into();
            panel.refresh();
            for (index, key) in [Key::Tab, exit].into_iter().enumerate() {
                let input = egui::RawInput {
                    events: [true, false]
                        .map(|pressed| egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Default::default(),
                        })
                        .into(),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| panel.draw(ctx));
                assert_eq!(panel.quicklink_stage.is_some(), index == 0);
                assert!(panel.query.is_empty());
            }
            assert!(panel.quicklink_stage.is_none() && panel.query.is_empty());
            assert!(panel.notice.is_empty());
        }
    }
}
