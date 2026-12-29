//! Local history for deliberately copied arithmetic answers. No clipboard reads.
use eframe::egui::{self, Color32, RichText};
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
    answer: String,
}

impl Entry {
    fn equation(&self) -> String {
        format!("{} = {}", self.query, self.answer)
    }

    fn matches(&self, filter: &str) -> bool {
        let corpus = self.equation().to_lowercase();
        filter.split_whitespace().all(|term| corpus.contains(term))
    }
}

// Only keep short, single-line expressions accepted by the arithmetic parser.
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

fn candidate(query: &str, row: &Row) -> Option<Entry> {
    let Action::Copy(text) = &row.action else {
        return None;
    };
    if row.kind != "calculator" || !row.key.is_empty() || !eligible(query) {
        return None;
    }
    let query = query.trim();
    let ("calculator", title, _, answer) = silex::answers::row(query)? else {
        return None;
    };
    if title != row.title || answer != *text || answer.is_empty() {
        return None;
    }
    Some(Entry {
        at: chrono::Utc::now().timestamp(),
        query: query.into(),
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
            "{}\tCalculator\t{}\t{}\t{}\n",
            entry.at, entry.query, entry.answer, entry.answer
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
        let (Some(time), Some("Calculator"), Some(query), Some(title), Some(answer), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(READ_ERROR.into());
        };
        if items.len() >= LIMIT
            || title != answer
            || !eligible(query)
            || !matches!(silex::answers::row(query),Some(("calculator",_,_,actual)) if actual == answer)
        {
            return Err(READ_ERROR.into());
        }
        items.push(Entry {
            at: time.parse().map_err(|_| READ_ERROR)?,
            query: query.into(),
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
    let Some(item) = candidate(query, row) else {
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
    notice: String,
}

impl CalcHistory {
    fn reload(&mut self, app: &Launcher) {
        self.demo = Some(app.demo);
        self.confirm = false;
        self.notice.clear();
        self.items.clear();
        if app.demo {
            for query in [
                "24 * 60",
                "20% off 150",
                "(12 + 8) * 4",
                "2^10",
                "45 / 3",
                "128 * 72",
            ] {
                if let Some(answer) = silex::answers::answer(query) {
                    self.items.push(Entry {
                        at: 0,
                        query: query.into(),
                        answer,
                    });
                }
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

    pub fn show(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if self.demo != Some(app.demo) {
            self.reload(app);
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Calculator History");
            ui.weak(format!("{} / {LIMIT}", self.items.len()));
            if app.demo {
                ui.weak("Demo · offline samples");
            }
            if ui.button("Reload").clicked() {
                self.reload(app);
            }
            if ui
                .add_enabled(
                    !self.items.is_empty() && !self.confirm,
                    egui::Button::new("Clear all"),
                )
                .clicked()
            {
                self.confirm = true;
            }
        });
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
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter expressions and results")
                    .char_limit(128)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            self.confirm = false;
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        let filter = self.filter.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("calc-history")
            .show(ui, |ui| {
                let mut count = 0;
                for item in self.items.iter().filter(|it| it.matches(&filter)) {
                    count += 1;
                    ui.push_id(count, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.monospace(&item.query);
                            ui.weak("=");
                            ui.label(
                                RichText::new(&item.answer)
                                    .strong()
                                    .color(Color32::from_rgb(155, 220, 204)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(!app.demo, egui::Button::new("Copy result"))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(item.answer.clone());
                                        self.notice = "Copied result".into();
                                    }
                                    if ui
                                        .add_enabled(!app.demo, egui::Button::new("Copy equation"))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(item.equation());
                                        self.notice = "Copied equation".into();
                                    }
                                },
                            );
                        });
                        ui.separator();
                    });
                }
                if count == 0 {
                    ui.weak(if self.items.is_empty() {
                        "Copy a calculation to save it here."
                    } else {
                        "No matching calculations."
                    });
                }
            });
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
        assert_eq!(candidate("24 * 60", &row).unwrap().answer, "1440");
        for query in [
            "1+2",
            "clipboard",
            "24\t* 60",
            "123-456-7890",
            "12_345_678 + 1",
            "0xabcdef",
        ] {
            assert!(candidate(query, &row).is_none());
        }
        row.kind = "snippet";
        assert!(candidate("24 * 60", &row).is_none());
        row.kind = "calculator";
        row.action = Action::Copy("foreign result".into());
        assert!(candidate("24 * 60", &row).is_none());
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
}
