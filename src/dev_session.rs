//! Named, opt-in sessions for the synthetic launcher. Never runs an action.
mod control;
use crate::Launcher;
pub use control::Scene;
use serde_json::{Value, json};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::PathBuf,
    time::{Duration, Instant},
};

const LIMIT: usize = 16 * 1024;
pub const DELAY: Duration = Duration::from_millis(100);
pub const FILTERS: [&str; 5] = ["all", "pinned", "links", "code", "images"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub mode: String,
    pub files: bool,
    pub filter: usize,
    pub query: String,
    /// Byte index in UTF-8, even on platforms that use character indexes.
    pub cursor: usize,
    pub selected: usize,
    pub scroll: i64,
    pub knobs: bool,
    pub visible: bool,
    pub height: u32,
    /// Hundredths of a logical point.
    pub origin: Option<(i64, i64)>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            mode: "root".into(),
            files: false,
            filter: 0,
            query: String::new(),
            cursor: 0,
            selected: 0,
            scroll: 0,
            knobs: false,
            visible: true,
            height: 460,
            origin: None,
        }
    }
}
fn unescape(s: &str) -> String {
    let mut it = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = it.next() {
        if c == '\\'
            && let Some(next) = it.next_if(|c| matches!(c, '\\' | 't' | 'r' | 'n'))
        {
            out.push(match next {
                't' => '\t',
                'r' => '\r',
                'n' => '\n',
                _ => '\\',
            });
        } else {
            out.push(c)
        }
    }
    out
}
fn points(n: i64) -> String {
    format!("{:.2}", n as f64 / 100.)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn centi(s: &str) -> Option<i64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.abs() <= 1_000_000.)
        .map(|v| (v * 100.).round() as i64)
}
impl Snapshot {
    pub fn encode(&self) -> String {
        let scope = if self.files { "files" } else { "root" };
        let query = self
            .query
            .replace('\\', "\\\\")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t");
        let mut out = format!(
            "v\t1\nmode\t{}\nscope\t{scope}\nclip_filter\t{}\nquery\t{query}\nquery_cursor\t{}\nselected\t{}\nscroll_y\t{}\nknobs_open\t{}\nvisible\t{}\npanel_h\t{}\n",
            self.mode,
            FILTERS.get(self.filter).unwrap_or(&"all"),
            self.query.floor_char_boundary(self.cursor),
            self.selected,
            points(self.scroll),
            u8::from(self.knobs),
            u8::from(self.visible),
            self.height.clamp(56, 460)
        );
        if let Some((x, y)) = self.origin {
            out.push_str(&format!("win_x\t{}\nwin_y\t{}\n", points(x), points(y)));
        }
        out
    }
    pub fn decode(raw: &str) -> Option<Self> {
        if raw.len() > LIMIT || !raw.lines().any(|line| line == "v\t1") {
            return None;
        }
        let mut s = Self::default();
        let (mut x, mut y) = (None, None);
        for (k, v) in raw.lines().filter_map(|l| l.split_once('\t')) {
            let t = v.trim();
            match k {
                "v" if t != "1" => return None,
                "mode" => s.mode = t.into(),
                "scope" => s.files = t.eq_ignore_ascii_case("files"),
                "clip_filter" => {
                    s.filter = FILTERS
                        .iter()
                        .position(|f| t.eq_ignore_ascii_case(f))
                        .unwrap_or_default()
                }
                "query" => s.query = unescape(v),
                "query_cursor" => s.cursor = t.parse().unwrap_or_default(),
                "selected" => s.selected = t.parse().unwrap_or_default(),
                "scroll_y" => s.scroll = centi(v).unwrap_or_default().max(0),
                "knobs_open" => s.knobs = matches!(t, "1" | "true"),
                "visible" => s.visible = !matches!(t, "0" | "false"),
                "panel_h" => s.height = t.parse::<u32>().unwrap_or(460).clamp(56, 460),
                "win_x" => x = centi(v),
                "win_y" => y = centi(v),
                _ => {}
            }
        }
        s.origin = x.zip(y);
        s.cursor = s.query.floor_char_boundary(s.cursor);
        Some(s)
    }
    pub fn enter(&self, app: &mut Launcher) -> Result<(), String> {
        if !app.demo {
            return Err("session requires --demo".into());
        }
        app.set_mode(if self.mode == "root" && self.files {
            "file"
        } else {
            &self.mode
        })
    }
    // Store only ordinary demo search terms. Never persist URLs, paths,
    // command lines, opaque identifiers or private panel input.
    fn sanitize(&mut self) {
        let q = self.query.to_lowercase();
        if !matches!(
            self.mode.as_str(),
            "root" | "file" | "app" | "emoji" | "calculator" | "clipboard"
        ) || q.len() > 512
            || q.chars()
                .any(|c| !c.is_alphanumeric() && !" ⌘+-*()".contains(c))
            || q.split_whitespace().any(|word| word.len() > 32)
            || q.chars().filter(char::is_ascii_digit).count() >= 6
            || [
                "secret",
                "password",
                "token",
                "bearer",
                "api key",
                "private key",
            ]
            .iter()
            .any(|tag| q.contains(tag))
        {
            self.query.clear();
        }
        self.cursor = self.query.floor_char_boundary(self.cursor);
    }
}

