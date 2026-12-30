//! Result actions are an overlay. Filtering must never reflow the selected row.
use super::{Action, Color32, Panel, egui};
use silex::native::application::Operation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Activate,
    Folder,
    Pin,
    Unpin,
    Copy,
    Lifecycle(Operation),
    Path,
    Preview,
}
type Line = (&'static str, &'static str, &'static str, Choice);
fn lines(app: bool, folder: bool, lifecycle: bool, pinned: bool, filter: &str) -> Vec<Line> {
    let mut rows: Vec<Line> = vec![(
        "↗",
        if app || folder { "Open" } else { "Select" },
        "Enter",
        Choice::Activate,
    )];
    if app && lifecycle {
        rows.extend([
            ("−", "Hide", "Ctrl  H", Choice::Lifecycle(Operation::Hide)),
            (
                "⟳",
                "Restart",
                "Ctrl  R",
                Choice::Lifecycle(Operation::Restart),
            ),
            ("×", "Quit", "Ctrl  ⌫", Choice::Lifecycle(Operation::Quit)),
            (
                "×",
                "Force Quit",
                "Alt  Ctrl  ⌫",
                Choice::Lifecycle(Operation::ForceQuit),
            ),
        ]);
    }
    if folder {
        if !lifecycle {
            rows.push(("◫", "Preview", "", Choice::Preview));
        }
        rows.push(("□", "Show in Folder", "Ctrl  Enter", Choice::Folder));
    }
    if folder {
        rows.push(("≡", "Copy Path", "", Choice::Path));
        if lifecycle {
            rows.push(("◫", "Preview", "", Choice::Preview));
        }
    }
    if pinned {
        rows.push(("−", "Unpin", "", Choice::Unpin));
    }
    rows.extend([
        ("+", "Pin first", "", Choice::Pin),
        ("≡", "Copy title", "", Choice::Copy),
    ]);
    let q = filter.trim().to_lowercase();
    rows.retain(|r| r.1.to_lowercase().contains(&q));
    rows
}
fn menu_key(event: &egui::Event) -> Option<Choice> {
    use egui::Key;
    let egui::Event::Key {
        key,
        modifiers,
        pressed: true,
        repeat: false,
        ..
    } = event
    else {
        return None;
    };
    if !modifiers.command || modifiers.shift {
        return None;
    }
    Some(match (key, modifiers.alt) {
        (Key::Enter, false) => Choice::Folder,
        (Key::H, false) => Choice::Lifecycle(Operation::Hide),
        (Key::R, false) => Choice::Lifecycle(Operation::Restart),
        (Key::Backspace, false) => Choice::Lifecycle(Operation::Quit),
        (Key::Backspace, true) => Choice::Lifecycle(Operation::ForceQuit),
        _ => return None,
    })
}

impl Panel {
    pub(super) fn action_menu(
        &mut self,
        ctx: &egui::Context,
        up: bool,
        down: bool,
        enter: bool,
        was_open: bool,
    ) -> (bool, Option<bool>) {
        let opacity = self.motion.opacity(ctx, self.actions);
        let Some(row) = self.rows.get(self.selected).filter(|_| opacity > 0.) else {
            return (false, None);
        };
        let app = row.kind == "app";
        let folder = matches!(row.action, Action::Open(_)) && (app || row.kind == "file");
        let pinned = self.app.profile.pins().contains(&row.key);
        let rows = lines(
            app,
            folder,
            self.app.demo || cfg!(any(windows, target_os = "macos")),
            pinned,
            &self.actions_query,
        );
        let last = rows.len().saturating_sub(1);
        self.menu_index = self.menu_index.min(last);
        if up {
            self.menu_index = self.menu_index.saturating_sub(1);
        }
        if down {
            self.menu_index = (self.menu_index + 1).min(last);
        }
        let mut selected = None;
        let mut modified_enter = false;
        if self.actions && was_open {
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    if let Some(command) = menu_key(event) {
                        modified_enter |= command == Choice::Folder;
                        if selected.is_none() && rows.iter().any(|line| line.3 == command) {
                            selected = Some(command);
                            return false;
                        }
                    }
                    true
                });
            });
        }
        let area = egui::Area::new("result-actions".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10., -10.))
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(opacity);
                if !self.actions {
                    ui.disable();
                }
                egui::Frame::new()
                    .inner_margin(6)
                    .fill(Color32::from_gray(43))
                    .stroke(egui::Stroke::new(1_f32, Color32::from_gray(59)))
                    .corner_radius(10)
                    .show(ui, |ui| {
                        ui.set_width(274.);
                        ui.spacing_mut().item_spacing.y = 0.;
                        egui::ScrollArea::vertical()
                            .max_height(188.)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (i, (icon, label, hint, choice)) in rows.iter().enumerate() {
                                    if i == 1 && self.actions_query.is_empty() {
                                        ui.add_space(8.);
                                    }
                                    let (rect, r) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 30.),
                                        egui::Sense::click(),
                                    );
                                    if r.hovered()
                                        && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO)
                                    {
                                        self.menu_index = i;
                                    }
                                    let active = i == self.menu_index;
                                    let painter = ui.painter();
                                    if active {
                                        painter.rect_filled(rect, 6., Color32::from_gray(72));
                                        if up || down {
                                            r.scroll_to_me(None);
                                        }
                                    }
                                    let color = if label.contains("Quit") {
                                        Color32::from_rgb(255, 140, 105)
                                    } else {
                                        Color32::from_gray(228)
                                    };
                                    for (x, text) in [(10., icon), (30., label)] {
                                        painter.text(
                                            rect.left_center() + egui::vec2(x, 0.),
                                            egui::Align2::LEFT_CENTER,
                                            text,
                                            egui::FontId::proportional(13.),
                                            color,
                                        );
                                    }
                                    let mut right = rect.right_center() - egui::vec2(9., 0.);
                                    for key in hint.split_whitespace().rev() {
                                        let key = match key {
                                            "Ctrl" if cfg!(target_os = "macos") => "Cmd",
                                            "Alt" if cfg!(target_os = "macos") => "Opt",
                                            _ => key,
                                        };
                                        let width = match key {
                                            "Ctrl" | "Cmd" => 28.,
                                            "Alt" | "Opt" => 24.,
                                            _ => 18.,
                                        };
                                        let chip = egui::Rect::from_center_size(
                                            right - egui::vec2(width / 2., 0.),
                                            egui::vec2(width, 18.),
                                        );
                                        painter.rect_filled(
                                            chip,
                                            4.,
                                            Color32::from_white_alpha(31),
                                        );
                                        super::results::key_symbol(
                                            painter,
                                            chip,
                                            key,
                                            Color32::from_gray(211),
                                        );
                                        right.x -= width + 3.;
                                    }
                                    if r.clicked()
                                        || (active
                                            && enter
                                            && !modified_enter
                                            && selected.is_none())
                                    {
                                        selected = Some(*choice);
                                    }
                                }
                                if "uninstall".contains(&self.actions_query.to_lowercase()) {
                                    self.native.uninstall_action(ui, row, self.app.demo);
                                }
                                if rows.is_empty() {
                                    ui.weak("No matching actions");
                                }
                            });
                        ui.add_space(3.);
                        ui.separator();
                        ui.add_space(6.);
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut self.actions_query)
                                .frame(false)
                                .font(egui::FontId::proportional(13.))
                                .hint_text("Filter actions...")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(0.);
                        if self.actions {
                            input.request_focus();
                        }
                        if input.changed() {
                            self.menu_index = 0;
                            selected = None;
                        }
                    });
            });
        if !self.actions {
            return (false, None);
        }
        if (was_open && area.response.clicked_elsewhere()) || selected.is_some() {
            self.actions = false;
        }
        match selected {
            Some(Choice::Activate) => return (true, None),
            Some(Choice::Pin) => return (false, Some(true)),
            Some(Choice::Unpin) => return (false, Some(false)),
            Some(Choice::Lifecycle(op)) if !self.app.demo => self.review_app_action(op),
            Some(Choice::Preview) => {
                if let Action::Open(path) = &row.action {
                    self.inspection = Some(vec![
                        ("Name".into(), row.title.clone()),
                        ("Path".into(), path.clone()),
                    ]);
                }
            }
            Some(Choice::Path) => {
                if let Action::Open(path) = &row.action {
                    ctx.copy_text(path.clone());
                }
            }
            Some(Choice::Copy) => ctx.copy_text(row.title.clone()),
            Some(Choice::Folder) if !self.app.demo => {
                if let Action::Open(target) = &row.action
                    && let Some(dir) = std::path::Path::new(target)
                        .parent()
                        .and_then(|p| p.to_str())
                {
                    self.notice = silex::platform::open(dir).err().unwrap_or_default();
                }
            }
            Some(_) => self.notice = "Demo · no system changes".into(),
            None => {}
        }
        (false, None)
    }
}
#[test]
fn lifecycle_choices_require_support() {
    assert_eq!(lines(true, true, true, true, "quit").len(), 2);
    assert!(lines(true, true, false, true, "quit").is_empty());
    assert_eq!(
        lines(true, true, false, false, " FOLDER ")[0].3,
        Choice::Folder
    );
    assert!(lines(false, false, false, false, "folder").is_empty());
}

