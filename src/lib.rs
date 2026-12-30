//! Shared launcher state and side-effect-free search.
pub mod agenda;
pub mod answers;
pub mod automation;
pub mod browser;
pub mod clipboard;
pub mod control;
pub mod dev_session;
mod device_catalog;
pub mod devtools;
pub mod emoji;
pub mod extensions;
pub mod link_preview;
pub mod links;
pub mod media;
pub mod migration;
pub mod native;
pub mod online;
pub mod platform;
pub mod plugin;
pub mod productivity;
pub mod profile_migration;
pub mod reindex;
pub mod scripts;
pub mod search;
pub mod services;
pub mod settings;
pub mod system;
pub mod timers;
pub mod translate;
pub mod update;
pub mod widgets;
pub mod windows;
use search::{Catalog, Item, Profile};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug)]
pub enum Action {
    Open(String),
    Copy(String),
    Mode(String),
    Ask(String),
    Timer(String),
    Layout(&'static str),
    Native(&'static str),
    Script(std::sync::Arc<scripts::Script>),
    Shell(&'static str),
    Plugin(String),
    ScriptsDir,
    Calendar(String),
    Celebrate,
    Unhide,
    Media(&'static str),
    Shortcut(&'static str),
    Reload,
    Quit,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub title: String,
    pub kind: &'static str,
    pub key: String,
    pub detail: String,
    pub action: Action,
}
impl Row {
    pub fn wire(&self) -> Value {
        let url = match &self.action {
            Action::Open(s) if self.kind == "quicklink" => s.as_str(),
            _ => "",
        };
        let copy = match &self.action {
            Action::Ask(s) | Action::Copy(s) | Action::Timer(s) => s.as_str(),
            Action::Open(s) => s.as_str(),
            _ => "",
        };
        json!({"title":self.title,"subtitle":self.detail,"key":self.key,"kind":self.kind,"url":url,"copy_text":copy})
    }
}
pub struct Launcher {
    pub home: PathBuf,
    pub demo: bool,
    pub profile: Profile,
    pub options: serde_json::Map<String, serde_json::Value>,
    rows: Vec<Row>,
    index: Catalog,
    awaiting_catalog: bool,
    catalog_roots: std::sync::Arc<[String]>,
    pub mode: String,
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}
pub fn private_dir(path: &Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.recursive(true).create(path)
}
pub fn save(path: &Path, data: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = opts.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
impl Launcher {
    pub fn preference_rows(&self) -> &[Row] {
        &self.rows
    }
    pub fn new(home: PathBuf, demo: bool) -> Self {
        Self::with_roots(home, demo, &[])
    }
    /// Bare launches may present Welcome before consulting any installed apps,
    /// scripts, plugins or indexed files. Explicit commands always build their catalog.
    pub fn interactive(home: PathBuf) -> Self {
        Self::start(home, false, &[], true)
    }
    pub fn with_roots(home: PathBuf, demo: bool, roots: &[String]) -> Self {
        Self::start(home, demo, roots, false)
    }
    fn start(home: PathBuf, demo: bool, roots: &[String], interactive: bool) -> Self {
        let config = home.join("config");
        let profile = if demo {
            Profile::default()
        } else {
            Profile::from_tsv(
                &text(&home.join("share/usage.tsv")),
                &text(&config.join("overrides.tsv")),
            )
        };
        let options = if demo {
            Default::default()
        } else {
            settings::registry::overrides(&config).unwrap_or_default()
        };
        let mut s = Self {
            options,
            home,
            demo,
            profile,
            rows: vec![],
            index: Catalog::default(),
            awaiting_catalog: false,
            catalog_roots: roots.into(),
            mode: "root".into(),
        };
        if interactive {
            let fresh = settings::fresh_install(&s);
            if cfg!(windows) || (cfg!(target_os = "macos") && fresh) {
                s.options.entry("menu_bar_icon").or_insert(true.into());
            }
            if fresh {
                s.mode = "tour".into();
                s.awaiting_catalog = true;
                return s;
            }
        }
        s.populate(roots);
        s
    }
    fn populate(&mut self, roots: &[String]) {
        let s = self;
        let config = s.home.join("config");
        let demo = s.demo;
        s.populate_files(roots);
        if demo {
            s.profile.pin("app:Notes.app", 0);
            s.profile.pin("app:Terminal.app", 1);
        }
        for (title, mode) in [
            ("Clipboard", "clipboard"),
            ("Quicklinks", "quicklinks"),
            ("Snippets", "snippets"),
            ("Emoji", "emoji"),
            ("Search Files", "file"),
            ("Applications", "app"),
            ("Calculator", "calculator"),
            ("Schedule", "schedule"),
            ("Weather", "weather"),
            ("Screen OCR", "ocr"),
            ("Search Screenshots", "screenshots"),
            ("Join Next Meeting", "join-meeting"),
            ("Create Event", "create-event"),
            ("Widgets", "widgets"),
            ("Glass Settings", "glass"),
            ("Browser Tabs", "tabs"),
            ("Switch Window", "windows"),
            ("Save Current Page as Quicklink", "save-tab"),
            ("Search Menu Items", "menus"),
            ("Ask AI", "ai"),
            ("Set Default AI Command Model", "ai-model"),
            ("Dictionary & Thesaurus", "dictionary"),
            ("GIF", "gif"),
            ("Translate", "translate"),
            ("Timers", "timers"),
            ("Contacts", "contacts"),
            ("System Monitor", "monitor"),
            ("Preferences", "settings"),
            ("Storage", "storage"),
            ("Import from Raycast or Alfred", "import"),
            ("Calculator History", "history"),
            ("Processes", "processes"),
            ("Welcome Tour", "tour"),
        ] {
            s.add("command", title, mode, Action::Mode(mode.into()), "");
        }
        s.add(
            "command",
            "Open Scripts Folder",
            "scripts-dir",
            Action::ScriptsDir,
            "",
        );
        s.add(
            "command",
            "Reload Scripts",
            "reload-scripts",
            Action::Reload,
            "",
        );
        s.add(
            "command",
            "Unhide Hidden Items",
            "unhide",
            Action::Unhide,
            "",
        );
        for (key, title) in [
            ("dock-icon", "Toggle Dock Icon"),
            ("menu-icon", "Toggle Menu Bar Icon"),
            ("app-icon", "App Icon"),
            ("restore-spotlight", "Restore Spotlight ⌘Space"),
        ] {
            s.add("command", title, key, Action::Shell(key), "");
        }
        if !demo {
            s.add_scripts(plugin::installed(&s.home), scripts::catalog(&s.home));
        }
        s.add("command", "Confetti", "confetti", Action::Celebrate, "");
        for &(key, title) in native::COMMANDS {
            let title = match (cfg!(windows) && !demo, key) {
                (true, "open-trash") => "Open Recycle Bin",
                (true, "empty-trash") => "Empty Recycle Bin",
                _ => title,
            };
            s.add("command", title, key, Action::Native(key), "");
        }
        s.add(
            "command",
            "Reload Applications",
            "reload-apps",
            Action::Reload,
            "",
        );
        for &(key, title) in media::COMMANDS {
            s.add("command", title, key, Action::Media(key), "");
        }
        for (key, title) in [
            ("deck", "Paste Deck"),
            ("new-snippet", "Create Snippet"),
            ("shortcut", "Switch Summon Hotkey"),
            ("reset-ranking", "Reset All Ranking"),
        ] {
            s.add("command", title, key, Action::Shortcut(key), "");
        }
        for &command in windows::COMMANDS {
            let mut title = command
                .split('-')
                .map(|part| {
                    let mut word = part.to_owned();
                    word[..1].make_ascii_uppercase();
                    word
                })
                .collect::<Vec<_>>()
                .join(" ");
            if title.ends_with(" Quarter") {
                title = title.replacen(' ', "-", 1);
            }
            s.add(
                "command",
                &title,
                &format!("window_{command}"),
                Action::Layout(command),
                "",
            );
        }
        s.add(
            "command",
            "Reindex Apps & Files",
            "reindex",
            Action::Reload,
            "reload applications",
        );
        s.add("command", "Quit Silex", "quit", Action::Quit, "");
        for (name, symbol) in [
            ("Fire", "🔥"),
            ("Rocket", "🚀"),
            ("Party Popper", "🎉"),
            ("Thumbs Up", "👍"),
            ("Heart", "❤️"),
            ("Smile", "😊"),
            ("Check Mark", "✅"),
        ] {
            s.add("emoji", name, symbol, Action::Copy(symbol.into()), "");
        }
        let mut links = std::collections::BTreeMap::new();
        if !demo {
            s.add_extensions(extensions::installed(&config));
            for (kw, title, body) in productivity::snippets(&config) {
                s.add("snippet", &title, &kw, Action::Copy(body), &kw);
            }
        }
        for (kw, title, url) in if demo {
            productivity::builtins()
        } else {
            productivity::quicklinks(&config)
        } {
            links.insert(kw, (title, url));
        }
        for (kw, (title, template)) in links {
            if url::Url::parse(&template).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                s.add("quicklink", &title, &kw, Action::Open(template), &kw);
            }
        }
    }
    /// Extend an isolated benchmark catalog without walking a real filesystem.
    pub fn seed_benchmark_files(&mut self, files: impl IntoIterator<Item = String>) {
        if !self.demo {
            return;
        }
        for path in files {
            let title = path.rsplit(['/', '\\']).next().unwrap_or_default();
            self.add("file", title, &path, Action::Open(path.clone()), "");
        }
    }

    /// A switch can disable a whole pack or just one exact command.
    pub fn extension_disabled(&self, key: &str) -> bool {
        let path = key.strip_prefix("ext:").unwrap_or(key);
        self.options
            .get("extensions.disabled")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().filter_map(Value::as_str).any(|key| {
                    let disabled = key.strip_prefix("ext:").unwrap_or(key);
                    disabled == path
                        || path
                            .split_once('/')
                            .is_some_and(|(slug, _)| disabled == slug)
                })
            })
    }
    fn add(&mut self, kind: &'static str, title: &str, detail: &str, action: Action, kw: &str) {
        if matches!(kind, "plugin" | "extension") && self.extension_disabled(detail) {
            return;
        }
        let key = if matches!(kind, "plugin" | "extension") {
            detail.to_owned()
        } else {
            format!("{kind}:{detail}")
        };
        let mut item = Item::new(&key, title);
        if kind == "command" {
            item.keywords.extend(
                profile_migration::command_keywords(&key)
                    .split_whitespace()
                    .map(search::Field::new),
            );
        }
        if !kw.is_empty() {
            item.alternatives.push(search::Field::new(kw));
        }
        self.index.0.push(item);
        self.rows.push(Row {
            title: title.into(),
            kind,
            key,
            detail: detail.into(),
            action,
        });
    }
    /// Select a visible built-in by stable ID without searching user content.
    pub fn staged_command(&self, url: &str) -> Option<Row> {
        self.visible_command(links::desktop_stage(url)?)
    }

    pub fn background_command(&self, url: &str) -> Option<Row> {
        self.visible_command(links::background_command(url)?)
    }

    fn visible_command(&self, id: &str) -> Option<Row> {
        let key = profile_migration::command_target(id)?;
        if self.profile.hidden().contains(key) {
            return None;
        }
        self.rows
            .iter()
            .find(|row| row.key == key && row.kind == "command")
            .cloned()
    }

    fn gif_enabled(&self) -> bool {
        self.demo || self.options.get("labs.gif_mode").is_some_and(|v| v == true)
    }

    pub fn set_mode(&mut self, mode: &str) -> Result<(), String> {
        if mode == "gif" && !self.gif_enabled() {
            return Err("Enable GIF Mode in Settings > Labs first".into());
        }
        if !matches!(
            mode,
            "root"
                | "shell"
                | "plugin"
                | "clipboard"
                | "quicklinks"
                | "snippets"
                | "emoji"
                | "file"
                | "app"
                | "weather"
                | "ocr"
                | "screenshots"
                | "join-meeting"
                | "create-event"
                | "widgets"
                | "glass"
                | "tabs"
                | "windows"
                | "save-tab"
                | "menus"
                | "ai"
                | "ai-model"
                | "dictionary"
                | "gif"
                | "translate"
                | "schedule"
                | "timers"
                | "contacts"
                | "monitor"
                | "settings"
                | "storage"
                | "tour"
                | "import"
                | "history"
                | "processes"
                | "calculator"
        ) {
            return Err("unsupported mode".into());
        }
        if self.awaiting_catalog && mode != "tour" {
            self.awaiting_catalog = false;
            self.populate(&[]);
        }
        self.mode = mode.into();
        Ok(())
    }
    pub fn answer(&self, q: &str) -> Option<(&'static str, String, String, String)> {
        if q.len() > 4096 {
            return None;
        }
        let preferred = online::preferred(self);
        (!self.demo)
            .then(|| online::cached_for(&self.home, q, preferred))
            .flatten()
            .or_else(|| {
                (preferred != "USD")
                    .then(|| answers::row_for(q, preferred))
                    .flatten()
            })
            .or_else(|| answers::row(q))
    }
    pub fn search(&self, q: &str, limit: usize) -> Vec<Row> {
        self.search_rows(q, limit, |_, _, _| {})
    }

    /// Return a UTF-8 byte mask for each visible title in the same pass as
    /// ranking. Synthesized answers and fallback actions have no title match.
    pub fn search_with_highlights(&self, q: &str, limit: usize) -> (Vec<Row>, Vec<u64>) {
        self.search_with_ranks(q, limit, &mut Vec::new())
    }

    /// Rank keys align with the visible title masks. Keep synthetic answers
    /// ahead of catalog hits and fallback commands behind local suggestions.
    pub fn search_with_ranks(
        &self,
        q: &str,
        limit: usize,
        ranks: &mut Vec<u64>,
    ) -> (Vec<Row>, Vec<u64>) {
        ranks.clear();
        let mut masks = Vec::new();
        let rows = self.search_rows(q, limit, |position, mask, key| {
            if position == 0 && !masks.is_empty() {
                masks.insert(0, mask);
                ranks.insert(0, key);
            } else {
                masks.resize(position, 0);
                masks.push(mask);
                ranks.resize(position, u64::MAX);
                ranks.push(key);
            }
        });
        masks.resize(rows.len(), 0);
        ranks.resize(rows.len(), u64::MAX);
        (rows, masks)
    }

    fn exact_root_alias(&self, q: &str) -> Option<&str> {
        if self.mode != "root" || self.profile.aliases().is_empty() {
            return None;
        }
        let folded = q.trim().to_lowercase();
        self.profile.aliases().iter().find_map(|(key, alias)| {
            (alias == &folded
                && !self.profile.hidden().contains(key)
                && (key != "command:gif" || self.gif_enabled()))
            .then_some(key.as_str())
        })
    }

    fn search_rows(
        &self,
        q: &str,
        limit: usize,
        mut record: impl FnMut(usize, u64, u64),
    ) -> Vec<Row> {
        let mut hits = vec![];
        let limit = if limit == 0 { 10 } else { limit.min(50) };
        let exact_alias = self.exact_root_alias(q);
        if self.mode == "root"
            && let Some(row) = services::dictionary::preview(self, q)
        {
            hits.push(row);
        }
        if self.mode == "root"
            && let Some(rows) = online::quotes::rows(self, q)
        {
            // Explicit cashtags keep their pinned quote even if an alias collides.
            if exact_alias.is_none() || online::quotes::symbol(q).is_some() {
                return rows.into_iter().take(limit).collect();
            }
            hits = rows;
        }
        if self.mode == "emoji"
            || (self.mode == "root"
                && emoji::is_shortcode(q)
                && exact_alias.is_none()
                && !self.rows.iter().any(|r| {
                    r.kind == "quicklink"
                        && productivity::same_keyword(&r.detail, q)
                        && !self.profile.hidden().contains(&r.key)
                }))
        {
            return emoji::combos::Store::load(&self.home, self.demo)
                .map_or_else(|_| emoji::search(q, limit), |store| store.search(q, limit))
                .into_iter()
                .map(|(title, symbol)| Row {
                    title,
                    key: format!("emoji:{symbol}"),
                    detail: symbol.clone(),
                    kind: "emoji",
                    action: Action::Copy(symbol),
                })
                .collect();
        }
        if matches!(self.mode.as_str(), "root" | "calculator")
            && let Some((kind, title, detail, value)) = self.answer(q)
        {
            hits.push(Row {
                title,
                kind,
                key: String::new(),
                detail,
                action: Action::Copy(value),
            });
        }
        if self.mode == "root"
            && hits.is_empty()
            && let Some(result) = devtools::row(q)
        {
            hits.push(result);
        }
        if self.mode == "root"
            && hits.is_empty()
            && let Some((title, _, copy)) = timers::preview(q, false)
        {
            hits.push(Row {
                title,
                kind: "timer",
                key: "timer:inline".into(),
                detail: "Start timer".into(),
                action: Action::Timer(copy),
            });
        }
        if self.mode == "root"
            && let Some(text) = ["cal ", "create event ", "add event ", "new event "]
                .into_iter()
                .find_map(|prefix| q.strip_prefix(prefix))
            && let Ok(evt) = agenda::draft(text)
        {
            hits.push(Row {
                title: format!("Create event · {}", evt.title),
                kind: "calendar",
                detail: evt.start.to_string(),
                key: "calendar:draft".into(),
                action: Action::Calendar(text.into()),
            });
        }
        let (query, arg) =
            q.split_once(' ')
                .filter(|(kw, _)| {
                    exact_alias.is_none()
                        && self.rows.iter().any(|r| {
                            r.kind == "quicklink" && productivity::same_keyword(&r.detail, kw)
                        })
                })
                .unwrap_or((q, ""));
        let root = self.mode == "root";
        let kind = (!root).then(|| self.mode.trim_end_matches('s'));
        hits.truncate(limit);
        // The Labs switch can change without rebuilding the catalog. Reserve
        // one replacement so filtering the GIF command never shortens a page.
        let skip_gif = root && !self.gif_enabled();
        let mut first = true;
        for (i, key, mask) in self.index.search_map(
            query,
            &self.profile,
            now(),
            limit + usize::from(skip_gif),
            kind,
            |i, key, mask| (i, key, mask),
        ) {
            if skip_gif && self.rows[i].key == "command:gif" {
                continue;
            }
            // A unique exact alias wins tier six. Promote the first ranked
            // owner before counting inline answers against the result limit.
            let promote = first && exact_alias == Some(self.rows[i].key.as_str());
            first = false;
            if !promote && hits.len() == limit {
                break;
            }
            let mut row = self.rows[i].clone();
            if !root && self.mode.trim_end_matches('s') != row.kind {
                continue;
            }
            if row.kind == "quicklink"
                && let Action::Open(url) = &mut row.action
                && productivity::forms::collect(url).fields.is_empty()
            {
                let Some(expanded) = productivity::resolve(url, arg) else {
                    continue;
                };
                *url = expanded;
            }
            if promote {
                record(0, mask, key);
                hits.insert(0, row);
                hits.truncate(limit);
            } else {
                record(hits.len(), mask, key);
                hits.push(row);
            }
        }
        if root && hits.is_empty() {
            let fallback = self.fallback_rows(q, limit);
            for i in 0..fallback.len() {
                record(i, 0, 0);
            }
            return fallback;
        }
        hits
    }

    pub(crate) fn fallback_rows(&self, q: &str, limit: usize) -> Vec<Row> {
        let mut hits = Vec::new();
        if devtools::token_like(q) {
            return hits;
        }
        if limit > 0 && !q.trim().is_empty() && !q.trim().contains(['\r', '\n']) && q.len() <= 4096
        {
            let word = q.trim();
            let lower = word.to_ascii_lowercase();
            if (3..=40).contains(&word.len())
                && word.bytes().all(|b| b.is_ascii_alphabetic())
                && services::dictionary::tab_keyword(word).is_none()
                && !self.profile.hidden().contains(&format!("dict:{lower}"))
            {
                hits.push(Row {
                    title: format!("Define {word:?}"),
                    key: format!("dict:{lower}"),
                    kind: "dictionary",
                    detail: "Dictionary & Thesaurus".into(),
                    action: Action::Copy(word.to_string()),
                });
            }
            let fallback = self
                .options
                .get("search.fallbacks")
                .and_then(|v| v.as_array());
            let providers = fallback
                .map(|l| l.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
                .unwrap_or_else(|| vec!["ql:g", "ql:gh"]);
            for key in providers {
                if hits.len() >= limit {
                    break;
                }
                if key == "cmd:chat" && !self.profile.hidden().contains("command:ai") {
                    hits.push(Row {
                        title: format!("Ask AI \"{}\"", q.trim()),
                        key: String::new(),
                        kind: "command",
                        detail: "OpenCode".into(),
                        action: Action::Ask(q.trim().to_owned()),
                    });
                    continue;
                }
                let Some(kw) = key.strip_prefix("ql:") else {
                    continue;
                };
                let Some(link) = self.rows.iter().find(|r| {
                    r.kind == "quicklink"
                        && r.detail == kw
                        && !self.profile.hidden().contains(&r.key)
                }) else {
                    continue;
                };
                if let Action::Open(template) = &link.action
                    && let Some(url) = productivity::resolve(template, q.trim())
                {
                    hits.push(Row {
                        title: format!("Search {} for \"{}\"", link.title, q.trim()),
                        detail: link.title.clone(),
                        key: key.into(),
                        kind: "quicklink",
                        action: Action::Open(url),
                    });
                }
            }
        }
        hits
    }
    pub fn remember(&mut self, row: &Row, query: &str) -> Result<(), String> {
        if self.demo || row.key.is_empty() {
            return Ok(());
        }
        self.profile.record(&row.key, query, now());
        let share = self.home.join("share");
        private_dir(&share)
            .and_then(|_| save(&share.join("usage.tsv"), &self.profile.usage_tsv()))
            .map_err(|e| e.to_string())
    }
    pub fn pin(&mut self, key: &str, pin: bool) -> Result<(), String> {
        if key.is_empty() {
            return Err("Cannot pin a calculated value".into());
        }
        self.place_pin(key, pin.then_some(0))
    }
    /// A desktop favorite must have a stable catalog identity. Inline answers,
    /// generated links and live search terms never become override keys.
    pub fn can_favorite(&self, row: &Row) -> bool {
        !row.key.is_empty()
            && row.key != "snippet:"
            && matches!(
                row.kind,
                "app"
                    | "file"
                    | "command"
                    | "quicklink"
                    | "snippet"
                    | "script"
                    | "extension"
                    | "plugin"
                    | "pane"
            )
            && self
                .rows
                .iter()
                .any(|stored| stored.kind == row.kind && stored.key == row.key)
    }

    /// Desktop favorites append in selection order. The explicit control
    /// command retains its existing insert-at-front behavior.
    pub fn set_favorite(&mut self, row: &Row, pin: bool) -> Result<(), String> {
        if !self.can_favorite(row) {
            return Err("This result cannot be pinned.".into());
        }
        if self.profile.pins().contains(&row.key) == pin {
            return Ok(());
        }
        self.place_pin(&row.key, pin.then_some(self.profile.pins().len()))
    }

    /// Move one visible pin while preserving unrelated and hidden entries.
    pub fn move_pin(&mut self, key: &str, target: &str) -> Result<(), String> {
        let pins = self.profile.pins();
        let at = pins
            .iter()
            .position(|id| id == target)
            .ok_or("Unknown target pin")?;
        if !pins.iter().any(|id| id == key) {
            return Err("Unknown source pin".into());
        }
        self.place_pin(key, Some(at))
    }
    fn place_pin(&mut self, key: &str, position: Option<usize>) -> Result<(), String> {
        let before = self.profile.pins().to_vec();
        if let Some(index) = position {
            self.profile.pin(key, index)
        } else {
            self.profile.unpin(key)
        }
        if self.demo {
            return Ok(());
        }
        let dir = self.home.join("config");
        private_dir(&dir)
            .and_then(|_| save(&dir.join("overrides.tsv"), &self.profile.overrides_tsv()))
            .map_err(|e| {
                self.profile.unpin(key);
                if let Some(at) = before.iter().position(|id| id == key) {
                    self.profile.pin(key, at);
                }
                e.to_string()
            })
    }
}

#[test]
fn bare_start_defers_catalog_until_leaving_welcome() {
    let path = std::env::temp_dir().join(format!("silex-tour-catalog-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let mut app = Launcher::interactive(path.clone());
    assert_eq!(app.mode, "tour");
    assert!(app.awaiting_catalog && app.rows.is_empty() && app.index.0.is_empty());
    assert!(app.set_mode("not-a-mode").is_err());
    app.set_mode("tour").unwrap();
    assert!(app.rows.is_empty());
    // Populate from the synthetic catalog so this test never inspects the desktop.
    app.demo = true;
    app.set_mode("root").unwrap();
    let count = app.rows.len();
    assert!(count > 0 && !app.awaiting_catalog);
    app.set_mode("tour").unwrap();
    app.set_mode("root").unwrap();
    assert_eq!(app.rows.len(), count);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn disabling_extension_commands_preserves_other_commands_in_the_pack() {
    let mut app = Launcher::new(PathBuf::new(), true);
    app.options.insert(
        "extensions.disabled".into(),
        json!(["repo/search", "ext:weather", "ext:notes/add"]),
    );
    let before = app.rows.len();
    for detail in [
        "ext:repo/search",
        "ext:weather/show",
        "ext:notes/add",
        "ext:repo/search-all",
    ] {
        app.add(
            "plugin",
            "Example",
            detail,
            Action::Mode("plugin".into()),
            "",
        );
    }
    assert_eq!(app.rows.len(), before + 1);
    assert_eq!(app.rows[before].key, "ext:repo/search-all");
}

#[test]
fn desktop_favorites_append_and_persist_without_recording_dynamic_answers() {
    let home = std::env::temp_dir().join(format!("silex-favorites-{}", getrandom::u64().unwrap()));
    let mut app = Launcher::new(home.clone(), true);
    // Retain the isolated catalog and exercise only profile persistence.
    app.profile = Profile::default();
    app.demo = false;
    let command = |key: &str| {
        app.preference_rows()
            .iter()
            .find(|row| row.key == key)
            .unwrap()
            .clone()
    };
    let first = command("command:calculator");
    let second = command("command:clipboard");
    app.set_favorite(&first, true).unwrap();
    app.set_favorite(&second, true).unwrap();
    app.set_favorite(&first, true).unwrap();
    let file = home.join("config/overrides.tsv");
    let saved = || Profile::from_tsv("", &std::fs::read_to_string(&file).unwrap());
    assert_eq!(saved().pins(), [first.key.clone(), second.key.clone()]);
    let mut generated = first.clone();
    generated.key = "dict:example".into();
    assert!(app.set_favorite(&generated, true).is_err());
    app.set_favorite(&first, false).unwrap();
    assert_eq!(saved().pins(), std::slice::from_ref(&second.key));
    app.pin(&first.key, true).unwrap();
    assert_eq!(saved().pins(), [first.key.clone(), second.key.clone()]);
    std::fs::remove_dir_all(&home).unwrap();
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("config"), "blocked").unwrap();
    assert!(app.set_favorite(&first, false).is_err());
    assert_eq!(app.profile.pins(), [first.key, second.key]);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn gif_lab_controls_live_aliases_and_navigation_without_rebuilding() {
    let mut app = Launcher::new(Default::default(), true);
    app.demo = false;
    app.profile.set_alias("command:gif", "giflab").unwrap();
    for enabled in [false, true, false] {
        app.options.insert("labs.gif_mode".into(), enabled.into());
        assert_eq!(app.exact_root_alias("giflab").is_some(), enabled);
        assert_eq!(
            app.search("giflab", 1)
                .iter()
                .any(|r| r.key == "command:gif"),
            enabled
        );
        for url in ["switchblade://mode/gifs?q=cat", "switchblade://command/gif"] {
            let target = links::navigation(url).unwrap();
            assert_eq!(
                control::enter_navigation(&mut app, &target).is_ok(),
                enabled
            );
            assert_eq!(app.mode, if enabled { "gif" } else { "root" });
            app.set_mode("root").unwrap();
        }
    }
}