pub struct Session {
    path: PathBuf,
    pub initial: Snapshot,
    pending: Option<(Snapshot, Instant)>,
}
impl Session {
    pub fn open(app: &Launcher, name: &str) -> Result<Self, String> {
        if !app.demo {
            return Err("session requires --demo".into());
        }
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(
                "expected a short session name using ASCII letters, digits, underscores or hyphens"
                    .into(),
            );
        }
        let dir = app.home.join("dev-sessions");
        crate::private_dir(&dir).map_err(|_| "cannot create session directory")?;
        if dir.is_symlink() {
            return Err("invalid session directory".into());
        }
        let path = dir.join(format!("session-{name}.tsv"));
        let mut initial = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Snapshot::default(),
            Ok(meta) if meta.is_file() && meta.len() <= LIMIT as u64 => {
                let mut raw = String::new();
                fs::File::open(&path)
                    .and_then(|f| f.take(LIMIT as u64 + 1).read_to_string(&mut raw))
                    .map_err(|_| "cannot read session")?;
                Snapshot::decode(&raw).ok_or("invalid session")?
            }
            _ => return Err("invalid session file".into()),
        };
        initial.sanitize();
        Ok(Self {
            path,
            initial,
            pending: None,
        })
    }
    /// Return the time until the next save so a sleeping event loop can wake.
    pub fn tick(&mut self, mut state: Snapshot, now: Instant) -> Result<Option<Duration>, String> {
        state.sanitize();
        if state == self.initial {
            self.pending = None;
            return Ok(None);
        }
        if self.pending.as_ref().is_none_or(|(s, _)| s != &state) {
            self.pending = Some((state, now + DELAY));
        }
        if let Some((_, due)) = &self.pending
            && *due > now
        {
            return Ok(Some(*due - now));
        }
        self.flush()?;
        Ok(None)
    }
    fn flush(&mut self) -> Result<(), String> {
        if let Some((state, _)) = &self.pending {
            crate::save(&self.path, &state.encode()).map_err(|_| "cannot save session")?;
            self.initial = state.clone();
            self.pending = None;
        }
        Ok(())
    }
    pub fn command(mut self, app: &mut Launcher, args: &[String]) -> Result<Value, String> {
        let mut state = self.initial.clone();
        match args {
            [op] if op == "inspect" => {}
            [op] if op == "clear" => {
                if !app.demo {
                    return Err("session requires --demo".into());
                }
                match fs::remove_file(&self.path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(_) => return Err("cannot clear session".into()),
                }
                return Ok(json!({"cleared":true}));
            }
            [op, mode, query, tail @ ..] if op == "set" && tail.len() <= 2 => {
                state.mode = mode.clone();
                state.files = mode == "file";
                state.query = query.clone();
                state.cursor = tail
                    .first()
                    .map(|s| s.parse())
                    .transpose()
                    .map_err(|_| "invalid cursor")?
                    .unwrap_or(query.len());
                state.selected = tail
                    .get(1)
                    .map(|s| s.parse())
                    .transpose()
                    .map_err(|_| "invalid selection")?
                    .unwrap_or_default();
                state.scroll = 0;
                state.sanitize();
                if state.query != *query {
                    return Err("expected a synthetic search term".into());
                }
            }
            _ => {
                return Err(
                    "expected inspect, clear or set MODE QUERY [BYTE_CURSOR [SELECTED]]".into(),
                );
            }
        }
        state.enter(app)?;
        let count = app.search(&state.query, 50).len();
        if state.mode != "clipboard" {
            state.selected = state.selected.min(count.saturating_sub(1));
        }
        if args[0] == "set" {
            self.pending = Some((state.clone(), Instant::now()));
            self.flush()?;
        }
        Ok(
            json!({"mode":app.mode,"query_bytes":state.query.len(),"query_cursor":state.cursor,"selected":state.selected,"panel_h":state.height,"has_origin":state.origin.is_some(),"catalog_rows":count}),
        )
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if self.flush().is_err() {
            eprintln!("silex: cannot flush development session");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(name: &str) -> Launcher {
        let dir = std::env::temp_dir().join(format!("silex-session-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Launcher::new(dir, true)
    }
    #[test]
    fn tsv_roundtrip_and_boundary_repair() {
        let orig = Snapshot {
            mode: "clipboard".into(),
            files: true,
            filter: 2,
            query: "tab\there\nline2\\end ⌘".into(),
            cursor: 18,
            selected: 4,
            scroll: 18425,
            knobs: true,
            visible: false,
            height: 312,
            origin: Some((-42050, 61575)),
        };
        assert_eq!(Snapshot::decode(&orig.encode()), Some(orig));
        let snap = Snapshot::decode(
            "v\t1\r\nmode\ttimers\nquery\t⌘\nquery_cursor\t2\npanel_h\t9999\nwin_x\t5\n",
        )
        .unwrap();
        assert_eq!(snap.cursor, 0);
        assert_eq!(snap.height, 460);
        assert!(snap.origin.is_none());
        assert_eq!(unescape("x\\z\\"), "x\\z\\");
        for bad in ["", " \n", "v\t2\n", "query\tabc"] {
            assert!(Snapshot::decode(bad).is_none());
        }
    }
    #[test]
    fn debounce_cancel_drop_and_isolation() {
        let a = app("time");
        let mut s = Session::open(&a, "one").unwrap();
        let t = Instant::now();
        let mut snap = Snapshot {
            query: "⌘".into(),
            cursor: 2,
            ..Default::default()
        };
        assert_eq!(s.tick(snap.clone(), t).unwrap(), Some(DELAY));
        assert_eq!(s.tick(Snapshot::default(), t + DELAY).unwrap(), None);
        assert!(!s.path.exists());
        s.tick(snap.clone(), t + DELAY).unwrap();
        snap.query = "⌘k".into();
        s.tick(snap.clone(), t + DELAY * 2).unwrap();
        assert!(!s.path.exists());
        s.tick(snap.clone(), t + DELAY * 3).unwrap();
        assert_eq!(Session::open(&a, "one").unwrap().initial.cursor, 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&s.path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        snap.query = "Notes".into();
        s.tick(snap, t + DELAY * 4).unwrap();
        drop(s);
        assert_eq!(Session::open(&a, "one").unwrap().initial.query, "Notes");
        assert_eq!(
            Session::open(&a, "two").unwrap().initial,
            Snapshot::default()
        );
        fs::remove_dir_all(a.home).unwrap();
    }
    #[test]
    fn synthetic_only_and_private_metadata() {
        let mut a = app("cli");
        let apps: Vec<_> = a
            .preference_rows()
            .iter()
            .filter(|r| r.kind == "app")
            .collect();
        assert!(apps.len() >= 6 && apps.iter().all(|r| !r.detail.contains(['/', '\\'])));
        for name in ["", "../bad", "a.b", "x/y", "x\\y"] {
            assert!(Session::open(&a, name).is_err());
        }
        let run = |a: &mut Launcher, args: &[&str]| {
            Session::open(a, "cli")
                .unwrap()
                .command(a, &args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        };
        for term in ["https://example.org", "secret", "token", "123456", "a/b"] {
            assert!(run(&mut a, &["set", "root", term]).is_err());
        }
        let r = run(&mut a, &["set", "root", "Notes", "2", "999"]).unwrap();
        assert_eq!(r["query_cursor"], 2);
        assert!(r["selected"].as_u64().unwrap() < r["catalog_rows"].as_u64().unwrap());
        assert!(!r.to_string().contains("Notes"));
        assert_eq!(r, run(&mut a, &["inspect"]).unwrap());
        run(&mut a, &["clear"]).unwrap();
        assert_eq!(
            Session::open(&a, "cli").unwrap().initial,
            Snapshot::default()
        );
        a.demo = false;
        assert!(Session::open(&a, "cli").is_err());
        fs::remove_dir_all(a.home).unwrap();
    }
}
