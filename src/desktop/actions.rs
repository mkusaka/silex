//! Result actions are an overlay. Filtering must never reflow the selected row.
#[cfg(all(target_os = "macos", feature = "hotkeys"))]
mod dialog;
#[cfg(all(target_os = "macos", feature = "hotkeys"))]
pub(super) use dialog::Dialog;
mod alias;
mod bindings;
pub(super) use alias::{AliasEditor, row_alias};
pub(super) use bindings::binding_owner;
mod collection;
mod file_keys;
mod picker;
use super::{Action, Color32, Panel, egui, navigation};
pub(super) use picker::Picker;
use silex::native::application::Operation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Activate,
    FollowPrice,
    EditPrice,
    EditItem,
    Alias,
    DeleteAlias,
    Hotkey,
    DeleteHotkey,
    RefreshPrice,
    #[cfg(all(target_os = "macos", feature = "hotkeys"))]
    OpenDialog,
    OpenIn,
    Folder,
    Pin,
    MovePin(bool),
    Unpin,
    Copy,
    Lifecycle(Operation),
    Path,
    Preview,
}
type Line = (&'static str, &'static str, &'static str, Choice);
fn clip_lines(filter: &str, paste: bool) -> Vec<Line> {
    let needle = filter.trim().to_ascii_lowercase();
    let mut rows: Vec<Line> = vec![];
    if paste {
        rows.push(("↗", "Paste", "Enter", Choice::Activate));
    }
    rows.push(("≡", "Copy", "Ctrl  C", Choice::Copy));
    rows.retain(|line| line.1.to_ascii_lowercase().contains(&needle));
    rows
}

fn dictionary_lines(filter: &str) -> Vec<Line> {
    let needle = filter.trim().to_ascii_lowercase();
    [
        ("↗", "Open Dictionary", "Enter", Choice::Activate),
        ("≡", "Copy Answer", "Ctrl  C", Choice::Copy),
    ]
    .into_iter()
    .filter(|line| line.1.to_ascii_lowercase().contains(&needle))
    .collect()
}

fn lines(app: bool, folder: bool, lifecycle: bool, pinned: bool, filter: &str) -> Vec<Line> {
    let mut rows: Vec<Line> = vec![(
        "↗",
        if app || folder { "Open" } else { "Select" },
        "Enter",
        Choice::Activate,
    )];
    if !app && folder && lifecycle {
        rows.push((
            "↗",
            "Open In…",
            if cfg!(target_os = "macos") {
                "Cmd  O"
            } else {
                "Ctrl  O"
            },
            Choice::OpenIn,
        ));
    }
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
        let preview = (
            "◫",
            "Preview",
            if cfg!(target_os = "macos") {
                "Cmd  Y"
            } else {
                "Ctrl  Y"
            },
            Choice::Preview,
        );
        if !lifecycle {
            rows.push(preview);
        }
        let (label, chord) = if cfg!(target_os = "macos") {
            ("Reveal in Finder", "Cmd  Enter")
        } else if cfg!(windows) {
            ("Show in File Explorer", "Ctrl  Enter")
        } else {
            ("Show in Folder", "Ctrl  Enter")
        };
        rows.push(("□", label, chord, Choice::Folder));
        rows.push((
            "≡",
            "Copy Path",
            if cfg!(target_os = "macos") {
                "Cmd Shift C"
            } else {
                "Ctrl Shift C"
            },
            Choice::Path,
        ));
        if lifecycle {
            rows.push(preview);
        }
    }
    rows.push(if pinned {
        ("−", "Unpin Favorite", "Ctrl  P", Choice::Unpin)
    } else {
        ("+", "Pin to Favorites", "Ctrl  P", Choice::Pin)
    });
    rows.push(("≡", "Copy title", "", Choice::Copy));
    let q = filter.trim().to_lowercase();
    rows.retain(|r| {
        r.1.to_lowercase().contains(&q)
            || (r.3 == Choice::Folder && "show in folder".contains(&q))
            || (r.3 == Choice::OpenIn && "open with app application editor choose".contains(&q))
            || (r.3 == Choice::Preview && "quick look".contains(&q))
    });
    rows
}
fn pin_moves(rows: &mut Vec<Line>, at: usize, count: usize, filter: &str) {
    let insertion = rows
        .iter()
        .position(|r| matches!(r.3, Choice::Pin | Choice::Unpin | Choice::Copy))
        .unwrap_or(rows.len());
    let filter = filter.trim().to_lowercase();
    let mac = cfg!(target_os = "macos");
    let mut moves = Vec::new();
    if at > 0 {
        moves.push((
            "↑",
            "Move Up in Favorites",
            if mac {
                "Cmd Shift ↑"
            } else {
                "Ctrl Shift ↑"
            },
            Choice::MovePin(true),
        ));
    }
    if at + 1 < count {
        moves.push((
            "↓",
            "Move Down in Favorites",
            if mac {
                "Cmd Shift ↓"
            } else {
                "Ctrl Shift ↓"
            },
            Choice::MovePin(false),
        ));
    }
    rows.splice(
        insertion..insertion,
        moves
            .into_iter()
            .filter(|r| r.1.to_lowercase().contains(&filter)),
    );
}

