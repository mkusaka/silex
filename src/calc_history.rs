//! Local history for deliberately copied arithmetic and conversion answers. No clipboard reads.
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, vec2};
use silex::{Action, Launcher, Row};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::Path,
};

const HEADER: &str = "SWITCHBLADE_CALC_HISTORY_V1\n";
const FILE: &str = "calc-history.tsv";
const LIMIT: usize = 100;
const MAX_BYTES: u64 = 128 * 1024;
const READ_ERROR: &str = "Could not read calculator history.";
const WRITE_ERROR: &str = "Could not update calculator history.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    at: i64,
    query: String,
    category: String,
    title: String,
    answer: String,
}

impl Entry {
    fn equation(&self) -> String {
        let sep = if self.category == "Calculator" {
            "="
        } else {
            "→"
        };
        format!("{} {sep} {}", self.query, self.title)
    }

    fn matches(&self, filter: &str) -> bool {
        let corpus =
            format!("{} {} {}", self.category, self.equation(), self.answer).to_lowercase();
        filter.split_whitespace().all(|term| corpus.contains(term))
    }
}

// Only keep short, single-line expressions accepted by a local answer parser.
// Long strings of digits, including phone and card-like groups, are excluded.
fn eligible(query: &str) -> bool {
    if query.is_empty()
        || query.len() > 512
        || query.chars().any(char::is_control)
        || query.contains('\\')
        || query.to_ascii_lowercase().contains("0x")
    {
        return false;
    }
    let mut digits = 0;
    for c in query.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 7 {
                return false;
            }
        } else if !matches!(c, ' ' | '-' | '_' | '.' | ',' | '(' | ')') {
            digits = 0;
        }
    }
    true
}

fn safe_field(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && !s.contains('\\') && !s.chars().any(char::is_control)
}

fn candidate(app: &Launcher, query: &str, row: &Row) -> Option<Entry> {
    let Action::Copy(text) = &row.action else {
        return None;
    };
    if !matches!(row.kind, "calculator" | "convert")
        || !row.key.is_empty()
        || !eligible(query)
        || !safe_field(text)
        || !safe_field(&row.title)
    {
        return None;
    }
    let query = query.trim();
    let (kind, title, detail, answer) = app.answer(query)?;
    if row.kind != kind || title != row.title || answer != *text || row.detail != detail {
        return None;
    }
    let (category, expr) = if kind == "calculator" {
        ("Calculator", query.to_owned())
    } else {
        if !answer
            .replace(',', "")
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
        {
            return None;
        }
        let category = if detail.starts_with("Crypto") {
            "Crypto"
        } else if detail.starts_with("Rate ·") || detail == "Reference rate" {
            "Currency"
        } else {
            "Convert"
        };
        let mut words = query
            .split_whitespace()
            .take_while(|w| {
                !matches!(
                    w.to_ascii_lowercase().as_str(),
                    "to" | "in" | "as" | "->" | "→" | "="
                )
            })
            .collect::<Vec<_>>();
        let mut expr = words.join(" ");
        if category != "Convert" && words.len() == 2 {
            let code = words.pop()?;
            if code.len() == 3 {
                expr = format!("{} {}", words[0], code.to_ascii_uppercase());
            }
        }
        if expr.is_empty() {
            return None;
        }
        (category, expr)
    };
    Some(Entry {
        at: chrono::Utc::now().timestamp(),
        query: expr,
        category: category.into(),
        title,
        answer,
    })
}

fn insert(items: &mut Vec<Entry>, entry: Entry) {
    items.retain(|item| item.query != entry.query || item.answer != entry.answer);
    items.insert(0, entry);
    items.truncate(LIMIT);
}

fn encode(items: &[Entry]) -> String {
    let mut raw = HEADER.to_owned();
    for entry in items {
        raw.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            entry.at, entry.category, entry.query, entry.title, entry.answer
        ));
    }
    raw
}

