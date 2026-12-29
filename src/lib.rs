//! Shared launcher state and side-effect-free search.
pub mod answers;
pub mod clipboard;
pub mod control;
pub mod extensions;
pub mod links;
pub mod platform;
pub mod plugin;
pub mod search;
pub mod timers;
use search::{Index, Item, Profile};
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
    Timer(String),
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
            Action::Copy(s) | Action::Timer(s) => s.as_str(),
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
    clips: Option<clipboard::History>,
    rows: Vec<Row>,
    index: Index,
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
fn save(path: &Path, data: &str) -> std::io::Result<()> {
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
    pub fn new(home: PathBuf, demo: bool) -> Self {
        let config = home.join("config");
        let profile = if demo {
            Profile::default()
        } else {
            Profile::from_tsv(
                &text(&home.join("share/usage.tsv")),
                &text(&config.join("overrides.tsv")),
            )
        };
        let mut s = Self {
            home,
            demo,
            profile,
            clips: None,
            rows: vec![],
            index: Index::default(),
            mode: "root".into(),
        };
        let apps = if demo {
            [
                "Safari",
                "Notes",
                "Calendar",
                "Calculator",
                "Terminal",
                "Mail",
                "Music",
                "Messages",
                "Settings",
                "Maps",
            ]
            .into_iter()
            .map(|a| (a.into(), format!("{a}.app")))
            .collect()
        } else {
            platform::catalog(&config)
        };
        for (title, path) in apps {
            let kind = if path.ends_with(".app")
                || path.ends_with(".desktop")
                || path.ends_with(".lnk")
                || path.ends_with(".exe")
            {
                "app"
            } else {
                "file"
            };
            s.add(kind, &title, &path, Action::Open(path.clone()), "");
        }
        for (title, mode) in [
            ("Clipboard", "clipboard"),
            ("Quicklinks", "quicklinks"),
            ("Snippets", "snippets"),
            ("Emoji", "emoji"),
            ("Search Files", "file"),
            ("Applications", "app"),
            ("Calculator", "calculator"),
        ] {
            s.add("command", title, mode, Action::Mode(mode.into()), "");
        }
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
        let mut links: std::collections::BTreeMap<String, (String, String)> =
            std::collections::BTreeMap::from([(
                "gh".to_string(),
                (
                    "GitHub".into(),
                    "https://github.com/search?q={query}".into(),
                ),
            )]);
        if !demo {
            for (kw, title, url) in extensions::links(&config) {
                links.insert(kw, (title, url));
            }
            for line in text(&config.join("quicklinks.tsv"))
                .lines()
                .filter(|s| !s.trim_start().starts_with('#'))
            {
                let f: Vec<_> = line.split('\t').map(str::trim).collect();
                if let Some(kw) = f[0].strip_prefix('-') {
                    links.remove(kw);
                } else if f.len() >= 3 && !f[0].is_empty() {
                    links.insert(f[0].into(), (f[1].into(), f[2].into()));
                }
            }
            for line in text(&config.join("snippets.tsv")).lines() {
                if let [kw, name, _, body, ..] = line.split('\t').collect::<Vec<_>>().as_slice() {
                    s.add(
                        "snippet",
                        name,
                        kw,
                        Action::Copy(body.replace("\\n", "\n")),
                        kw,
                    );
                }
            }
        }
        for (kw, (title, template)) in links {
            if url::Url::parse(&template).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                s.add("quicklink", &title, &kw, Action::Open(template), &kw);
            }
        }
        s
    }
    fn add(&mut self, kind: &'static str, title: &str, detail: &str, action: Action, kw: &str) {
        let key = format!("{kind}:{detail}");
        let mut item = Item::new(&key, title);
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
    pub fn set_mode(&mut self, mode: &str) -> Result<(), String> {
        if !matches!(
            mode,
            "root"
                | "clipboard"
                | "quicklinks"
                | "snippets"
                | "emoji"
                | "file"
                | "app"
                | "calculator"
        ) {
            return Err("unsupported mode".into());
        }
        self.clips = if mode == "clipboard" && !self.demo {
            let mut h = clipboard::load(&self.home.join("share/clipboard.tsv"))?;
            h.prune(now(), 7_776_000, 2000, 536_870_912);
            Some(h)
        } else {
            None
        };
        self.mode = mode.into();
        Ok(())
    }
    pub fn search(&self, q: &str, limit: usize) -> Vec<Row> {
        let mut hits = vec![];
        let limit = if limit == 0 { 10 } else { limit.min(50) };
        if self.mode == "clipboard" {
            let Some(h) = &self.clips else { return hits };
            return h
                .search(
                    q,
                    now(),
                    chrono::Local::now().offset().local_minus_utc() as i64,
                )
                .into_iter()
                .filter_map(|i| {
                    let c = &h.items[i];
                    if c.text.is_empty() {
                        return None;
                    }
                    Some(Row {
                        title: c.text.chars().take(96).collect(),
                        kind: "clipboard",
                        key: String::new(),
                        detail: c.app.clone(),
                        action: Action::Copy(c.text.clone()),
                    })
                })
                .take(limit)
                .collect();
        }
        if matches!(self.mode.as_str(), "root" | "calculator")
            && let Some((kind, title, detail, value)) = answers::row(q)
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
        let (query, arg) = q
            .split_once(' ')
            .filter(|(kw, _)| {
                self.rows
                    .iter()
                    .any(|r| r.kind == "quicklink" && r.detail.eq_ignore_ascii_case(kw))
            })
            .unwrap_or((q, ""));
        let root = self.mode == "root";
        let kind = (!root).then(|| self.mode.trim_end_matches('s'));
        for i in self
            .index
            .search_scoped(query, &self.profile, now(), limit, kind)
        {
            if hits.len() == limit {
                break;
            }
            let mut row = self.rows[i].clone();
            if !root && self.mode.trim_end_matches('s') != row.kind {
                continue;
            }
            if row.kind == "quicklink"
                && let Action::Open(url) = &mut row.action
            {
                let encoded: String =
                    url::form_urlencoded::byte_serialize(arg.as_bytes()).collect();
                *url = url.replace("{query}", &encoded);
            }
            hits.push(row);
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
        if pin {
            self.profile.pin(key, 0)
        } else {
            self.profile.unpin(key)
        }
        if self.demo {
            return Ok(());
        }
        let dir = self.home.join("config");
        private_dir(&dir)
            .and_then(|_| save(&dir.join("overrides.tsv"), &self.profile.overrides_tsv()))
            .map_err(|e| e.to_string())
    }
}
