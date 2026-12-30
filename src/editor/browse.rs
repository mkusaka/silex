//! A searchable collection with a live preview and explicit activation.
use super::*;
use crate::desktop::navigation::{Page, Step};
use egui::{Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Sense, Stroke, vec2};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    New,
    Refresh,
    SavePage,
    Edit,
    Copy,
    Activate,
    Menu,
}

fn symbol(p: &Painter, at: Pos2, scale: f32, icon: &str, ink: Color32) {
    let stroke = Stroke::new(1.1 * scale, ink);
    let xy = |x, y| at + vec2(x, y) * scale;
    let line = |x, y, dx, dy| {
        p.line_segment([xy(x, y), xy(dx, dy)], stroke);
    };
    match icon {
        "link" => {
            p.circle_stroke(at, 5.3 * scale, stroke);
            line(-5., 0., 5., 0.);
            for sign in [-1., 1.] {
                p.line(vec![xy(0., -5.), xy(sign * 2.3, 0.), xy(0., 5.)], stroke);
            }
        }
        "return" => {
            line(4., -4., 4., 1.);
            line(4., 1., -5., 1.);
            line(-5., 1., -2., -2.);
            line(-5., 1., -2., 4.);
        }
        ";bug" => {
            p.circle_stroke(at, 3.5 * scale, stroke);
            for sign in [-1., 1.] {
                line(0., -3., sign * 2., -5.);
                line(3. * sign, 0., 5. * sign, 0.);
                line(2. * sign, 2., 4. * sign, 4.);
            }
            line(0., -1., 0., 3.);
        }
        ";date" => {
            p.rect_stroke(
                Rect::from_center_size(at, vec2(10., 9.) * scale),
                2,
                stroke,
                egui::StrokeKind::Middle,
            );
            line(-5., -1.5, 5., -1.5);
            for x in [-2., 2.] {
                line(x, -6., x, -3.5);
            }
        }
        ";standup" => {
            p.circle_stroke(xy(0., -2.), 2.3 * scale, stroke);
            p.line(
                vec![xy(-4., 4.), xy(-2., 1.), xy(2., 1.), xy(4., 4.)],
                stroke,
            );
        }
        ";sig" => {
            p.line(
                vec![
                    xy(-5., 3.),
                    xy(-1., -3.),
                    xy(0., 2.),
                    xy(2., 0.),
                    xy(3., 2.),
                    xy(5., 2.),
                ],
                stroke,
            );
        }
        ";due" => {
            line(-3., 0., -1., 2.);
            line(-1., 2., 4., -3.);
        }
        _ => {
            p.rect_stroke(
                Rect::from_center_size(at, vec2(8., 10.) * scale),
                1,
                stroke,
                egui::StrokeKind::Middle,
            );
            for y in [-2., 0., 2.] {
                line(-2., y, 2., y);
            }
        }
    }
}

fn token_list(body: &str) -> String {
    let mut tags = Vec::new();
    for tag in body
        .split('{')
        .skip(1)
        .filter_map(|t| t.split_once('}').map(|(k, _)| k))
    {
        if tag.len() <= 80 && !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
            if tags.len() == 6 {
                break;
            }
        }
    }
    if tags.is_empty() {
        "—".into()
    } else {
        format!("{{{}}}", tags.join("} {"))
    }
}

const ROWS: usize = 10;

