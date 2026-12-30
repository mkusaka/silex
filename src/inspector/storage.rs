//! Disposable Storage demo. Navigation, marks and review never touch the host.
pub(super) mod actions;
use super::{Color32, Value, demo_storage, egui, json, palette, storage_chart, storage_size};
use crate::desktop::navigation::{Page as ListPage, Step};
use egui::{Align2, FontId, Key, Rect, Sense, vec2};

struct Page {
    path: String,
    report: Value,
    filter: String,
    cursor: usize,
}

fn folder(name: &str, tenths: u64, children: &[(&str, u64)]) -> Value {
    let children: Vec<_> = children
        .iter()
        .map(|(s, n)| json!({"name":s,"bytes":n*100_000_000,"folder":true}))
        .collect();
    json!({"name":name,"bytes":tenths*100_000_000,"folder":true,"children":children})
}

fn report(path: &str) -> Value {
    match path {
        "Home" | "Data volume/Users/Home" => demo_storage(),
        "Data volume" => json!({"visited":2012451,"bytes":432_000_000_000_u64,"rows":[
            folder("Users",2930,&[("Home",2740),("Shared",190)]),folder("Applications",830,&[]),folder("Library",380,&[]),folder("private",180,&[])
        ]}),
        p if p.ends_with("Home/Library") => {
            json!({"visited":392001,"bytes":96_000_000_000_u64,"rows":[
                folder("Application Support",420,&[("Media",230),("Editors",120),("Browsers",70)]),
                folder("Developer",230,&[("Simulators",108),("Derived Data",58),("Archives",36),("Device Support",21),("Documentation",7)]),
                folder("Caches",180,&[("Builds",123),("Previews",57)]),
                folder("Containers",92,&[("Mail",61),("Maps",31)]),
                folder("Logs",38,&[("Diagnostic Reports",34),("Install",4)])
            ]})
        }
        p if p.ends_with("Home/Library/Developer") => {
            json!({"visited":121837,"bytes":23_000_000_000_u64,"rows":[
                folder("Simulators",108,&[("iOS",71),("watchOS",23),("tvOS",14)]),
                folder("Derived Data",58,&[("Vamp",32),("Atlas",15),("Orbit",11)]),
                folder("Archives",36,&[("December",19),("November",11),("October",6)]),
                folder("Device Support",21,&[("iPhone",16),("iPad",5)]),
                folder("Documentation",7,&[("Swift",7)])
            ]})
        }
        _ => json!({"visited":2,"bytes":5_100_000_000_u64,"rows":[
            {"name":"Project archive.zip","folder":false,"bytes":4_200_000_000_u64},
            {"name":"Preview.mov","folder":false,"bytes":900_000_000_u64}
        ]}),
    }
}

impl Page {
    fn new(path: String) -> Self {
        Self {
            report: report(&path),
            path,
            filter: String::new(),
            cursor: 0,
        }
    }
    fn rows(&self) -> &[Value] {
        self.report["rows"].as_array().map_or(&[], Vec::as_slice)
    }
    fn visible(&self) -> Vec<usize> {
        let needle = self.filter.trim().to_lowercase();
        self.rows()
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                r["name"]
                    .as_str()
                    .filter(|s| s.to_lowercase().contains(&needle))
                    .map(|_| i)
            })
            .collect()
    }
    fn name(&self, i: usize) -> String {
        format!(
            "{}/{}",
            self.path,
            self.rows()[i]["name"].as_str().unwrap_or_default()
        )
    }
}
impl Default for Page {
    fn default() -> Self {
        Self::new("Home".into())
    }
}

#[derive(Default)]
pub(super) struct View {
    page: Page,
    parents: Vec<Page>,
    marks: Vec<(String, u64)>,
    review_cursor: usize,
    review: bool,
    actions: actions::Menu,
    message: String,
}

#[derive(Copy, Clone)]
enum Command {
    Back,
    Explore(usize),
    Child(super::chart::Target),
    Mark(usize),
    Review,
    Root(&'static str),
    Reveal(usize),
    Refresh,
}

fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} items")
}