fn copy_answer(event: &egui::Event) -> bool {
    match event {
        egui::Event::Copy => true,
        egui::Event::Key {
            key: egui::Key::C,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => {
            modifiers.command
                && !modifiers.shift
                && !modifiers.alt
                && !(modifiers.ctrl && modifiers.mac_cmd)
        }
        _ => false,
    }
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
    if modifiers.command
        && modifiers.shift
        && !modifiers.alt
        && !(modifiers.ctrl && modifiers.mac_cmd)
    {
        return match key {
            Key::H => Some(Choice::Hotkey),
            Key::ArrowUp => Some(Choice::MovePin(true)),
            Key::ArrowDown => Some(Choice::MovePin(false)),
            _ => None,
        };
    }
    if !modifiers.command || modifiers.shift {
        return None;
    }
    Some(match (key, modifiers.alt) {
        (Key::Enter, false) => Choice::Folder,
        (Key::E, false) if !(modifiers.ctrl && modifiers.mac_cmd) => Choice::EditItem,
        (Key::H, false) => Choice::Lifecycle(Operation::Hide),
        (Key::R, false) => Choice::Lifecycle(Operation::Restart),
        (Key::Backspace, false) => Choice::Lifecycle(Operation::Quit),
        (Key::Backspace, true) => Choice::Lifecycle(Operation::ForceQuit),
        _ => return None,
    })
}

fn reveal_notice(demo: bool, target: &str) -> String {
    if demo {
        "Demo · no system changes".into()
    } else if silex::platform::packaged_app(target) {
        "This application has no local path.".into()
    } else {
        silex::platform::reveal(target).err().unwrap_or_default()
    }
}

impl Panel {
    pub(super) fn copy_retained_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if self.actions
            || self.inspection.is_some()
            || self.root_plugins.focused()
            || self.widget_focused()
            || self.app.mode != "root"
            || self
                .rows
                .get(self.selected)
                .is_none_or(|row| row.kind != "clipboard")
        {
            return false;
        }
        if file_keys::selected_text(ctx) {
            return false;
        }
        let copy = ctx.input_mut(|input| {
            if input.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_)
                )
            }) {
                return false;
            }
            let count = input.events.len();
            input.events.retain(|event| !copy_answer(event));
            input.events.len() != count
        });
        if copy {
            let row = self.rows[self.selected].clone();
            self.open_private_hit(ctx, &row, true);
        }
        copy
    }

    pub(super) fn reveal_chord(&mut self, ctx: &egui::Context) -> bool {
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let Action::Open(target) = &row.action else {
            return false;
        };
        if !matches!(row.kind, "app" | "file") {
            return false;
        }
        let mut fresh = false;
        let consumed = ctx.input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|event| {
                if let egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } = event
                    && modifiers.command
                    && !modifiers.alt
                    && !modifiers.shift
                    && !(modifiers.mac_cmd && modifiers.ctrl)
                {
                    fresh |= !repeat;
                    return false;
                }
                true
            });
            i.events.len() != before
        });
        if fresh {
            self.notice = reveal_notice(self.app.demo, target);
        }
        consumed
    }

    pub(super) fn action_menu(
        &mut self,
        ctx: &egui::Context,
        step: Option<navigation::Step>,
        enter: bool,
        was_open: bool,
    ) -> (bool, Option<bool>) {
        if self.actions && !was_open && self.app.mode == "root" {
            self.preferences.load_item_menu(&self.app);
        }
        self.announce_running(ctx);
        let opacity = self.motion.opacity(ctx, self.actions);
        let Some(row) = self.rows.get(self.selected).filter(|_| opacity > 0.) else {
            return (false, None);
        };
        let app = row.kind == "app";
        let packaged =
            matches!(&row.action, Action::Open(path) if app && silex::platform::packaged_app(path));
        let folder =
            !packaged && matches!(row.action, Action::Open(_)) && (app || row.kind == "file");
        let pinned = self.app.profile.pins().contains(&row.key);
        let mut rows = lines(
            app,
            folder,
            !packaged && (self.app.demo || cfg!(any(windows, target_os = "macos"))),
            pinned,
            &self.actions_query,
        );
        #[cfg(all(target_os = "macos", feature = "hotkeys"))]
        if self.actions
            && row.kind == "file"
            && let Action::Open(path) = &row.action
            && self.dialog.ready(path)
            && "copy for open dialog file picker attach upload choose go to folder copy path"
                .contains(&self.actions_query.trim().to_lowercase())
        {
            let at = rows
                .iter()
                .take_while(|line| matches!(line.3, Choice::Activate | Choice::OpenIn))
                .count();
            rows.insert(at, ("≡", "Copy for Open Dialog", "", Choice::OpenDialog));
        }
        if let Some(label) = self.edit_item_label()
            && label
                .to_lowercase()
                .contains(&self.actions_query.trim().to_lowercase())
        {
            let index = usize::from(rows.first().is_some_and(|r| r.3 == Choice::Activate));
            let hint = if cfg!(target_os = "macos") {
                "Cmd  E"
            } else {
                "Ctrl  E"
            };
            rows.insert(index, ("✎", label, hint, Choice::EditItem));
        }
        if !self.favorite_action() {
            rows.retain(|line| !matches!(line.3, Choice::Pin | Choice::Unpin));
        } else if pinned && let Some((index, count)) = self.pin_position() {
            pin_moves(&mut rows, index, count, &self.actions_query);
        }
        if self.app.mode == "root" && !self.query.starts_with("uninstall ") {
            let named = row_alias(&self.app, row).is_some();
            if named
                || (matches!(
                    row.kind,
                    "app" | "command" | "snippet" | "quicklink" | "script" | "plugin" | "extension"
                ) && self.app.can_favorite(row))
            {
                alias::add_lines(&mut rows, named, &self.actions_query);
            }
        }
        if let Some(key) = self.hotkey_owner() {
            bindings::add_lines(
                &mut rows,
                self.preferences.item_chord(key).is_some(),
                &self.actions_query,
            );
        }
        let price = self.price_focused();
        if price {
            rows = vec![
                ("✎", "Change Price Symbol", "", Choice::EditPrice),
                ("⟳", "Refresh Price…", "Ctrl  R", Choice::RefreshPrice),
            ];
            let filter = self.actions_query.trim().to_lowercase();
            rows.retain(|line| line.1.to_lowercase().contains(&filter));
        } else if row.kind == "clipboard" {
            rows = clip_lines(&self.actions_query, crate::clipboard_os::SUPPORTED);
        } else if row.kind == "dictionary" {
            rows = dictionary_lines(&self.actions_query);
        } else if self.app.mode == "root"
            && silex::online::quotes::symbol(&self.query).is_some()
            && "follow price on root".contains(&self.actions_query.trim().to_lowercase())
        {
            rows.push(("+", "Follow Price on Root", "", Choice::FollowPrice));
        }
        let last = rows.len().saturating_sub(1);
        self.menu_index = self.menu_index.min(last);
        if let Some(step) = step {
            self.menu_index = step.apply(self.menu_index, rows.len(), 6);
        }
        let mut selected = None;
        let mut modified_enter = false;
        if self.actions && was_open {
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    if matches!(row.kind, "dictionary" | "clipboard")
                        && self.actions_query.is_empty()
                        && copy_answer(event)
                    {
                        selected.get_or_insert(Choice::Copy);
                        return false;
                    }
                    if let Some(command) = menu_key(event) {
                        let command = if price && command == Choice::Lifecycle(Operation::Restart) {
                            Choice::RefreshPrice
                        } else {
                            command
                        };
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
                // A new Area first measures its contents invisibly. A capture
                // with no remaining ticks needs the paint pass at this time.
                if self.motion.headless && ui.is_sizing_pass() {
                    ctx.request_discard("paint the measured action menu in the capture frame");
                }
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
                                        if step.is_some() {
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
                                if !price
                                    && "uninstall".contains(&self.actions_query.to_lowercase())
                                {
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
                            // Rows were filtered before the editor saw this frame's text.
                            if self.motion.headless {
                                ctx.request_discard("capture the updated action filter");
                            }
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
            Some(Choice::FollowPrice) => self.follow_root_price(),
            Some(Choice::EditPrice) => self.price_action(false),
            Some(Choice::EditItem) => self.edit_item(ctx),
            Some(Choice::Hotkey | Choice::DeleteHotkey) => {
                self.open_root_shortcut(ctx, selected == Some(Choice::DeleteHotkey))
            }
            Some(Choice::Alias | Choice::DeleteAlias) => {
                if let Some(editor) = AliasEditor::new(&self.app, row) {
                    if selected == Some(Choice::DeleteAlias) {
                        self.finish_alias(editor, true);
                    } else {
                        self.alias_editor = Some(editor);
                    }
                    ctx.request_repaint();
                }
            }
            Some(Choice::RefreshPrice) => self.price_action(true),
            Some(Choice::MovePin(up)) => self.step_pin(up),
            Some(Choice::Pin) => return (false, Some(true)),
            Some(Choice::Unpin) => return (false, Some(false)),
            Some(Choice::Lifecycle(op)) if !self.app.demo => self.review_app_action(op),
            #[cfg(all(target_os = "macos", feature = "hotkeys"))]
            Some(Choice::OpenDialog) => {
                if let Action::Open(path) = &row.action {
                    self.dialog.confirm(ctx, path)
                }
            }
            Some(choice @ (Choice::OpenIn | Choice::Preview | Choice::Path)) => {
                self.apply_file_choice(ctx, choice)
            }
            Some(Choice::Copy) if row.kind == "clipboard" => {
                let selected = row.clone();
                self.open_private_hit(ctx, &selected, true);
            }
            Some(Choice::Copy) if row.kind != "dictionary" || !self.app.demo => {
                ctx.copy_text(row.title.clone())
            }
            Some(Choice::Folder) => {
                if let Action::Open(target) = &row.action {
                    self.notice = reveal_notice(self.app.demo, target);
                }
            }
            Some(_) => self.notice = "Demo · no system changes".into(),
            None => {}
        }
        (false, None)
    }
}
#[test]
fn reveal_shortcut_does_not_activate_a_demo_file_or_dispatch_repeats() {
    let mut panel = Panel::new(silex::Launcher::demo_catalog(Default::default(), true));
    panel.rows = vec![silex::Row {
        title: "Fixture".into(),
        kind: "file",
        key: "fixture".into(),
        detail: String::new(),
        action: Action::Open("/fixture/item.txt".into()),
    }];
    panel.selected = 0;
    let ctx = egui::Context::default();
    for (modifiers, repeat, consumed) in [
        (egui::Modifiers::COMMAND, false, true),
        (egui::Modifiers::COMMAND, true, true),
        (egui::Modifiers::NONE, false, false),
    ] {
        panel.notice.clear();
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers,
                }],
                ..Default::default()
            },
            |ctx| {
                assert_eq!(panel.reveal_chord(ctx), consumed);
                assert_eq!(ctx.input(|i| i.key_pressed(egui::Key::Enter)), !consumed);
            },
        );
        assert_eq!(
            panel.notice,
            if consumed && !repeat {
                "Demo · no system changes"
            } else {
                ""
            }
        );
    }
}
#[test]
fn dictionary_answer_actions_do_not_expose_generic_result_commands() {
    let rows = dictionary_lines("");
    assert_eq!(rows.len(), 2);
    assert_eq!(dictionary_lines(" OPEN "), [rows[0]]);
    assert_eq!(dictionary_lines(" Answer "), [rows[1]]);
    assert!(dictionary_lines("title").is_empty());

    let mut panel = Panel::new(silex::Launcher::demo_catalog(Default::default(), true));
    panel.query = "define ephemeral".into();
    panel.refresh();
    assert_eq!(panel.rows[panel.selected].kind, "dictionary");
    panel.actions = true;
    let ctx = egui::Context::default();
    let output = ctx.run(
        egui::RawInput {
            events: vec![egui::Event::Copy],
            ..Default::default()
        },
        |ctx| {
            panel.action_menu(ctx, None, false, true);
        },
    );
    assert!(!panel.actions);
    assert!(output.platform_output.commands.is_empty());
    assert_eq!(panel.app.mode, "root");
}