impl Editor {
    fn reveal(&mut self) {
        self.first = self
            .first
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(ROWS));
    }

    pub(super) fn reveal_saved(&mut self, entry: &Entry) {
        if let Some(index) = self.entries.iter().position(|item| {
            if entry.0.is_empty() {
                item == entry
            } else {
                item.0.to_lowercase() == entry.0.trim().to_lowercase()
            }
        }) {
            self.selected = index;
            self.reveal();
        }
    }

    fn advance(&mut self, step: Step, count: usize) {
        self.selected = Page::fixed(self.first, ROWS).advance(step, self.selected, count);
        self.reveal();
    }

    fn perform(
        &mut self,
        action: Action,
        item: Option<Entry>,
        app: &Launcher,
        ctx: &egui::Context,
    ) {
        if action == Action::Menu {
            self.actions = !self.actions;
            self.menu_index = 0;
            self.focus = true;
            return;
        }
        self.actions = false;
        if action == Action::Refresh {
            self.load(app);
            return;
        }
        if action == Action::New {
            self.begin(None);
            return;
        }
        let Some(item) = item else { return };
        if action == Action::Edit {
            self.begin(Some(item));
            return;
        }
        let link = self.mode == "quicklinks";
        if let Some(prompt) = arguments::Prompt::from_entry(item.clone(), link, "", true) {
            self.prompt = Some((prompt, action == Action::Copy));
            self.notice.clear();
            return;
        }
        if self.demo {
            self.notice = "Demo · read only".into();
            return;
        }
        let needs_input = ["{query}", "{argument", "{selection", "{clipboard"]
            .iter()
            .any(|tag| item.2.contains(tag));
        let keyword = item.0.clone();
        self.begin(Some(item));
        if needs_input {
            self.notice = "Enter the template values before using this item.".into();
            return;
        }
        let value = self.expanded(&app.home.join("config"));
        self.back();
        self.finish(value, action == Action::Copy, ctx, app, &keyword);
    }

    fn finish(
        &mut self,
        value: Result<String, String>,
        copy: bool,
        ctx: &egui::Context,
        app: &Launcher,
        keyword: &str,
    ) {
        let link = self.mode == "quicklinks";
        self.notice = match value {
            Err(e) => e,
            Ok(value) if copy || (!link && !crate::clipboard_os::SUPPORTED) => {
                ctx.copy_text(value);
                "Copied".into()
            }
            Ok(url) if link => productivity::editor::browser::open(app, keyword, &url)
                .map_or_else(|e| e, |_| "Opened".into()),
            Ok(text) => crate::clipboard_os::paste_back(ctx, app, &text)
                .map_or_else(|e| e, |_| "Switch to the target within 3 seconds".into()),
        };
    }

    pub(super) fn arguments(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        let Some((mut prompt, copy)) = self.prompt.take() else {
            return;
        };
        let mut submit = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let mut cancel = false;
        let label = match (prompt.link, copy) {
            (true, true) => "Copy URL",
            (true, false) => "Open",
            (false, false) if crate::clipboard_os::SUPPORTED => "Paste snippet",
            (false, _) => "Copy snippet",
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            prompt.draw(ui);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                submit |= ui.button(label).clicked();
            });
        });
        if cancel {
            self.focus = true;
            return;
        }
        if submit && prompt.validate() {
            if self.demo || app.demo {
                self.notice = "Demo · read only".into();
                self.focus = true;
                return;
            }
            match productivity::editor::resolve_form(
                &app.home.join("config"),
                &self.mode,
                &prompt.original,
                &prompt.query,
                &prompt.values,
            ) {
                Ok(value) => {
                    self.finish(Ok(value), copy, ui.ctx(), app, &prompt.original.0);
                    self.focus = true;
                    return;
                }
                Err(e) => prompt.error = e,
            }
        }
        self.prompt = Some((prompt, copy));
    }

    pub(super) fn browse(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let link = self.mode == "quicklinks";
        let frame = ui.max_rect().expand(8.);
        let scale = (frame.width() / 750.)
            .min(frame.height() / 460.)
            .clamp(0.5, 1.8);
        let point =
            |x: f32, y: f32| frame.min + vec2(frame.width() * x / 750., frame.height() * y / 460.);
        let rect = |x, y, w: f32, h: f32| Rect::from_min_max(point(x, y), point(x + w, y + h));
        let dark = ui.visuals().dark_mode;
        let (ink, dim, fill, selection, icon) = if dark {
            (
                Color32::from_rgb(221, 225, 230),
                Color32::from_rgb(144, 151, 159),
                Color32::from_rgb(33, 34, 35),
                Color32::from_rgb(37, 38, 40),
                Color32::from_gray(57),
            )
        } else {
            (
                Color32::from_gray(32),
                Color32::from_gray(91),
                Color32::from_gray(238),
                Color32::from_gray(223),
                Color32::from_gray(202),
            )
        };
        let p = ui.painter().clone();
        let text = |x, y, align, size: f32, t: &str, c| {
            p.text(point(x, y), align, t, FontId::proportional(size * scale), c);
        };
        let back = ui.interact(
            rect(10., 10., 34., 36.),
            ui.id().with("collection-back"),
            Sense::click(),
        );
        for y in [24., 32.] {
            p.line_segment(
                [point(30., y), point(26., 28.)],
                Stroke::new(1.5 * scale, ink),
            );
        }
        if back.on_hover_text("Back").clicked() {
            if !self.back() {
                let _ = app.set_mode("root");
            }
            return;
        }
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        if link && !self.actions && key(Modifiers::COMMAND, Key::S) {
            self.start_page(app);
            return;
        }
        let step = Step::filtered_list(ui.ctx(), !self.filter.is_empty());
        let mut action = if key(Modifiers::COMMAND, Key::K) {
            Some(Action::Menu)
        } else if key(Modifiers::COMMAND, Key::E) {
            Some(Action::Edit)
        } else if key(Modifiers::COMMAND, Key::N) {
            Some(Action::New)
        } else if key(Modifiers::COMMAND, Key::R) {
            Some(Action::Refresh)
        } else if key(Modifiers::NONE, Key::Enter) {
            Some(Action::Activate)
        } else if self.filter.is_empty()
            && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
        {
            Some(Action::Copy)
        } else {
            None
        };
        let hint = if link {
            "Search quicklinks..."
        } else {
            "Search snippets..."
        };
        let id = ui.id().with("collection-filter");
        let keep_row = crate::preferences::contrast::keep_row_focus(ui.ctx(), id, step.is_some());
        if !keep_row && (self.focus || step.is_some()) {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus = false;
        }
        let response = ui.put(
            rect(51., 13., 674., 30.),
            egui::TextEdit::singleline(&mut self.filter)
                .id(id)
                .hint_text(egui::RichText::new(hint).color(dim))
                .font(FontId::proportional(19. * scale))
                .frame(false)
                .margin(0)
                .char_limit(1024),
        );
        if response.changed() {
            self.first = 0;
            self.selected = 0;
            self.actions = false;
            self.notice.clear();
        }
        let items = search::filter(&self.entries, &self.filter, link);
        self.selected = self.selected.min(items.len().saturating_sub(1));
        if let Some(step) = step
            && !self.actions
        {
            self.advance(step, items.len());
            self.notice.clear();
        }
        if ui.rect_contains_pointer(rect(10., 60., 316., 360.)) {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll > 0. {
                self.first = self.first.saturating_sub(1)
            }
            if scroll < 0. {
                self.first += 1
            }
        }
        self.first = self.first.min(items.len().saturating_sub(ROWS));
        p.line_segment(
            [point(331., 56.), point(331., 420.)],
            Stroke::new(1.0_f32, ink.gamma_multiply(0.08)),
        );
        for (n, &i) in items.iter().enumerate().skip(self.first).take(ROWS) {
            let row = &self.entries[i];
            let y = 82. + (n - self.first) as f32 * 36.;
            let r = rect(12., y - 18., 306., 36.);
            let hit = ui.interact(r, ui.id().with(("item", i, row)), Sense::click());
            if hit.clicked() || hit.secondary_clicked() {
                self.selected = n;
                self.actions = hit.secondary_clicked();
                self.menu_index = 0;
                self.notice.clear();
            }
            if hit.double_clicked() {
                action = Some(Action::Edit);
            }
            if crate::preferences::contrast::requested_focus(&hit) {
                self.selected = n;
            }
            let active = n == self.selected;
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, &row.1)
            });
            if active || hit.hovered() {
                p.rect_filled(r, 9, if active { selection } else { fill });
            }
            p.circle_filled(
                point(30., y),
                11. * scale,
                if active {
                    dim.gamma_multiply(0.52)
                } else {
                    icon
                },
            );
            symbol(
                &p,
                point(30., y),
                scale,
                if link { "link" } else { &row.0 },
                ink,
            );
            let label = p.with_clip_rect(rect(50., y - 16., 195., 32.));
            label.text(
                point(51., y),
                Align2::LEFT_CENTER,
                &row.1,
                FontId::proportional(13.5 * scale),
                ink,
            );
            p.with_clip_rect(rect(245., y - 16., 67., 32.)).text(
                point(311., y),
                Align2::RIGHT_CENTER,
                &row.0,
                FontId::proportional(12. * scale),
                if active { ink } else { dim },
            );
        }
        let selected = items.get(self.selected).map(|&i| &self.entries[i]);
        if let Some((keyword, title, body)) = selected {
            let h = if link { 184. } else { 216. };
            p.rect_filled(rect(346., 64., 385., h), 8, fill);
            let details = if link {
                let query = body.contains("{query}");
                let builtin = productivity::builtins()
                    .iter()
                    .any(|entry| Some(entry) == selected);
                p.circle_filled(point(375., 93.), 12. * scale, dim.gamma_multiply(0.45));
                symbol(&p, point(375., 93.), scale, "link", ink);
                p.with_clip_rect(rect(399., 76., 243., 34.)).text(
                    point(400., 93.),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(15. * scale),
                    ink,
                );
                let badge_width = (keyword.chars().count() as f32 * 7. + 18.).clamp(25., 65.);
                let badge = rect(716. - badge_width, 82., badge_width, 22.);
                p.rect_filled(badge, 11, icon);
                p.with_clip_rect(badge).text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    keyword,
                    FontId::proportional(12. * scale),
                    ink,
                );
                p.line_segment(
                    [point(360., 122.), point(717., 122.)],
                    Stroke::new(1.0_f32, dim.gamma_multiply(0.15)),
                );
                text(360., 143., Align2::LEFT_CENTER, 11., "URL", dim);
                let body_rect = rect(360., 156., 355., 82.);
                let clipped = p.with_clip_rect(body_rect);
                let galley = clipped.layout(
                    body.chars().take(512).collect(),
                    FontId::monospace(11.5 * scale),
                    dim,
                    body_rect.width(),
                );
                clipped.galley(body_rect.min, galley, ink);
                vec![
                    (
                        "Type",
                        if query { "Search ({query})" } else { "URL" }.into(),
                    ),
                    ("Source", if builtin { "Built-in" } else { "Custom" }.into()),
                    (
                        "Trigger",
                        if query {
                            format!("{keyword} <query>")
                        } else {
                            keyword.clone()
                        },
                    ),
                    ("Opens In", "System Default".into()),
                ]
            } else {
                let preview = productivity::snippet_preview(body);
                let content = rect(358., 76., 361., 191.);
                let clipped = p.with_clip_rect(content);
                let galley = clipped.layout(
                    preview.chars().take(3000).collect(),
                    FontId::proportional(12. * scale),
                    ink,
                    content.width(),
                );
                clipped.galley(content.min, galley, ink);
                vec![
                    ("Keyword", keyword.clone()),
                    ("Tokens", token_list(body)),
                    ("Length", format!("{} chars", preview.chars().count())),
                ]
            };
            for (i, (label, value)) in details.into_iter().enumerate() {
                let y = 86. + h + i as f32 * 20.;
                text(346., y, Align2::LEFT_CENTER, 11.5, label, dim);
                p.with_clip_rect(rect(446., y - 10., 286., 20.)).text(
                    point(731., y),
                    Align2::RIGHT_CENTER,
                    value,
                    FontId::proportional(11.5 * scale),
                    ink,
                );
            }
        } else {
            text(
                160.,
                95.,
                Align2::CENTER_CENTER,
                14.,
                if items.is_empty() && self.entries.is_empty() && !link {
                    "No snippets yet"
                } else {
                    "No matching items"
                },
                dim,
            );
            if ui
                .put(
                    rect(403., 180., 240., 34.),
                    egui::Button::new(if link {
                        "New Quicklink"
                    } else {
                        "Create Snippet"
                    }),
                )
                .clicked()
            {
                action = Some(Action::New);
            }
        }
        if !self.notice.is_empty() {
            p.with_clip_rect(rect(346., 376., 385., 38.)).text(
                point(346., 395.),
                Align2::LEFT_CENTER,
                &self.notice,
                FontId::proportional(12. * scale),
                ink,
            );
        }
        for (n, end) in [30., 28., 26.].into_iter().enumerate() {
            let y = 435. + n as f32 * 3.;
            p.line_segment([point(22., y), point(end, y)], Stroke::new(1. * scale, dim));
        }
        text(
            39.,
            438.,
            Align2::LEFT_CENTER,
            12.,
            if link { "Quicklinks" } else { "Snippets" },
            dim,
        );
        let primary = if link {
            "Open"
        } else if self.demo || crate::clipboard_os::SUPPORTED {
            "Paste"
        } else {
            "Copy"
        };
        let mut x = 731.;
        for (label, button, kind) in [
            ("Actions", "K", Action::Menu),
            (primary, "↵", Action::Activate),
            ("Copy", "C", Action::Copy),
            ("Edit", "E", Action::Edit),
        ] {
            if kind == Action::Copy && (link || primary == "Copy") {
                continue;
            }
            let edge = x;
            for cap in [
                button,
                if kind == Action::Activate {
                    ""
                } else if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl"
                },
            ] {
                if cap.is_empty() {
                    continue;
                }
                let w = match cap {
                    "Ctrl" => 29.,
                    "↵" => 24.,
                    _ => 20.,
                };
                x -= w;
                p.rect_filled(rect(x, 428., w, 20.), 5, selection);
                if cap == "↵" {
                    symbol(&p, point(x + w / 2., 438.), scale, "return", ink);
                } else {
                    text(x + w / 2., 438., Align2::CENTER_CENTER, 12., cap, ink);
                }
                x -= 4.;
            }
            x -= 2.;
            let label_rect = p.text(
                point(x, 438.),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(12. * scale),
                if kind == Action::Activate { ink } else { dim },
            );
            let hit = Rect::from_min_max(label_rect.min - vec2(2., 5.), point(edge, 451.));
            if ui
                .interact(hit, ui.id().with(label), Sense::click())
                .clicked()
            {
                action = Some(kind);
            }
            x -= label_rect.width() / scale + 18.;
        }
        if self.actions {
            let choices = [
                ("Edit", Action::Edit),
                ("Copy", Action::Copy),
                (primary, Action::Activate),
                (
                    if link { "New Quicklink" } else { "New Snippet" },
                    Action::New,
                ),
                ("Save Current Page", Action::SavePage),
                ("Refresh", Action::Refresh),
            ];
            let options: Vec<_> = choices
                .into_iter()
                .filter(|&(_, kind)| {
                    if kind == Action::SavePage {
                        return self.page_supported();
                    }
                    if selected.is_none() {
                        return matches!(kind, Action::New | Action::Refresh);
                    }
                    !(primary == "Copy" && kind == Action::Copy)
                })
                .collect();
            let last = options.len() - 1;
            self.menu_index = self.menu_index.min(last);
            if let Some(step) = step {
                self.menu_index =
                    Page::fixed(0, options.len()).advance(step, self.menu_index, options.len());
            }
            if action == Some(Action::Activate) {
                action = Some(options[self.menu_index].1);
            }
            let height = 16. + options.len() as f32 * 39.;
            let top = 416. - height;
            let popup = rect(464., top, 264., height);
            p.rect_filled(popup, 10, selection);
            for (i, (label, kind)) in options.into_iter().enumerate() {
                let hit = ui.put(
                    rect(477., top + 10. + i as f32 * 39., 238., 33.),
                    egui::Button::new(label).selected(self.menu_index == i),
                );
                if hit.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    self.menu_index = i;
                }
                if hit.clicked() {
                    action = Some(kind);
                }
            }
        }
        if action == Some(Action::SavePage) {
            self.start_page(app);
        } else if let Some(action) = action {
            self.perform(action, selected.cloned(), app, ui.ctx());
        }
    }
}