fn load(root: &Path) -> Result<Vec<Entry>, String> {
    let path = root.join(FILE);
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => {}
        _ => return Err(READ_ERROR.into()),
    }
    let mut raw = String::new();
    File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut raw))
        .map_err(|_| READ_ERROR)?;
    if raw.len() as u64 > MAX_BYTES {
        return Err(READ_ERROR.into());
    }
    let mut lines = raw.lines();
    if lines.next() != Some(HEADER.trim_end()) {
        return Err(READ_ERROR.into());
    }
    let mut items = Vec::new();
    for line in lines {
        let mut fields = line.split('\t');
        let (Some(time), Some(category), Some(query), Some(title), Some(answer), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(READ_ERROR.into());
        };
        // Do not reprice a historical result when rate caches change.
        let valid = match category {
            "Calculator" => {
                title == answer
                    && matches!(silex::answers::row(query),Some(("calculator",_,_,actual)) if actual == answer)
            }
            "Convert" | "Crypto" | "Currency" => answer
                .replace(',', "")
                .parse::<f64>()
                .is_ok_and(f64::is_finite),
            _ => false,
        };
        if items.len() >= LIMIT
            || !eligible(query)
            || !safe_field(title)
            || !safe_field(answer)
            || !valid
        {
            return Err(READ_ERROR.into());
        }
        items.push(Entry {
            at: time.parse().map_err(|_| READ_ERROR)?,
            query: query.into(),
            category: category.into(),
            title: title.into(),
            answer: answer.into(),
        });
    }
    Ok(items)
}

// A concurrent subprocess can inherit the locked descriptor before exec.
// Release the lock on every exit, including invalid data or stale clears.
struct HistoryLock(File);
impl Drop for HistoryLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn update(
    root: &Path,
    change: impl FnOnce(&mut Vec<Entry>) -> Result<(), String>,
) -> Result<(), String> {
    silex::private_dir(root).map_err(|_| WRITE_ERROR)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("calc-history.lock"))
        .map_err(|_| WRITE_ERROR)?;
    lock.try_lock()
        .map_err(|_| "Calculator history is busy. Try again.")?;
    let _guard = HistoryLock(lock);
    let mut items = load(root)?;
    change(&mut items)?;
    silex::save(&root.join(FILE), &encode(&items)).map_err(|_| WRITE_ERROR.into())
}

pub fn record(app: &Launcher, query: &str, row: &Row) -> Result<(), String> {
    if app.demo || !matches!(app.mode.as_str(), "root" | "calculator") {
        return Ok(());
    }
    let Some(item) = candidate(app, query, row) else {
        return Ok(());
    };
    update(&app.home.join("share"), |items| {
        insert(items, item);
        Ok(())
    })
}

#[derive(Default)]
pub struct CalcHistory {
    demo: Option<bool>,
    items: Vec<Entry>,
    filter: String,
    confirm: bool,
    selected: usize,
    actions: bool,
    cursor: usize,
    notice: String,
}

impl CalcHistory {
    fn reload(&mut self, app: &Launcher) {
        self.demo = Some(app.demo);
        self.confirm = false;
        self.notice.clear();
        self.items.clear();
        self.selected = 0;
        self.actions = false;
        if app.demo {
            for (n, (category, query, title, answer)) in [
                ("Crypto", "0.5 BTC", "€45,567.13", "45567.13"),
                ("Currency", "$250", "€231.48", "231.48"),
                ("Calculator", "(1920 * 1080) / 1000000", "2.0736", "2.0736"),
                ("Calculator", "20% off 149.00", "119.2", "119.2"),
                ("Convert", "72 °F", "22.2222 °C", "22.2222"),
                ("Crypto", "2.5 ETH", "$9,100.00", "9100"),
            ]
            .into_iter()
            .enumerate()
            {
                self.items.push(Entry {
                    at: chrono::Utc::now().timestamp() - 60 * n as i64,
                    category: category.into(),
                    query: query.into(),
                    title: title.into(),
                    answer: answer.into(),
                });
            }
        } else {
            match load(&app.home.join("share")) {
                Ok(items) => self.items = items,
                Err(e) => self.notice = e,
            }
        }
    }