#[test]
fn lifecycle_choices_require_support() {
    assert_eq!(lines(false, true, true, false, "")[1].3, Choice::OpenIn);
    assert_eq!(
        lines(false, true, true, false, "open with")[0].3,
        Choice::OpenIn
    );
    assert_eq!(
        lines(false, true, true, false, "quick look")[0].3,
        Choice::Preview
    );
    assert!(lines(false, true, false, false, "Open In").is_empty());
    assert!(lines(true, true, true, false, "Open In").is_empty());
    assert_eq!(lines(true, true, true, true, "quit").len(), 2);
    assert!(lines(true, true, false, true, "quit").is_empty());
    assert_eq!(
        lines(true, true, false, false, " FOLDER ")[0].3,
        Choice::Folder
    );
    assert!(lines(false, false, false, false, "folder").is_empty());
}

#[test]
fn focused_price_menu_routes_refresh_without_restarting_a_search_result() {
    let ctx = egui::Context::default();
    let mut app = silex::Launcher::new(Default::default(), true);
    app.options.insert("_widgets".into(), "price:BTC".into());
    app.options.insert("_strip".into(), true.into());
    let mut panel = Panel::new(app);
    panel.refresh();
    assert!(panel.strip_input(&ctx, false, false, false));
    assert!(panel.price_focused());
    panel.actions = true;
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::R,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        panel.action_menu(ctx, None, false, true);
    });
    assert!(!panel.actions);
    assert_eq!(panel.notice, "Demo prices are fixed");
    assert!(panel.price_focused());
    panel.actions = true;
    let _ = ctx.run(Default::default(), |ctx| {
        panel.action_menu(ctx, None, true, true);
    });
    assert_eq!(panel.app.mode, "widgets");
}