#[test]
fn collection_form_keeps_copy_intent_and_escape_discards_input_without_dispatch() {
    let ctx = egui::Context::default();
    let mut app = Launcher::new(Default::default(), true);
    for (mode, action, template) in [
        (
            "quicklinks",
            Action::Copy,
            r#"https://example.test/{argument name="Owner"}/?q={query}"#,
        ),
        (
            "snippets",
            Action::Activate,
            r#"Hi {argument name="Name"} from {argument name="Sender" default="Alex"}"#,
        ),
    ] {
        app.mode = mode.into();
        let mut editor = Editor::default();
        editor.load(&app);
        editor.perform(
            action,
            Some(("example".into(), "Example".into(), template.into())),
            &app,
            &ctx,
        );
        let (prompt, copy) = editor.prompt.as_mut().unwrap();
        assert_eq!(*copy, action == Action::Copy);
        assert!(!prompt.validate());
        prompt.values[0] = "a/b".into();
        if mode == "quicklinks" {
            assert!(!prompt.validate());
            assert_eq!(prompt.error, "Enter Search query");
            assert_eq!(prompt.selected, 1);
            prompt.query = "fix & test".into();
        } else {
            assert_eq!(prompt.values[1], "Alex");
        }
        assert!(prompt.ready());
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut app));
        });
        assert!(output.platform_output.commands.is_empty());
        assert!(editor.back() && editor.prompt.is_none() && editor.notice.is_empty());
    }
}

#[test]
fn fixed_collection_pages_reenter_after_pointer_scroll_and_reveal_saved_keyword() {
    let mut editor = Editor {
        entries: (0..30)
            .map(|i| (format!("key{i}"), format!("Name {i}"), String::new()))
            .collect(),
        first: 7,
        ..Default::default()
    };
    editor.advance(Step::Down, 30);
    assert_eq!((editor.selected, editor.first), (7, 7));
    editor.advance(Step::PageDown, 30);
    assert_eq!((editor.selected, editor.first), (17, 8));
    editor.advance(Step::Last, 30);
    assert_eq!((editor.selected, editor.first), (29, 20));
    editor.advance(Step::First, 30);
    assert_eq!((editor.selected, editor.first), (0, 0));
    editor.reveal_saved(&("KEY18".into(), "Renamed".into(), String::new()));
    assert_eq!((editor.selected, editor.first), (18, 9));
    editor.advance(Step::Up, 0);
    assert_eq!((editor.selected, editor.first), (0, 0));
}