    fn clear(&mut self, app: &Launcher) {
        if !std::mem::take(&mut self.confirm) {
            return;
        }
        if !app.demo
            && let Err(e) = update(&app.home.join("share"), |items| {
                if *items != self.items {
                    return Err("History changed. Reload before clearing.".into());
                }
                items.clear();
                Ok(())
            })
        {
            self.notice = e;
            return;
        }
        self.items.clear();
        self.filter.clear();
        self.notice = "History cleared".into();
    }

    pub fn back(&mut self) -> bool {
        if std::mem::take(&mut self.confirm) || std::mem::take(&mut self.actions) {
            return true;
        }
        if self.filter.is_empty() {
            return false;
        }
        self.filter.clear();
        self.selected = 0;
        true
    }

    fn visible(&self) -> Vec<usize> {
        let filter = self.filter.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.matches(&filter).then_some(i))
            .collect()
    }

    fn apply(&mut self, ctx: &egui::Context, app: &Launcher, index: usize, action: usize) {
        self.actions = false;
        if action == 5 {
            self.reload(app);
            return;
        }
        let Some(item) = self.items.get(index) else {
            return;
        };
        match action {
            0 | 2 if !app.demo => {
                ctx.copy_text(if action == 0 {
                    item.answer.clone()
                } else {
                    item.equation()
                });
                self.notice = "Copied".into();
            }
            1 if !app.demo => {
                self.notice = crate::clipboard_os::paste_back(ctx, app, &item.answer).map_or_else(
                    |e| e,
                    |_| "Switch to the target window within 3 seconds".into(),
                );
            }
            3 => {
                if !app.demo
                    && let Err(e) = update(&app.home.join("share"), |items| {
                        if *items != self.items {
                            return Err("History changed. Reload before deleting.".into());
                        }
                        items.remove(index);
                        Ok(())
                    })
                {
                    self.notice = e;
                    return;
                }
                self.items.remove(index);
                self.selected = self.selected.min(self.visible().len().saturating_sub(1));
                self.notice = "Removed".into();
            }
            4 => self.confirm = true,
            _ => self.notice = "Demo · no clipboard changes".into(),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        const ACTIONS: [&str; 6] = [
            "Copy Answer",
            "Paste Answer",
            "Copy Expression & Answer",
            "Delete Entry",
            "Clear Calculator History",
            "Reload",
        ];
        let first = self.demo != Some(app.demo);
        if first {
            self.reload(app);
        }
        let command = Modifiers::COMMAND;
        let none = Modifiers::NONE;
        let mut act = None;
        let mut moved = false;
        let open = self.actions;
        if !self.confirm {
            // Take navigation before the focused query consumes arrow and Return events.
            ui.input_mut(|i| {
                if i.consume_key(command, Key::K) {
                    self.actions = !self.actions;
                    self.cursor = 0;
                }
                let target = if self.actions {
                    &mut self.cursor
                } else {
                    &mut self.selected
                };
                if i.consume_key(none, Key::ArrowUp) {
                    *target = target.saturating_sub(1);
                    moved = true;
                }
                if i.consume_key(none, Key::ArrowDown) {
                    *target = target.saturating_add(1);
                    moved = true;
                }
                self.cursor = self.cursor.min(ACTIONS.len() - 1);
                if i.consume_key(command, Key::Enter) {
                    act = Some(1);
                } else if i.consume_key(none, Key::Enter) {
                    act = Some(if self.actions { self.cursor } else { 0 });
                } else if i.consume_key(command | Modifiers::SHIFT, Key::C) {
                    act = Some(2);
                } else if self.filter.is_empty() && i.consume_key(command, Key::Backspace) {
                    act = Some(3);
                }
            });
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add_space(39.);
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .frame(false)
                    .font(FontId::proportional(19.))
                    .hint_text(
                        egui::RichText::new("Search calculator history…")
                            .color(Color32::from_gray(143)),
                    )
                    .char_limit(128)
                    .desired_width(f32::INFINITY),
            );
            if first || (!self.actions && !self.confirm) {
                field.request_focus();
            }
            if field.changed() {
                self.selected = 0;
                self.confirm = false;
                self.actions = false;
                act = None;
            }
        });
        ui.add_space(13.);
        if self.confirm {
            ui.horizontal_wrapped(|ui| {
                ui.label("Clear all calculations, including hidden results?");
                if ui.button("Cancel").clicked() {
                    self.confirm = false;
                }
                if ui.button("Confirm clear").clicked() {
                    self.clear(app);
                }
            });
        }
        let visible = self.visible();
        self.selected = self.selected.min(visible.len().saturating_sub(1));
        let h = (ui.available_height() - 36.).max(60.);
        let now = chrono::Utc::now().timestamp();
        let quiet = Color32::from_gray(143);
        let ink = Color32::from_gray(229);
        ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
            ui.set_min_height(h);
            ui.spacing_mut().item_spacing.y = 0.;
            egui::ScrollArea::vertical()
                .id_salt("calc-history")
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if visible.is_empty() {
                        ui.add_space(h * 0.36);
                        ui.vertical_centered(|ui| {
                            if self.items.is_empty() {
                                ui.heading("No calculations yet");
                                ui.weak("Copy or paste a result to start your history");
                            } else {
                                ui.heading("No matching calculations");
                                ui.weak("Try another expression or result");
                            }
                        });
                    }
                    for (n, &index) in visible.iter().enumerate() {
                        let item = &self.items[index];
                        let (rect, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 36.),
                            egui::Sense::click(),
                        );
                        let selected = self.selected == n;
                        if selected && moved && !self.actions {
                            response.scroll_to_me(None);
                        }
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        if response.clicked() && !self.actions && !self.confirm {
                            self.selected = n;
                            act = Some(usize::from(ui.input(|i| i.modifiers.command)));
                        }
                        let p = ui.painter_at(rect);
                        if selected || response.hovered() {
                            p.rect_filled(
                                rect.shrink2(vec2(4., 0.)),
                                8.,
                                Color32::from_gray(if selected { 37 } else { 28 }),
                            );
                        }
                        let left = rect.left_center();
                        let calc = item.category == "Calculator";
                        let tile = left + vec2(22., 0.);
                        p.circle_filled(
                            tile,
                            11.,
                            Color32::from_gray(if selected { 77 } else { 54 }),
                        );
                        p.text(
                            tile,
                            Align2::CENTER_CENTER,
                            if calc { "=" } else { "→" },
                            FontId::proportional(14.),
                            ink,
                        );
                        let age = now.saturating_sub(item.at);
                        let relative = if age < 60 {
                            "just now".into()
                        } else if age < 3600 {
                            format!("{}m ago", age / 60)
                        } else if age < 86400 {
                            format!("{}h ago", age / 3600)
                        } else {
                            format!("{}d ago", age / 86400)
                        };
                        let meta = p.text(
                            rect.right_center() - vec2(12., 0.),
                            Align2::RIGHT_CENTER,
                            format!("{} · {relative}", item.category),
                            FontId::proportional(13.),
                            quiet,
                        );
                        let mut clip = rect;
                        clip.max.x = meta.left() - 8.;
                        let content = p.with_clip_rect(clip);
                        let expr = content.text(
                            left + vec2(43., 0.),
                            Align2::LEFT_CENTER,
                            &item.query,
                            FontId::proportional(15.),
                            Color32::from_gray(185),
                        );
                        content.text(
                            expr.right_center() + vec2(10., 0.),
                            Align2::LEFT_CENTER,
                            if calc { "=" } else { "→" },
                            FontId::proportional(15.),
                            Color32::from_gray(185),
                        );
                        content.text(
                            expr.right_center() + vec2(32., 0.),
                            Align2::LEFT_CENTER,
                            &item.title,
                            FontId::proportional(15.),
                            ink,
                        );
                    }
                });
        });
        ui.horizontal_centered(|ui| {
            if self.notice.is_empty() {
                ui.weak("  =   Calculator History");
            } else {
                ui.weak(&self.notice);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                use crate::desktop::results::shortcut;
                let modifier = if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Ctrl"
                };
                ui.visuals_mut().override_text_color = Some(Color32::from_gray(175));
                if shortcut(ui, "Actions", &[modifier, "K"]).clicked() {
                    self.actions = !self.actions;
                    self.cursor = 0;
                }
                if self.confirm || visible.is_empty() {
                    return;
                }
                if self.filter.is_empty() && shortcut(ui, "Delete", &[modifier, "⌫"]).clicked() {
                    act = Some(3);
                }
                if shortcut(ui, "Paste", &[modifier, "Enter"]).clicked() {
                    act = Some(1);
                }
                if shortcut(ui, "Copy", &["Enter"]).clicked() {
                    act = Some(0);
                }
            });
        });
        if self.actions && !self.confirm {
            let area = egui::Area::new("history-actions".into())
                .anchor(Align2::RIGHT_BOTTOM, vec2(-12., -44.))
                .movable(false)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(222.);
                        for (n, label) in ACTIONS.iter().enumerate() {
                            if ui
                                .add_enabled(
                                    n == 5 || !visible.is_empty(),
                                    egui::Button::selectable(self.cursor == n, *label),
                                )
                                .clicked()
                            {
                                act = Some(n);
                            }
                        }
                    });
                });
            if open && area.response.clicked_elsewhere() {
                self.actions = false;
            }
        }
        if !self.confirm
            && let Some(action) = act
        {
            self.apply(
                ui.ctx(),
                app,
                visible.get(self.selected).copied().unwrap_or(usize::MAX),
                action,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn app(name: &str) -> Launcher {
        let dir = std::env::temp_dir().join(format!("silex-calc-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Launcher::new(dir, true)
    }

    #[test]
    fn only_matching_arithmetic_is_eligible() {
        let app = app("privacy");
        let mut row = app.search("24 * 60", 1).remove(0);
        record(&app, "24 * 60", &row).unwrap();
        assert!(!eligible("123-456-7890"));
        assert!(!eligible("12_345_678 + 1"));
        assert!(!eligible("0xabcdef"));
        assert_eq!(candidate(&app, "24 * 60", &row).unwrap().answer, "1440");
        for query in [
            "1+2",
            "clipboard",
            "24\t* 60",
            "123-456-7890",
            "12_345_678 + 1",
            "0xabcdef",
        ] {
            assert!(candidate(&app, query, &row).is_none());
        }
        row.kind = "snippet";
        assert!(candidate(&app, "24 * 60", &row).is_none());
        row.kind = "calculator";
        row.action = Action::Copy("foreign result".into());
        assert!(candidate(&app, "24 * 60", &row).is_none());
        assert!(!app.home.join("share").exists());
        fs::remove_dir_all(app.home).unwrap();
    }

    #[test]
    fn caps_repeats_and_filters() {
        let mut items = Vec::new();
        for n in 0..101 {
            insert(
                &mut items,
                Entry {
                    at: n,
                    query: format!("{n} + 1"),
                    answer: (n + 1).to_string(),
                    title: (n + 1).to_string(),
                    category: "Calculator".into(),
                },
            );
        }
        assert_eq!(items.len(), 100);
        let entry = items[20].clone();
        insert(&mut items, entry);
        assert_eq!(items.len(), 100);
        assert!(items[0].matches("81 80"));
        assert!(!items[0].matches("81 82"));
    }

    #[test]
    fn storage_confirmation_and_concurrent_changes() {
        let mut app = app("storage");
        let root = app.home.join("share");
        let mut panel = CalcHistory::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &app));
        });
        assert_eq!(panel.items.len(), 6);
        assert!(!root.exists());
        app.demo = false;
        for expr in ["1+2", "24 * 60", "1+2"] {
            record(&app, expr, &app.search(expr, 1)[0]).unwrap();
        }
        panel.reload(&app);
        assert_eq!(panel.items.len(), 2);
        assert_eq!(panel.items[0].equation(), "1+2 = 3");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(root.join(FILE)).unwrap().permissions().mode() & 0o077,
                0
            );
        }
        panel.clear(&app);
        assert_eq!(load(&root).unwrap().len(), 2);
        panel.confirm = true;
        record(&app, "3+4", &app.search("3+4", 1)[0]).unwrap();
        panel.clear(&app);
        assert_eq!(load(&root).unwrap().len(), 3);
        panel.reload(&app);
        panel.confirm = true;
        panel.clear(&app);
        assert!(load(&root).unwrap().is_empty());
        fs::write(root.join(FILE), "unknown format").unwrap();
        assert!(record(&app, "1+2", &app.search("1+2", 1)[0]).is_err());
        assert_eq!(
            fs::read_to_string(root.join(FILE)).unwrap(),
            "unknown format"
        );
        fs::remove_dir_all(app.home).unwrap();
    }
    #[test]
    fn conversion_history_separates_the_display_and_copy_while_rejecting_forged_answers() {
        let mut app = app("units");
        app.demo = false;
        let query = "12 km to mi";
        let mut row = app.search(query, 1).remove(0);
        let entry = candidate(&app, query, &row).unwrap();
        assert_eq!(entry.category, "Convert");
        assert_eq!(entry.query, "12 km");
        assert!(entry.title.ends_with(" mi"));
        assert_eq!(entry.equation(), format!("12 km → {}", entry.title));
        record(&app, query, &row).unwrap();
        let root = app.home.join("share");
        assert_eq!(load(&root).unwrap()[0].title, entry.title);
        row.action = Action::Copy("changed".into());
        assert!(candidate(&app, query, &row).is_none());
        let q = "$100 to eur";
        let money = app.search(q, 1).remove(0);
        let m = candidate(&app, q, &money).unwrap();
        assert_eq!(m.category, "Currency");
        assert!(m.matches("currency 100"));
        let mut panel = CalcHistory::default();
        panel.reload(&app);
        record(&app, q, &money).unwrap();
        panel.apply(&egui::Context::default(), &app, 0, 3);
        assert!(panel.notice.contains("changed"));
        assert_eq!(load(&root).unwrap().len(), 2);
        fs::remove_dir_all(app.home).unwrap();
    }

    #[test]
    fn focused_query_does_not_swallow_list_navigation_or_demo_actions() {
        let app = app("navigation");
        let ctx = egui::Context::default();
        let mut history = CalcHistory::default();
        let draw = |panel: &mut CalcHistory, events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, &app));
                },
            );
        };
        let key = |key, modifiers| {
            vec![egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                physical_key: None,
            }]
        };
        draw(&mut history, vec![]);
        draw(&mut history, key(Key::ArrowDown, Modifiers::NONE));
        assert_eq!(history.selected, 1);
        draw(&mut history, key(Key::Enter, Modifiers::NONE));
        assert!(history.notice.contains("Demo"));
        draw(&mut history, key(Key::K, Modifiers::COMMAND));
        assert!(history.actions);
        assert!(history.back());
        draw(&mut history, vec![egui::Event::Text("crypto".into())]);
        assert_eq!(history.visible(), vec![0, 5]);
        history.apply(&ctx, &app, 5, 3);
        assert_eq!(history.visible(), vec![0]);
        assert!(history.back());
        assert!(!history.back());
        assert!(!app.home.join("share").exists());
        fs::remove_dir_all(app.home).unwrap();
    }
}
