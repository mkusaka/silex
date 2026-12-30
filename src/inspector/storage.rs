//! Disposable Storage demo. Navigation, marks and review never touch the host.
use super::{Color32, Value, demo_storage, egui, json, palette, storage_chart, storage_size};
use egui::{Align2, FontId, Key, Rect, Sense, vec2};
use std::collections::BTreeMap;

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
    marks: BTreeMap<String, u64>,
    review: bool,
    actions: bool,
    message: String,
}

#[derive(Copy, Clone)]
enum Command {
    Back,
    Explore(usize),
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

impl View {
    pub(super) fn back(&mut self) -> bool {
        self.message.clear();
        if std::mem::take(&mut self.actions) || std::mem::take(&mut self.review) {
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
        self.actions = false;
        match command {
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
                if self.marks.remove(&path).is_none() {
                    if self
                        .marks
                        .keys()
                        .any(|parent| path.starts_with(&format!("{parent}/")))
                    {
                        self.message = "Already covered by a marked folder".into();
                    } else {
                        let prefix = format!("{path}/");
                        self.marks.retain(|key, _| !key.starts_with(&prefix));
                        self.marks.insert(
                            path,
                            self.page.rows()[i]["bytes"].as_u64().unwrap_or_default(),
                        );
                    }
                }
            }
            Command::Review => self.review = !self.marks.is_empty(),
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
        ui.horizontal(|ui| {
            if ui.button("‹ Back").clicked() {
                self.review = false;
            }
            ui.heading("Review Marked Items");
        });
        ui.weak("Demo only. No files will be moved.");
        ui.label(format!(
            "{} items · {}",
            self.marks.len(),
            storage_size(self.marks.values().sum())
        ));
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - 52.).max(72.))
            .show(ui, |ui| {
                for (path, size) in &self.marks {
                    ui.horizontal(|ui| {
                        if ui.button("Remove").clicked() {
                            remove = Some(path.clone());
                        }
                        ui.label(storage_size(*size));
                        ui.label(path);
                    });
                }
            });
        if let Some(path) = remove {
            self.marks.remove(&path);
        }
        if ui.button("Clear demo marks").clicked() {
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
        p.text(at(27., 28.), Align2::CENTER_CENTER, "‹", font(23.), quiet);
        if click(
            ui,
            Rect::from_center_size(at(27., 28.), vec2(36., 40.)),
            "storage-back",
        ) {
            command = Some(Command::Back);
        }
        let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
        if key(Key::K) {
            self.actions = !self.actions;
        }
        if key(Key::L) {
            command = Some(Command::Review);
        }
        if key(Key::R) {
            command = Some(Command::Refresh);
        }
        let mark = key(Key::D);
        let reveal = key(Key::Enter);
        let pressed = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let enter = pressed(Key::Enter);
        let up = pressed(Key::ArrowUp);
        let down = pressed(Key::ArrowDown);
        if !self.marks.is_empty() {
            let review = Rect::from_center_size(at(w - 65., 28.), vec2(105., 26.));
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
        let page = &mut self.page;
        let edit = Rect::from_min_max(at(49., 15.), at(w - 125., 43.));
        let search = ui.put(
            edit,
            egui::TextEdit::singleline(&mut page.filter)
                .char_limit(256)
                .font(font(18.))
                .hint_text("Filter files and folders…")
                .frame(false)
                .desired_width(edit.width()),
        );
        if !self.actions {
            search.request_focus();
        }
        if search.changed() {
            page.cursor = 0;
            self.message.clear();
        }
        let visible = page.visible();
        page.cursor = (page.cursor.saturating_sub(usize::from(up)) + usize::from(down))
            .min(visible.len().saturating_sub(1));
        let current = visible.get(page.cursor).copied();
        if let Some(i) = current {
            if mark {
                command = Some(Command::Mark(i));
            }
            if reveal {
                command = Some(Command::Reveal(i));
            }
            if enter {
                command = Some(Command::Explore(i));
            }
        }
        let title = page.path.rsplit('/').next().unwrap_or("Home");
        p.text(at(19., 74.), Align2::LEFT_CENTER, title, font(16.), ink);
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
                        if n == cursor && (up || down) {
                            response.scroll_to_me(None);
                        }
                        let marker = r.left_center() + vec2(16., 0.);
                        row.circle_filled(
                            marker,
                            if self.marks.contains_key(&page.name(i)) {
                                7.
                            } else {
                                4.
                            },
                            palette(i),
                        );
                        if self.marks.contains_key(&page.name(i)) {
                            row.circle_filled(marker, 3., Color32::WHITE);
                        }
                        let label = item["name"].as_str().unwrap_or("Unknown");
                        let mut clip = r;
                        clip.max.x -= 105.;
                        row.with_clip_rect(clip).text(
                            r.left_center() + vec2(31., 0.),
                            Align2::LEFT_CENTER,
                            label,
                            font(14.),
                            ink,
                        );
                        row.text(
                            r.right_center() - vec2(30., 0.),
                            Align2::RIGHT_CENTER,
                            storage_size(item["bytes"].as_u64().unwrap_or(0)),
                            font(13.),
                            quiet,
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
                        if response.clicked() {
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
                if let Some(i) = storage_chart(
                    ui,
                    page.rows(),
                    page.report["bytes"].as_u64().unwrap_or(0),
                    title,
                    None,
                    1.,
                ) {
                    command = Some(Command::Explore(i));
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
            "68.0 GB free   ·   Scan complete"
        } else {
            self.message.as_str()
        };
        p.with_clip_rect(Rect::from_min_max(
            at(19., h - 43.),
            at((w - 385.).max(25.), h),
        ))
        .text(
            at(19., h - 22.),
            Align2::LEFT_CENTER,
            status,
            font(13.),
            quiet,
        );
        let mut right = w - 16.;
        for (label, button) in [
            (format!("Actions   {modifier} K"), None),
            (format!("Mark   {modifier} D"), current.map(Command::Mark)),
            (
                format!("Reveal   {modifier} ↵"),
                current.map(Command::Reveal),
            ),
            ("Explore   ↵".into(), current.map(Command::Explore)),
        ] {
            if right < 95. {
                break;
            }
            let r = Rect::from_center_size(at(right - 48., h - 22.), vec2(96., 29.));
            p.text(r.center(), Align2::CENTER_CENTER, &label, font(12.), quiet);
            if ui
                .interact(r, ui.id().with(&label), Sense::click())
                .clicked()
            {
                if label.starts_with("Actions") {
                    self.actions = !self.actions;
                } else {
                    command = button;
                }
            }
            right -= 98.;
        }
        if self.actions {
            egui::Area::new("storage-actions".into())
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-10., -40.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(198.);
                        if let Some(i) = current {
                            if page.rows()[i]["folder"] == true
                                && ui.button("Explore Folder").clicked()
                            {
                                command = Some(Command::Explore(i));
                            }
                            if ui.button("Reveal in Demo").clicked() {
                                command = Some(Command::Reveal(i));
                            }
                            if ui
                                .button(if self.marks.contains_key(&page.name(i)) {
                                    "Unmark"
                                } else {
                                    "Mark for Trash"
                                })
                                .clicked()
                            {
                                command = Some(Command::Mark(i));
                            }
                        }
                        if !self.marks.is_empty() && ui.button("Review Marked Items").clicked() {
                            command = Some(Command::Review);
                        }
                        for (label, choice) in [
                            ("Rescan", Command::Refresh),
                            ("Scan Home Folder", Command::Root("Home")),
                            ("Scan Data Volume", Command::Root("Data volume")),
                        ] {
                            if ui.button(label).clicked() {
                                command = Some(choice);
                            }
                        }
                    });
                });
        }
        page.cursor = cursor;
        command.is_some_and(|cmd| self.apply(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(v.marks.contains_key("Home/Library/Developer"));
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
