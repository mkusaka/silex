//! Resolve catalog identities before opening an editor. Search results can
//! contain a rendered URL that must never become the saved URL template.
use super::{Choice, Panel, egui, menu_key};

impl Panel {
    pub(super) fn edit_item_label(&self) -> Option<&'static str> {
        if self.app.mode != "root"
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.widget_focused()
        {
            return None;
        }
        match self.rows.get(self.selected)?.kind {
            "snippet" => Some("Edit Snippet"),
            "quicklink" => Some("Edit Quicklink"),
            _ => None,
        }
    }

    pub(super) fn edit_item(&mut self, ctx: &egui::Context) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let fallback = row.key.strip_prefix("ql:");
        let source = self
            .app
            .preference_rows()
            .iter()
            .find(|source| {
                source.kind == row.kind
                    && (if let Some(keyword) = fallback {
                        source.detail.eq_ignore_ascii_case(keyword)
                    } else {
                        source.key == row.key
                            && source.title == row.title
                            && (source.kind != "snippet"
                                || matches!((&row.action,&source.action),
                    (silex::Action::Copy(a),silex::Action::Copy(b)) if a==b))
                    })
            })
            .cloned();
        let Some(source) = source else {
            self.notice = "No editable item selected".into();
            return;
        };
        match self.editor.edit_result(&mut self.app, &source) {
            Ok(()) => {
                self.query.clear();
                self.notice.clear();
                self.refresh();
            }
            Err(e) => self.notice = e,
        }
        ctx.request_repaint();
    }

    pub(in crate::desktop) fn collection_key(&mut self, ctx: &egui::Context) -> bool {
        if self.editor.finished_root_edit() {
            self.editor = Default::default();
            let _ = self.app.set_mode("root");
            self.refresh();
            ctx.request_repaint();
            return true;
        }
        if self.actions
            || self.edit_item_label().is_none()
            || ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return false;
        }
        let edit = ctx.input_mut(|i| {
            let Some(index) = i
                .events
                .iter()
                .position(|e| menu_key(e) == Some(Choice::EditItem))
            else {
                return false;
            };
            i.events.remove(index);
            true
        });
        if edit {
            self.edit_item(ctx);
        }
        edit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_e_opens_a_template_and_escape_returns_to_root() {
        let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
        panel.query = "gh snow".into();
        panel.refresh();
        panel.selected = panel
            .rows
            .iter()
            .position(|row| row.kind == "quicklink" && row.detail == "gh")
            .unwrap();
        assert!(
            matches!(&panel.rows[panel.selected].action,silex::Action::Open(url) if url.ends_with("snow"))
        );
        let ctx = egui::Context::default();
        for (key, mode) in [(egui::Key::E, "quicklinks"), (egui::Key::Escape, "root")] {
            let modifiers = if key == egui::Key::E {
                egui::Modifiers::COMMAND
            } else {
                egui::Modifiers::NONE
            };
            let input = egui::RawInput {
                modifiers,
                events: [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        pressed,
                        modifiers,
                        physical_key: None,
                        repeat: false,
                    })
                    .into(),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| panel.draw(ctx));
            assert_eq!(panel.app.mode, mode);
            assert!(output.platform_output.commands.is_empty());
        }
    }
}