#[test]
fn follow_from_a_filtered_root_quote_menu_clears_the_cashtag() {
    let ctx = egui::Context::default();
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    panel.query = "$NVDA".into();
    panel.refresh();
    panel.actions = true;
    panel.actions_query = "follow".into();
    let _ = ctx.run(Default::default(), |ctx| {
        let (picked, pin) = panel.action_menu(ctx, None, true, true);
        assert!(!picked && pin.is_none());
    });
    assert!(!panel.actions);
    assert!(panel.query.is_empty());
    assert!(panel.notice.starts_with("Following NVDA"));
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
            panel.action_menu(ctx, None, false, before);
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

#[test]
fn favorite_moves_precede_unpin_follow_the_filter_and_respect_endpoints() {
    let mut rows = lines(false, false, false, true, "");
    pin_moves(&mut rows, 1, 3, "");
    assert_eq!(rows[1].3, Choice::MovePin(true));
    assert_eq!(rows[2].3, Choice::MovePin(false));
    assert_eq!(rows[3].3, Choice::Unpin);
    for (index, up) in [(0, false), (2, true)] {
        let mut rows = Vec::new();
        pin_moves(&mut rows, index, 3, " FaVoRiTeS ");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].3, Choice::MovePin(up));
    }
    let mut none = Vec::new();
    pin_moves(&mut none, 0, 1, "");
    pin_moves(&mut none, 1, 3, "unpin");
    assert!(none.is_empty());
}

#[test]
fn retained_actions_never_copy_the_shortened_preview_title() {
    let rows = clip_lines("", true);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].3, Choice::Activate);
    assert_eq!(rows[1].3, Choice::Copy);
    assert_eq!(clip_lines(" COPY ", true), [rows[1]]);
    assert_eq!(clip_lines("", false), [rows[1]]);
    assert!(clip_lines("paste", false).is_empty());
}
