use super::{Action, Key, Panel, egui};

pub(super) const DIGITS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

impl Panel {
    /// Consume copy events before the search field can copy its selection.
    pub(super) fn inspection_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let Some(fields) = &self.inspection else {
            return false;
        };
        let (digit, copy, all) = ctx.input_mut(|i| {
            let digit = DIGITS
                .iter()
                .position(|&k| i.consume_key(egui::Modifiers::COMMAND, k));
            let mut all = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::C);
            let mut copy = i.consume_key(egui::Modifiers::COMMAND, Key::C);
            let shift = i.modifiers.shift;
            i.events.retain(|e| {
                if matches!(e, egui::Event::Copy) {
                    copy = true;
                    all |= shift;
                    false
                } else {
                    true
                }
            });
            (digit, copy, all)
        });
        let mut reveal = false;
        if let Some(index) = digit {
            if index >= fields.len() {
                return false;
            }
            self.field_index = index;
            reveal = true;
        }
        if all {
            let raw = self.query.trim();
            let value = if raw.starts_with(['{', '['])
                || raw.starts_with("unb64 ")
                || raw.starts_with("https://")
                || raw.starts_with("http://")
            {
                self.rows
                    .get(self.selected)
                    .and_then(|row| match &row.action {
                        Action::Copy(text) if row.kind == "convert" => Some(text.clone()),
                        _ => None,
                    })
            } else {
                None
            };
            let text = value.unwrap_or_else(|| {
                fields
                    .iter()
                    .map(|(label, value)| format!("{label}  {value}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            ctx.copy_text(text);
            self.notice = "Copied all fields".into();
        } else if (copy || reveal)
            && let Some((_, value)) = fields.get(self.field_index)
        {
            ctx.copy_text(value.clone());
            self.notice = "Copied".into();
        }
        reveal
    }
}

#[test]
fn copy_shortcuts_target_fields_instead_of_root_results() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.query = r#"["zero","one"]"#.into();
    panel.refresh();
    panel.open_inspection(0);
    let prior = panel.selected;
    let mut press = |key, modifiers| {
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        ctx.run(input, |c| panel.draw(c))
            .platform_output
            .commands
            .into_iter()
            .filter_map(|cmd| {
                if let egui::OutputCommand::CopyText(text) = cmd {
                    Some(text)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let cmd = egui::Modifiers::COMMAND;
    assert_eq!(press(Key::Num2, cmd), ["one"]);
    assert!(press(Key::Num9, cmd).is_empty());
    assert_eq!(press(Key::C, cmd), ["one"]);
    let all = press(Key::C, cmd | egui::Modifiers::SHIFT);
    assert_eq!(all.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&all[0]).unwrap(),
        serde_json::json!(["zero", "one"])
    );
    assert_eq!(panel.selected, prior);
    assert_eq!(panel.field_index, 1);
}