#[test]
fn opening_click_does_not_dismiss_the_overlay() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.refresh();
    assert!(!panel.rows.is_empty());
    let pos = egui::pos2(40., 40.);
    let mut frame = |pressed, open| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        };
        let before = panel.actions;
        panel.actions |= open;
        let _ = ctx.run(input, |ctx| {
            panel.action_menu(ctx, false, false, false, before);
        });
        panel.actions
    };
    assert!(!frame(true, false));
    assert!(frame(false, true));
    assert!(frame(true, false));
    assert!(!frame(false, false));
}

#[test]
fn lifecycle_shortcuts_require_a_fresh_command_chord() {
    use egui::{Event, Key, Modifiers};
    let press = |key, modifiers, repeat| {
        menu_key(&Event::Key {
            key,
            physical_key: None,
            pressed: true,
            modifiers,
            repeat,
        })
    };
    for (key, op) in [
        (Key::H, Operation::Hide),
        (Key::R, Operation::Restart),
        (Key::Backspace, Operation::Quit),
    ] {
        assert_eq!(
            press(key, Modifiers::COMMAND, false),
            Some(Choice::Lifecycle(op))
        );
        assert_eq!(press(key, Modifiers::COMMAND, true), None);
        assert_eq!(press(key, Modifiers::NONE, false), None);
    }
    assert_eq!(
        press(Key::Backspace, Modifiers::COMMAND | Modifiers::ALT, false),
        Some(Choice::Lifecycle(Operation::ForceQuit))
    );
    assert_eq!(
        press(Key::Enter, Modifiers::COMMAND, false),
        Some(Choice::Folder)
    );
}
