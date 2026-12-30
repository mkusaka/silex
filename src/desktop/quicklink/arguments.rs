//! Named arguments stay in the form. Validate the saved row again before
//! copying or opening anything, even when the same keyword still exists.
use super::*;
pub(in crate::desktop) use crate::editor::arguments::Prompt;
use silex::productivity::editor;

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
            if !prompt.validate() {
                self.arguments = Some(prompt);
                ctx.request_repaint();
                return true;
            }
            if self.app.demo {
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
    fn tab_entry_binds_query_first_and_preserves_first_frame_typing() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.stage_quicklink(link());
        assert!(panel.quicklink_stage.is_some() && panel.arguments.is_none());
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events: vec![egui::Event::Text("snow & ice".into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            assert!(panel.quicklink_tick(ctx, false, false));
        });
        assert_eq!(panel.quicklink_stage.as_ref().unwrap().input, "snow & ice");
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.quicklink_tick(ctx, true, false));
        });
        assert!(panel.quicklink_stage.is_none());
        let prompt = panel.arguments.as_mut().unwrap();
        assert_eq!(prompt.query, "snow & ice");
        assert_eq!(prompt.values, ["", "main"]);
        prompt.values[0] = "team".into();
        assert!(prompt.ready());
        assert!(panel.arguments_tick(&ctx, false, true));
        let named = Row {
            action: Action::Open(r#"https://example.test/{argument name="Owner"}"#.into()),
            ..link()
        };
        panel.stage_quicklink(named);
        assert!(panel.quicklink_stage.is_none() && panel.arguments.is_some());
    }

    #[test]
    fn prefix_prefills_query_and_required_fields_gate_submit() {
        let mut prompt = Prompt::new(&link(), "REPO ice & snow").unwrap();
        assert_eq!(prompt.query, "ice & snow");
        assert_eq!(prompt.values, ["", "main"]);
        assert!(!prompt.ready());
        prompt.values[0] = "team".into();
        assert!(prompt.ready());
        let mut missing = Prompt::new(&link(), "repo").unwrap();
        missing.values[0] = "team".into();
        assert!(!missing.validate());
        assert_eq!(missing.error, "Enter Search query");
        assert_eq!(missing.selected, 2);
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