// The same control is used by the offline sample and the native macOS
// browser. It reports an intent only. The caller decides whether to scan.
pub(super) fn root_switch(ui: &mut egui::Ui, r: Rect, disk: bool, allow_tab: bool) -> Option<bool> {
    let p = ui.painter();
    p.rect_filled(r, 8., Color32::from_gray(54));
    for (is_disk, label) in [(false, "Home"), (true, "Disk")] {
        let half = Rect::from_center_size(
            r.center() + vec2(if is_disk { 26. } else { -26. }, 0.),
            vec2(52., 28.),
        );
        let res = ui.interact(
            half,
            ui.id().with(("storage-root", is_disk)),
            Sense::click(),
        );
        if disk == is_disk || res.hovered() {
            p.rect_filled(
                half.shrink(2.),
                6.,
                Color32::from_gray(if disk == is_disk { 90 } else { 64 }),
            );
        }
        p.text(
            half.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            Color32::from_gray(if disk == is_disk { 226 } else { 146 }),
        );
        if res.clicked() {
            return Some(is_disk);
        }
    }
    (allow_tab && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab))).then_some(!disk)
}

pub(super) fn navigate(
    ctx: &egui::Context,
    index: &mut usize,
    total: usize,
    page: usize,
    editing: bool,
) -> bool {
    *index = (*index).min(total.saturating_sub(1));
    if let Some(step) = Step::filtered_list(ctx, editing) {
        *index = ListPage::fixed(index.saturating_sub(page - 1), page).advance(step, *index, total);
        return true;
    }
    false
}

impl View {
    pub(super) fn reset_filter(&mut self, filter: String) {
        self.actions = Default::default();
        self.review = false;
        self.review_cursor = 0;
        self.marks.clear();
        self.page.cursor = 0;
        self.page.filter = filter;
        self.message.clear();
    }

    pub(super) fn back(&mut self) -> bool {
        self.message.clear();
        if self.actions.back() || std::mem::take(&mut self.review) {
            return true;
        }
        if !self.page.filter.is_empty() {
            self.page.filter.clear();
            self.page.cursor = 0;
            return true;
        }
        if let Some(prior) = self.parents.pop() {
            self.page = prior;
            return true;
        }
        false
    }
    fn apply(&mut self, command: Command) -> bool {
        self.message.clear();
        if matches!(command, Command::Back) {
            return !self.back();
        }
        self.actions = Default::default();
        match command {
            Command::Child(target) => {
                if let Some(item) = target.item(self.page.rows())
                    && let Some(name) = item["name"].as_str()
                {
                    let path = format!("{}/{}", self.page.name(target.row), name);
                    if item["folder"] == true {
                        self.parents
                            .push(std::mem::replace(&mut self.page, Page::new(path)));
                    } else {
                        self.message = format!("Demo · {path}");
                    }
                }
            }
            Command::Explore(i) if self.page.rows()[i]["folder"] == true => {
                let path = self.page.name(i);
                let mut next = Page::new(path.clone());
                let current = &self.page.rows()[i];
                if path == "Data volume/Users"
                    || (!path.ends_with("Home/Library")
                        && !path.ends_with("Home/Library/Developer")
                        && current["children"]
                            .as_array()
                            .is_some_and(|r| !r.is_empty()))
                {
                    next.report = json!({"visited":current["children"].as_array().map_or(0,Vec::len),"bytes":current["bytes"],"rows":current["children"]});
                }
                self.parents.push(std::mem::replace(&mut self.page, next));
            }
            Command::Explore(i) | Command::Reveal(i) => {
                self.message = format!("Demo · {}", self.page.name(i))
            }
            Command::Mark(i) => {
                let path = self.page.name(i);
                if let Some(position) = self.marks.iter().position(|(name, _)| *name == path) {
                    self.marks.remove(position);
                } else if self
                    .marks
                    .iter()
                    .any(|(parent, _)| path.starts_with(&format!("{parent}/")))
                {
                    self.message = "Already covered by a marked folder".into();
                } else {
                    let prefix = format!("{path}/");
                    self.marks.retain(|(key, _)| !key.starts_with(&prefix));
                    self.marks.push((
                        path,
                        self.page.rows()[i]["bytes"].as_u64().unwrap_or_default(),
                    ));
                }
            }
            Command::Review => {
                self.review_cursor = 0;
                self.review = !self.marks.is_empty();
            }
            Command::Root(path) if self.page.path == path => {}
            Command::Root(path) => {
                self.parents.clear();
                self.page = Page::new(path.into());
            }
            Command::Refresh => {
                self.page.filter.clear();
                self.page.cursor = 0;
                self.message = "Scan complete".into();
            }
            Command::Back => {}
        }
        false
    }

    fn review(&mut self, ui: &mut egui::Ui) {
        let pressed = |key, cmd| {
            ui.input(|i| i.focused && i.events.iter().any(|e|matches!(e,egui::Event::Key{key:k,pressed:true,repeat:false,modifiers:m,..} if *k==key && m.command==cmd && !m.alt && !m.shift)))
        };
        if pressed(Key::ArrowLeft, false) || pressed(Key::L, true) {
            self.back();
            return;
        }
        let moved = navigate(
            ui.ctx(),
            &mut self.review_cursor,
            self.marks.len(),
            7,
            false,
        );
        let mut remove =
            (pressed(Key::Backspace, false) || pressed(Key::D, true)).then_some(self.review_cursor);
        let simulate = pressed(Key::Enter, true);
        ui.horizontal(|ui| {
            if ui.button("‹ Back").clicked_by(egui::PointerButton::Primary) {
                self.review = false;
            }
            ui.heading("Review Marked Items");
        });
        ui.weak("Demo only. No files will be moved.");
        ui.label(format!(
            "{} items · {}",
            self.marks.len(),
            storage_size(self.marks.iter().map(|(_, n)| n).sum())
        ));
        egui::ScrollArea::vertical()
            .id_salt("storage-review-demo")
            .max_height((ui.available_height() - 52.).max(72.))
            .show(ui, |ui| {
                for (index, (path, size)) in self.marks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Unmark").clicked_by(egui::PointerButton::Primary) {
                            remove = Some(index);
                        }
                        ui.label(storage_size(*size));
                        let row = ui.selectable_label(index == self.review_cursor, path);
                        if row.clicked() {
                            self.review_cursor = index;
                        }
                        if index == self.review_cursor && moved {
                            row.scroll_to_me(None);
                        }
                    });
                }
            });
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let clicked = ui
            .button(format!("Simulate Move to Trash   {modifier}+Enter"))
            .clicked_by(egui::PointerButton::Primary);
        if let Some(index) = remove.filter(|i| *i < self.marks.len()) {
            self.marks.remove(index);
            self.review_cursor = self.review_cursor.min(self.marks.len().saturating_sub(1));
        } else if self.review && !moved && (simulate || clicked) {
            let count = self.marks.len();
            let noun = if count == 1 { "item" } else { "items" };
            self.message = format!("Demo: would move {count} {noun} to Trash");
            self.marks.clear();
        }
        self.review = !self.marks.is_empty() && self.review;
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> bool {
        if self.review {
            self.review(ui);
            return false;
        }
        let area = ui.ctx().content_rect();
        let at = |x, y| area.min + vec2(x, y);
        let w = area.width();
        let h = area.height();
        let p = ui.painter().clone();
        let ink = Color32::from_gray(228);
        let quiet = Color32::from_gray(163);
        let font = FontId::proportional;
        let click = |ui: &egui::Ui, r: Rect, id: &str| {
            ui.interact(r, ui.id().with(id), Sense::click()).clicked()
        };
        let mut command = None;
        p.line(
            vec![at(30., 24.), at(26., 28.), at(30., 32.)],
            egui::Stroke::new(1.4_f32, quiet),
        );
        if click(
            ui,
            Rect::from_center_size(at(27., 28.), vec2(36., 40.)),
            "storage-back",
        ) {
            command = Some(Command::Back);
        }
        let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
        if key(Key::K) {
            self.actions.toggle();
        }
        if !self.actions.open && key(Key::L) {
            command = Some(Command::Review);
        }
        if !self.actions.open && key(Key::R) {
            command = Some(Command::Refresh);
        }
        let copy = !self.actions.open && actions::copy_key(ui.ctx());
        let mark = !self.actions.open && key(Key::D);
        let reveal = !self.actions.open && key(Key::Enter);
        let pressed = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let drill =
            super::browser::drill_key(ui.ctx(), !self.actions.open && self.page.filter.is_empty());
        let enter = !self.actions.open && (pressed(Key::Enter) || drill == Some(Key::ArrowRight));
        if matches!(drill, Some(Key::ArrowLeft | Key::Backspace)) {
            command = Some(Command::Back);
        }
        let roots = Rect::from_center_size(at(w - 66., 28.), vec2(104., 28.));
        if let Some(disk) = root_switch(
            ui,
            roots,
            self.page.path.starts_with("Data volume"),
            !self.actions.open,
        ) {
            command = Some(Command::Root(if disk { "Data volume" } else { "Home" }));
        }
        if !self.marks.is_empty() {
            let review = Rect::from_center_size(at(w - 174., 28.), vec2(96., 26.));
            p.rect_filled(review, 7., Color32::from_gray(47));
            p.text(
                review.center(),
                Align2::CENTER_CENTER,
                format!("Review ({})", self.marks.len()),
                font(13.),
                ink,
            );
            if click(ui, review, "review") {
                command = Some(Command::Review);
            }
        }
        let marks = &self.marks;
        let marked = |name: String| marks.iter().any(|(path, _)| *path == name);
        let page = &mut self.page;
        let reserved = if self.marks.is_empty() { 126. } else { 230. };
        let edit = Rect::from_min_max(at(48., 15.), at((w - reserved).max(60.), 43.));
        let search = ui.put(
            edit,
            egui::TextEdit::singleline(&mut page.filter)
                .interactive(!self.actions.open)
                .char_limit(256)
                .font(font(19.5))
                .hint_text(
                    egui::RichText::new("Filter files and folders…")
                        .color(Color32::from_rgb(139, 145, 154)),
                )
                .frame(false)
                .desired_width(edit.width()),
        );
        if !self.actions.open {
            search.request_focus();
        }
        if search.changed() {
            page.cursor = 0;
            self.message.clear();
        }
        let visible = page.visible();
        let moved = !self.actions.open
            && navigate(
                ui.ctx(),
                &mut page.cursor,
                visible.len(),
                9,
                !page.filter.is_empty(),
            );
        let current = visible.get(page.cursor).copied();
        if let Some(i) = current {
            if mark {
                command = Some(Command::Mark(i));
            }
            if reveal || copy {
                command = Some(Command::Reveal(i));
            }
            if enter && !search.changed() {
                command = Some(Command::Explore(i));
            }
        }
        let title = page.path.rsplit('/').next().unwrap_or("Home");
        p.text(at(19., 74.), Align2::LEFT_CENTER, title, font(17.), ink);
        let wide = w > 540.;
        let list = Rect::from_min_max(
            at(12., 94.),
            at(if wide { w * 0.509 } else { w - 12. }, h - 47.),
        );
        let mut cursor = page.cursor;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .id_salt(("demo-storage", &page.path))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    if visible.is_empty() {
                        ui.weak("No matching entries");
                    }
                    for (n, &i) in visible.iter().enumerate() {
                        let item = &page.rows()[i];
                        let (r, response) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
                        let row = ui.painter_at(r);
                        if n == cursor || response.hovered() {
                            row.rect_filled(
                                r,
                                9.,
                                Color32::from_gray(if n == cursor { 37 } else { 30 }),
                            );
                        }
                        if n == cursor && (moved || search.changed()) {
                            response.scroll_to_me(None);
                        }
                        let marker = r.left_center() + vec2(16., 0.);
                        row.circle_filled(
                            marker,
                            if marked(page.name(i)) { 7. } else { 4. },
                            palette(i),
                        );
                        if marked(page.name(i)) {
                            row.circle_filled(marker, 3., Color32::WHITE);
                        }
                        let label = item["name"].as_str().unwrap_or("Unknown");
                        let mut clip = r;
                        clip.max.x -= 105.;
                        row.with_clip_rect(clip).text(
                            r.left_center() + vec2(31., 0.),
                            Align2::LEFT_CENTER,
                            label,
                            font(14.5),
                            ink,
                        );
                        row.text(
                            r.right_center() - vec2(30., 0.),
                            Align2::RIGHT_CENTER,
                            storage_size(item["bytes"].as_u64().unwrap_or(0)),
                            font(14.),
                            Color32::from_rgb(180, 188, 198),
                        );
                        if item["folder"] == true {
                            row.text(
                                r.right_center() - vec2(15., 0.),
                                Align2::CENTER_CENTER,
                                "›",
                                font(19.),
                                quiet,
                            );
                        }
                        if !self.actions.open && response.clicked() {
                            cursor = n;
                            command = Some(
                                if response
                                    .interact_pointer_pos()
                                    .is_some_and(|pos| pos.distance(marker) < 11.)
                                {
                                    Command::Mark(i)
                                } else {
                                    Command::Explore(i)
                                },
                            );
                        }
                    }
                });
        });
        if wide {
            let side = (w * 0.457).min(h - 110.);
            let center = at(w * 0.75, h * 0.504);
            let bounds = Rect::from_center_size(center + vec2(0., side * 0.057), vec2(side, side));
            ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
                if let Some(target) = storage_chart(
                    ui,
                    page.rows(),
                    page.report["bytes"].as_u64().unwrap_or(0),
                    title,
                    current,
                    1.,
                ) {
                    if let Some(pos) = visible.iter().position(|&i| i == target.row) {
                        cursor = pos;
                    }
                    command = Some(if target.child.is_some() {
                        Command::Child(target)
                    } else {
                        Command::Explore(target.row)
                    });
                }
            });
            if click(
                ui,
                Rect::from_center_size(center, vec2(side * 0.26, side * 0.26)),
                "storage-hub",
            ) {
                command = Some(Command::Back);
            }
            p.text(
                at(center.x - area.left(), h - 60.),
                Align2::CENTER_CENTER,
                count(page.report["visited"].as_u64().unwrap_or(0)),
                font(12.),
                quiet,
            );
        }
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let status = if self.message.is_empty() {
            "68.0 GB free   ·   Scanned just now"
        } else {
            self.message.as_str()
        };
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(at(12., h - 37.), at(w - 16., h - 7.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        footer.spacing_mut().item_spacing.x = 8.;
        footer.visuals_mut().override_text_color = Some(quiet);
        use crate::desktop::results::shortcut;
        if shortcut(&mut footer, "Actions", &[modifier, "K"]).clicked() {
            self.actions.toggle();
        }
        if let Some(i) = current {
            if footer.available_width() > 140.
                && shortcut(
                    &mut footer,
                    if marked(page.name(i)) {
                        "Unmark"
                    } else {
                        "Mark"
                    },
                    &[modifier, "D"],
                )
                .clicked()
            {
                command = Some(Command::Mark(i));
            }
            if footer.available_width() > 140.
                && shortcut(&mut footer, "Reveal", &[modifier, "Enter"]).clicked()
            {
                command = Some(Command::Reveal(i));
            }
            footer.visuals_mut().override_text_color = Some(ink);
            if footer.available_width() > 110.
                && shortcut(&mut footer, "Explore", &["Enter"]).clicked()
            {
                command = Some(Command::Explore(i));
            }
        }
        let right = footer.available_rect_before_wrap().right();
        if right > at(42., 0.).x {
            let drive = Rect::from_center_size(at(26., h - 22.), vec2(10., 6.));
            let stroke = egui::Stroke::new(1.1_f32, quiet);
            p.rect_stroke(drive, 1.5, stroke, egui::StrokeKind::Inside);
            p.line_segment([drive.left_center(), drive.right_center()], stroke);
            p.with_clip_rect(Rect::from_min_max(
                at(39., h - 43.),
                egui::pos2(right, area.bottom()),
            ))
            .text(
                at(39., h - 22.),
                Align2::LEFT_CENTER,
                status,
                font(13.),
                quiet,
            );
        }
        if self.actions.open {
            use super::browser::Action;
            let target = current.map(|index| actions::Target {
                index,
                folder: page.rows()[index]["folder"] == true,
                marked: marked(page.name(index)),
            });
            command = self
                .actions
                .show(ui.ctx(), target, !self.marks.is_empty(), true)
                .map(|action| match action {
                    Action::Explore(i) => Command::Explore(i),
                    Action::Reveal(i) | Action::Copy(i) => Command::Reveal(i),
                    Action::Mark(i) => Command::Mark(i),
                    Action::Review => Command::Review,
                    Action::Rescan => Command::Refresh,
                    Action::Home => Command::Root("Home"),
                    Action::Disk => Command::Root("Data volume"),
                    Action::Parent => Command::Back,
                });
        }
        page.cursor = cursor;
        command.is_some_and(|cmd| self.apply(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(ctx: &egui::Context, v: &mut View, key: Key, modifiers: egui::Modifiers) {
        let input = egui::RawInput {
            modifiers,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
            events: [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    modifiers,
                    physical_key: None,
                })
                .into(),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(!v.show(ui));
            });
        });
        assert!(output.platform_output.commands.is_empty());
    }

    #[test]
    fn actions_menu_filters_without_typing_into_the_folder_and_escapes_in_layers() {
        let ctx = egui::Context::default();
        let mut v = View::default();
        let cmd = egui::Modifiers::COMMAND;
        let plain = egui::Modifiers::NONE;
        v.page.filter = "library".into();
        press(&ctx, &mut v, Key::K, cmd);
        press(&ctx, &mut v, Key::ArrowDown, plain);
        assert_eq!(v.page.cursor, 0);
        let type_filter = |v: &mut View| {
            let input = egui::RawInput {
                events: vec![egui::Event::Text("copy path".into())],
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(!v.show(ui));
                });
            });
            assert!(output.platform_output.commands.is_empty());
        };
        type_filter(&mut v);
        assert_eq!(v.page.filter, "library");
        assert!(v.back() && v.actions.open);
        assert!(v.back() && !v.actions.open);
        press(&ctx, &mut v, Key::K, cmd);
        type_filter(&mut v);
        press(&ctx, &mut v, Key::Enter, plain);
        assert_eq!(v.message, "Demo · Home/Library");
        assert_eq!(v.page.path, "Home");
        assert_eq!(v.page.filter, "library");
        assert!(!v.actions.open);
    }

    #[test]
    fn review_keeps_mark_order_and_restores_filtered_page() {
        let ctx = egui::Context::default();
        let mut v = View::default();
        let cmd = egui::Modifiers::COMMAND;
        let plain = egui::Modifiers::NONE;
        v.apply(Command::Mark(2));
        v.apply(Command::Mark(0));
        v.page.filter = "z".into();
        press(&ctx, &mut v, Key::L, cmd);
        assert!(v.review);
        press(&ctx, &mut v, Key::Enter, plain);
        assert!(v.review && v.marks.len() == 2);
        press(&ctx, &mut v, Key::ArrowLeft, plain);
        assert!(!v.review);
        assert_eq!(v.page.filter, "z");
        press(&ctx, &mut v, Key::L, cmd);
        press(&ctx, &mut v, Key::ArrowDown, plain);
        press(&ctx, &mut v, Key::D, cmd);
        assert_eq!(v.review_cursor, 0);
        assert_eq!(v.marks[0].0, "Home/Projects");
        assert_eq!(v.marks.len(), 1);
        press(&ctx, &mut v, Key::L, cmd);
        assert!(!v.review);
        press(&ctx, &mut v, Key::L, cmd);
        press(&ctx, &mut v, Key::Enter, cmd);
        assert!(!v.review && v.marks.is_empty());
        assert_eq!(v.page.rows().len(), 9);
        assert_eq!(v.message, "Demo: would move 1 item to Trash");
        assert_eq!(v.page.filter, "z");
    }

    #[test]
    fn keyboard_drill_restores_parent_and_unmarking_last_returns_to_browser() {
        let ctx = egui::Context::default();
        let mut v = View::default();
        let plain = egui::Modifiers::NONE;
        press(&ctx, &mut v, Key::ArrowRight, plain);
        assert_eq!(v.page.path, "Home/Library");
        press(&ctx, &mut v, Key::ArrowDown, plain);
        press(&ctx, &mut v, Key::ArrowRight, plain);
        assert_eq!(v.page.path, "Home/Library/Developer");
        press(&ctx, &mut v, Key::ArrowLeft, plain);
        assert_eq!(v.page.cursor, 1);
        press(&ctx, &mut v, Key::Backspace, plain);
        assert_eq!(v.page.path, "Home");
        press(&ctx, &mut v, Key::End, plain);
        assert_eq!(v.page.cursor, 8);
        v.apply(Command::Mark(8));
        v.apply(Command::Review);
        press(&ctx, &mut v, Key::Backspace, plain);
        assert!(!v.review && v.marks.is_empty());
        assert_eq!(v.page.cursor, 8);
    }

    #[test]
    fn linked_storage_reuses_the_folder_without_review_or_old_marks() {
        let ctx = egui::Context::default();
        let mut pane = super::super::Inspector::default();
        let draw = |pane: &mut super::super::Inspector| {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, "storage", true, ""));
            });
        };
        pane.navigation("storage", "Library".into());
        draw(&mut pane);
        assert_eq!(pane.preview.page.visible(), vec![0]);
        pane.preview.apply(Command::Explore(0));
        pane.preview.apply(Command::Mark(1));
        pane.preview.apply(Command::Review);
        pane.retain_for_mode("root");
        draw(&mut pane);
        assert_eq!(pane.preview.page.path, "Home/Library");
        assert!(!pane.preview.review && pane.preview.marks.is_empty());
        pane.preview.actions.toggle();
        pane.navigation("storage", "dev".into());
        draw(&mut pane);
        assert_eq!(pane.preview.page.visible(), vec![1]);
        assert!(!pane.preview.actions.open && pane.storage.pending.is_none());
    }

    #[test]
    fn outer_ring_opens_the_child_and_returns_directly_to_the_prior_report() {
        use super::super::chart::Target;
        let mut view = View::default();
        view.apply(Command::Child(Target {
            row: 0,
            child: Some(1),
        }));
        assert_eq!(view.page.path, "Home/Library/Developer");
        assert_eq!(view.page.report["visited"], 121837);
        assert!(view.back());
        assert_eq!(view.page.path, "Home");
        view.apply(Command::Child(Target {
            row: 1,
            child: Some(1),
        }));
        assert_eq!(view.message, "Demo · Home/Movies/Studio.mov");
        assert_eq!(view.page.path, "Home");
        assert!(view.parents.is_empty());
    }

    #[test]
    fn nested_pages_and_marks_do_not_overlap() {
        let mut v = View::default();
        v.apply(Command::Explore(0));
        assert_eq!(v.page.report["visited"], 392001);
        v.apply(Command::Explore(1));
        assert_eq!(v.page.report["visited"], 121837);
        v.apply(Command::Mark(0));
        assert_eq!(v.marks.len(), 1);
        assert!(v.back());
        v.apply(Command::Mark(1));
        assert_eq!(v.marks.len(), 1);
        assert!(
            v.marks
                .iter()
                .any(|(path, _)| path == "Home/Library/Developer")
        );
        v.apply(Command::Review);
        assert!(v.back());
        assert_eq!(v.page.path, "Home/Library");
        assert!(v.back());
        assert!(!v.back());
        v.apply(Command::Root("Data volume"));
        v.apply(Command::Explore(0));
        v.apply(Command::Explore(0));
        assert_eq!(v.page.rows().len(), 9);
        assert_eq!(count(2_012_451), "2,012,451 items");
    }
    #[test]
    fn filter_is_reset_before_parent() {
        let mut v = View::default();
        v.apply(Command::Explore(0));
        v.page.filter = "dev".into();
        assert_eq!(v.page.visible(), vec![1]);
        assert!(v.back());
        assert_eq!(v.page.path, "Home/Library");
        assert!(v.back());
        assert_eq!(v.page.path, "Home");
    }
}

#[test]
fn tab_switches_roots_and_discards_drill_history_without_writing() {
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.apply(Command::Explore(0));
    view.apply(Command::Mark(0));
    let draw = |view: &mut View| {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(750., 460.))),
            events: [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect(),
            ..Default::default()
        };
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(!view.show(ui));
            });
        });
        assert!(output.platform_output.commands.is_empty());
    };
    draw(&mut view);
    assert_eq!(view.page.path, "Data volume");
    assert!(view.parents.is_empty() && view.page.filter.is_empty());
    view.page.filter = "Users".into();
    view.apply(Command::Root("Data volume"));
    assert_eq!(view.page.filter, "Users");
    draw(&mut view);
    assert_eq!(view.page.path, "Home");
    assert!(view.parents.is_empty() && view.page.filter.is_empty());
    assert_eq!(view.marks.len(), 1);
}
