//! Countdown parsing, transitions and Switchblade V1 persistence.
mod alarm;
pub use alarm::{Alarm, Tick};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    path::Path,
};

const MAX: i64 = 86_400;
const SCALE: i64 = 100_000;
const HEADER: &str = "SWITCHBLADE_TIMERS_V1";
const PRESETS: [(i64, &str); 6] = [
    (300, "Quick"),
    (600, "Break"),
    (900, "Tea"),
    (1500, "Pomodoro"),
    (2700, "Focus"),
    (3600, "Hour"),
];

fn digits(s: &str) -> Option<(i64, &str)> {
    let len = s.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=5).contains(&len) {
        return None;
    }
    Some((s[..len].parse().ok()?, &s[len..]))
}
fn run(s: &str) -> Option<(i64, &str)> {
    let (n, mut tail) = digits(s)?;
    if let Some(rest) = tail.strip_prefix(':') {
        let (b, end) = digits(rest)?;
        if b >= 60 {
            return None;
        }
        let (total, end) = if let Some(rest) = end.strip_prefix(':') {
            let (c, end) = digits(rest)?;
            if c >= 60 {
                return None;
            }
            (n * 3600 + b * 60 + c, end)
        } else {
            (n * 60 + b, end)
        };
        if end.starts_with([':', '.']) {
            return None;
        }
        return Some((total * SCALE, end));
    }
    let mut scaled = n * SCALE;
    if let Some(rest) = tail.strip_prefix('.') {
        let (frac, after) = digits(rest)?;
        scaled += frac * (SCALE / 10i64.pow((rest.len() - after.len()) as u32));
        tail = after;
    }
    if tail.starts_with(['.', ':']) {
        return None;
    }
    let unit = tail.trim_start();
    let k = unit.bytes().take_while(u8::is_ascii_alphabetic).count();
    let end = &unit[k..];
    if unit.len() != tail.len() && !end.is_empty() && !end.starts_with(char::is_whitespace) {
        return Some((scaled * 60, tail));
    }
    let factor = match unit[..k].to_ascii_lowercase().as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "" | "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
        _ if unit.len() != tail.len() => return Some((scaled * 60, tail)),
        _ => return None,
    };
    Some((scaled * factor, end))
}
fn duration_spec(mut s: &str) -> Option<(i64, &str)> {
    let mut sum = 0;
    while s.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        let (part, rest) = run(s)?;
        sum += part;
        if sum > (MAX + 1) * SCALE {
            return None;
        }
        s = rest.trim_start();
    }
    let total = (sum + SCALE / 2) / SCALE;
    (1..=MAX).contains(&total).then_some((total, s))
}
/// Parse durations and the optional display label, allowing a bare span only inside Timers.
pub fn parse(q: &str, bare: bool) -> Option<(i64, &str)> {
    let q = q.trim();
    let (word, rest) = q.split_once(char::is_whitespace).unwrap_or((q, ""));
    let pomodoro = word.eq_ignore_ascii_case("pomodoro");
    let tail =
        if pomodoro || word.eq_ignore_ascii_case("timer") || word.eq_ignore_ascii_case("countdown")
        {
            rest.trim()
        } else if bare {
            q
        } else {
            return None;
        };
    let (secs, label) = duration_spec(tail).or_else(|| pomodoro.then_some((1500, tail)))?;
    let label = if pomodoro && label.is_empty() {
        "Pomodoro"
    } else {
        label
    };
    Some((secs, &label[..label.floor_char_boundary(40)]))
}

pub fn clock(secs: i64) -> String {
    let s = secs.max(0);
    let minsec = format!("{:02}:{:02}", s / 60 % 60, s % 60);
    if s >= 3600 {
        format!("{}:{minsec}", s / 3600)
    } else {
        minsec
    }
}
/// Compact timer duration shared by search previews and Root cards.
pub fn duration(s: i64) -> String {
    let mut parts = Vec::new();
    for (n, unit) in [(s / 3600, "h"), (s / 60 % 60, "m"), (s % 60, "s")] {
        if n > 0 {
            parts.push(format!("{n}{unit}"))
        }
    }
    if parts.is_empty() {
        "0s".to_owned()
    } else {
        parts.join(" ")
    }
}
/// Root requires an explicit keyword. The Timers mode accepts bare spans.
pub fn preview(q: &str, bare: bool) -> Option<(String, String, String)> {
    let (secs, label) = parse(q, bare)?;
    let dur = duration(secs);
    let title = if label.is_empty() {
        dur.clone()
    } else {
        format!("{dur} · {label}")
    };
    Some((
        title,
        "Chimes and notifies when done".into(),
        format!("timer {dur} {label}").trim_end().to_owned(),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    Paused,
    Done,
}
#[derive(Debug, PartialEq, Eq)]
struct Timer {
    id: u32,
    label: String,
    total: i64,
    started: i64,
    ends: i64,
    left: i64,
    state: State,
    notified: bool,
}
impl Timer {
    fn new(id: u32, total: i64, label: &str, now: i64) -> Self {
        let total = total.clamp(1, MAX);
        Self {
            id,
            label: if label.is_empty() { "Timer" } else { label }.into(),
            total,
            started: now,
            ends: now.saturating_add(total),
            left: total,
            state: State::Running,
            notified: false,
        }
    }
    fn tick(&mut self, now: i64) -> bool {
        if self.state == State::Running {
            self.left = self.ends.saturating_sub(now).max(0);
            if self.left == 0 {
                self.state = State::Done;
            }
        }
        let fired = self.state == State::Done && !self.notified;
        self.notified |= fired;
        fired
    }
    fn apply(&mut self, op: &str, delta: i64, now: i64) -> Result<(), String> {
        self.tick(now);
        match (op, self.state) {
            ("pause", State::Running) => self.state = State::Paused,
            ("resume", State::Paused) => {
                self.ends = now.saturating_add(self.left);
                self.notified = false;
                self.state = State::Running
            }
            ("reset", _) => {
                self.started = now;
                self.left = self.total;
                self.ends = now.saturating_add(self.total);
                self.state = State::Running;
                self.notified = false
            }
            ("add", State::Running | State::Paused) => {
                self.total = self.total.saturating_add(delta).max(1);
                self.left = self.left.saturating_add(delta).max(0);
                if self.state == State::Running {
                    self.ends = now.saturating_add(self.left)
                }
            }
            _ => return Err("invalid timer transition".into()),
        }
        self.tick(now);
        Ok(())
    }
    fn snapshot(&self) -> Value {
        let mut v = self.value();
        v["started_s"] = self.started.into();
        v
    }
    fn matches(&self, observed: &Value) -> bool {
        let current = self.snapshot();
        ["id", "started_s", "label", "total_s", "state", "ends_s"]
            .iter()
            .all(|&key| current[key] == observed[key])
            && (self.state == State::Running || current["left_s"] == observed["left_s"])
    }
    fn value(&self) -> Value {
        let state = match self.state {
            State::Running => "running",
            State::Paused => "paused",
            State::Done => "done",
        };
        json!({"id":self.id,"label":self.label,"total_s":self.total,"left_s":self.left,"clock":clock(self.left),"state":state,"ends_s":if self.state==State::Running{Some(self.ends)}else{None}})
    }
}
fn unescape(s: &str) -> String {
    let mut text = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            let decoded = match it.peek() {
                Some('t') => '\t',
                Some('r') => '\r',
                Some('n') => '\n',
                Some('\\') => '\\',
                _ => {
                    text.push(c);
                    continue;
                }
            };
            it.next();
            text.push(decoded);
        } else {
            text.push(c)
        }
    }
    text
}
#[derive(Default, Debug, PartialEq, Eq)]
struct Store {
    items: Vec<Timer>,
    selected: usize,
}
pub(crate) fn valid_profile(raw: &str) -> bool {
    Store::decode(raw, 0).is_some()
}
impl Store {
    fn widget(&self) -> Option<&Timer> {
        self.items.iter().min_by_key(|t| match t.state {
            State::Running => (0, t.ends),
            State::Paused => (1, 0),
            State::Done => (2, 0),
        })
    }
    fn view(&self) -> (usize, Vec<Value>) {
        (
            self.selected,
            self.items.iter().map(Timer::snapshot).collect(),
        )
    }

    fn encode(&self) -> String {
        use std::fmt::Write;
        let mut text = format!("{HEADER}\nS\t{}\n", self.selected);
        for t in &self.items {
            let label = t
                .label
                .replace('\\', "\\\\")
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t");
            writeln!(
                text,
                "{}\t{label}\t{}\t{}\t{}\t{}\t{}\t{}",
                t.id, t.total, t.started, t.ends, t.left, t.state as u8, t.notified as u8
            )
            .expect("string writes cannot fail");
        }
        text
    }
    fn decode(text: &str, now: i64) -> Option<Self> {
        let mut store = Self::default();
        let mut lines = text.lines();
        if !matches!(lines.next()?, HEADER | "KNIFE_TIMERS_V1") {
            return None;
        }
        let mut ids = std::collections::HashSet::new();
        for line in lines {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(v) = line.strip_prefix("S\t") {
                store.selected = v.parse().ok()?;
                continue;
            }
            let [id, label, total, start, end, left, state, notified]: [&str; 8] =
                line.split('\t').collect::<Vec<_>>().try_into().ok()?;
            let id = id.parse::<u32>().ok()?;
            if id == 0 || !ids.insert(id) {
                return None;
            }
            let mut t = Timer {
                id,
                label: if label.trim().is_empty() {
                    "Timer".into()
                } else {
                    unescape(label)
                },
                total: total.parse::<i64>().ok()?.max(1),
                started: start.parse().ok()?,
                ends: end.parse().ok()?,
                left: left.parse::<i64>().ok()?.max(0),
                state: match state {
                    "0" => State::Running,
                    "1" => State::Paused,
                    "2" => State::Done,
                    _ => return None,
                },
                notified: match notified {
                    "0" => false,
                    "1" => true,
                    _ => return None,
                },
            };
            // Deadlines that elapsed while the app was closed are stale.
            t.tick(now);
            store.items.push(t);
        }
        store.selected = store.selected.min(store.items.len().saturating_sub(1));
        Some(store)
    }
    fn execute(&mut self, args: &[String], now: i64) -> Result<Value, String> {
        let verb = args.first().map_or("list", String::as_str);
        let rest = args.get(1..).unwrap_or_default();
        let selected = self.items.get(self.selected).map(|t| t.id);
        match (verb, rest) {
            ("list", []) => {}
            ("clear-done", []) => self.items.retain(|t| t.state != State::Done),
            ("pause" | "resume" | "reset" | "remove", [_]) | ("add", [_, _]) => {
                let id = rest[0].parse::<u32>().map_err(|_| "invalid timer id")?;
                let i = self
                    .items
                    .iter()
                    .position(|t| t.id == id)
                    .ok_or("unknown timer id")?;
                if verb == "remove" {
                    self.items.remove(i);
                } else {
                    let delta = if verb == "add" {
                        rest[1]
                            .parse::<i32>()
                            .map_err(|_| "expected a signed delta in seconds")?
                            as i64
                    } else {
                        0
                    };
                    self.items[i].apply(verb, delta, now)?;
                    return Ok(self.items[i].value());
                }
            }
            _ => {
                let query = if verb == "start" { rest } else { args }.join(" ");
                let (secs, label) =
                    parse(&query, true).ok_or("expected a duration from 1 second to 24 hours")?;
                let id = self
                    .items
                    .iter()
                    .map(|t| t.id)
                    .max()
                    .unwrap_or_default()
                    .checked_add(1)
                    .ok_or("no available timer id")?;
                let timer = Timer::new(id, secs, label, now);
                let result = timer.value();
                self.selected = self.items.len();
                self.items.push(timer);
                return Ok(result);
            }
        }
        self.selected = self
            .items
            .iter()
            .position(|t| Some(t.id) == selected)
            .unwrap_or_else(|| self.selected.min(self.items.len().saturating_sub(1)));
        Ok(Value::Array(self.items.iter().map(Timer::value).collect()))
    }
}

/// An isolated, non-persistent timer session that uses the same transitions as the CLI.
#[derive(Default)]
pub struct DemoTimers(Store);

impl DemoTimers {
    pub fn execute(&mut self, args: &[String], now: i64) -> Result<Value, String> {
        if args == ["presets"] {
            return Ok(presets());
        }
        for item in &mut self.0.items {
            item.tick(now);
        }
        self.0.execute(args, now)
    }
}

pub fn presets() -> Value {
    Value::Array(
        PRESETS
            .iter()
            .map(|(s, label)| json!({"label":label,"total_s":s}))
            .collect(),
    )
}

/// Read one atomically published snapshot without creating a profile.
fn load(path: &Path, now: i64) -> Result<Store, String> {
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() || meta.len() > 1 << 20 {
        return Err("Invalid timer profile. Contents preserved.".into());
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Store::decode(&raw, now).ok_or_else(|| "invalid timers file, contents preserved".into())
}

/// The selected index and rows originate from the same revision.
pub fn view(root: &Path) -> Result<(usize, Vec<Value>), String> {
    Ok(load(&root.join("timers.tsv"), crate::now())?.view())
}

/// The strip prioritizes the nearest running deadline over paused and completed timers.
pub fn dashboard(root: &Path) -> Option<Value> {
    Some(
        load(&root.join("timers.tsv"), crate::now())
            .ok()?
            .widget()?
            .snapshot(),
    )
}

pub fn cli(args: &[String], root: &Path) -> Result<String, String> {
    if args.len() == 1 && args[0] == "presets" {
        return Ok(presets().to_string());
    }
    Ok(transaction(args, root, None)?.to_string())
}

/// UI operations never wait on a busy CLI writer. The observed timer must still
/// identify the same action target after acquiring the writer lock.
pub fn interact(args: &[String], root: &Path, rows: &[Value]) -> Result<Value, String> {
    transaction(args, root, Some(rows))
}

fn transaction(args: &[String], root: &Path, observed: Option<&[Value]>) -> Result<Value, String> {
    crate::private_dir(root).map_err(|e| e.to_string())?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("timers.lock"))
        .map_err(|e| e.to_string())?;
    if observed.is_some() {
        lock.try_lock().map_err(|_| "Timers are busy. Try again.")?;
    } else {
        lock.lock().map_err(|e| e.to_string())?;
    }
    let path = root.join("timers.tsv");
    let now = crate::now();
    let mut store = load(&path, now)?;
    if let Some(rows) = observed {
        let unchanged = match args.first().map(String::as_str) {
            Some("start") => true,
            Some("clear-done") => {
                let mut old = rows.iter().filter(|r| r["state"] == "done");
                store
                    .items
                    .iter()
                    .filter(|t| t.state == State::Done)
                    .all(|t| old.next().is_some_and(|v| t.matches(v)))
                    && old.next().is_none()
            }
            Some("pause" | "resume" | "reset" | "add" | "remove") => args
                .get(1)
                .and_then(|s| s.parse::<u32>().ok())
                .is_some_and(|id| {
                    store
                        .items
                        .iter()
                        .find(|t| t.id == id)
                        .zip(rows.iter().find(|r| r["id"] == id))
                        .is_some_and(|(t, v)| t.matches(v))
                }),
            _ => false,
        };
        if !unchanged {
            return Err("Timer changed. Review the current list.".into());
        }
    }
    let result = store.execute(args, now)?;
    if !args.is_empty() && args[0] != "list" {
        let raw = store.encode();
        if raw.len() > 1 << 20 {
            return Err("Timer profile is full. Remove unused timers.".into());
        }
        crate::save(&path, &raw).map_err(|e| e.to_string())?
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn root_and_bare() {
        for (q, seconds, label) in [
            ("timer 12m pasta", 720, "pasta"),
            ("countdown 10m tea", 600, "tea"),
            ("timer 1h30m laundry", 5400, "laundry"),
            ("timer 1:30", 90, ""),
            ("timer 1:02:03", 3723, ""),
            ("timer 25", 1500, ""),
            ("POMODORO", 1500, "Pomodoro"),
            ("pomodoro 40m deep", 2400, "deep"),
            ("timer 1 hr 15 mins pasta", 4500, "pasta"),
            ("timer 1.5 hours", 5400, ""),
            ("timer 0.5m tea", 30, "tea"),
            ("timer 5 m2", 300, "m2"),
            ("timer 24h", 86400, ""),
        ] {
            assert_eq!(parse(q, false), Some((seconds, label)), "{q}");
            let (_, _, copy) = preview(q, false).unwrap();
            assert_eq!(parse(&copy, false), Some((seconds, label)), "{copy}")
        }
        for q in [
            "5m pasta",
            "timer",
            "timer 0s",
            "timer 25h",
            "timer 1.h",
            "timer 1.5.2h",
            "timer 1:60",
            "timer 999999s",
        ] {
            assert_eq!(parse(q, false), None)
        }
        assert_eq!(parse("5m pasta", true), Some((300, "pasta")));
        assert_eq!(clock(3723), "1:02:03");
        assert_eq!(clock(-1), "00:00");
    }
    #[test]
    fn freeze_resume_expire_once() {
        let mut t = Timer::new(1, 600, "tea", 1000);
        t.apply("pause", 0, 1300).unwrap();
        assert!(!t.tick(9000));
        assert_eq!(t.left, 300);
        t.apply("add", 60, 9000).unwrap();
        t.apply("resume", 0, 9000).unwrap();
        assert_eq!(t.ends, 9360);
        assert!(t.tick(9360));
        assert!(!t.tick(9361));
        t.apply("reset", 0, 9400).unwrap();
        assert_eq!(t.left, 660);
        assert!(!t.notified);
    }
    #[test]
    fn roundtrip_and_reopen() {
        let s = Store {
            items: vec![Timer::new(1, 10, "A\tB\n🌱\\", 10)],
            selected: 0,
        };
        assert_eq!(Store::decode(&s.encode(), 10), Some(s));
        let mut reopened = Store::decode(
            "SWITCHBLADE_TIMERS_V1\nS\t0\n1\ttea\t10\t10\t20\t10\t0\t0\n",
            30,
        )
        .unwrap();
        assert_eq!(reopened.items[0].state, State::Done);
        assert!(!reopened.items[0].tick(31));
        assert!(Store::decode("unknown", 0).is_none());
    }
    #[test]
    fn cli_persists_across_calls() {
        let root = std::env::temp_dir().join(format!("silex-timers-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let call = |args: &[&str]| -> Value {
            let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            serde_json::from_str(&cli(&args, &root).unwrap()).unwrap()
        };
        assert_eq!(call(&["start", "25m", "tea"])["id"], 1);
        assert_eq!(call(&["pause", "1"])["state"], "paused");
        assert_eq!(call(&["add", "1", "60"])["total_s"], 1560);
        assert_eq!(call(&["resume", "1"])["state"], "running");
        assert_eq!(call(&["list"])[0]["label"], "tea");
        assert_eq!(call(&["remove", "1"]), json!([]));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn demo_uses_injected_clock_and_persisted_transitions() {
        let mut session = DemoTimers::default();
        let mut run = |args: &[&str], time| {
            session
                .execute(
                    &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                    time,
                )
                .unwrap()
        };
        assert_eq!(run(&["presets"], 1).as_array().unwrap().len(), 6);
        assert_eq!(run(&["start", "10s", "test"], 1)["left_s"], 10);
        assert_eq!(run(&["pause", "1"], 3)["left_s"], 8);
        assert_eq!(run(&["add", "1", "-3"], 50)["left_s"], 5);
        assert_eq!(run(&["resume", "1"], 60)["ends_s"], 65);
        assert_eq!(run(&["list"], 65)[0]["state"], "done");
        assert_eq!(run(&["reset", "1"], 70)["left_s"], 7);
        assert_eq!(run(&["clear-done"], 80), json!([]));
    }
}

#[test]
fn dashboard_prefers_first_soonest_then_paused_then_done() {
    let mut store = Store::default();
    for (id, duration) in [(1, 1), (2, 300), (3, 60), (4, 60)] {
        let mut t = Timer::new(id, duration, "Timer", 0);
        t.tick(10);
        store.items.push(t);
    }
    assert_eq!(store.widget().unwrap().id, 3);
    store.items[2].apply("pause", 0, 12).unwrap();
    assert_eq!(store.widget().unwrap().id, 4);
    for item in &mut store.items {
        item.tick(400);
    }
    assert_eq!(store.widget().unwrap().id, 3);
    store.items.remove(2);
    assert_eq!(store.widget().unwrap().id, 1);
}

#[test]
fn ui_reads_without_creating_and_refuses_reused_or_busy_records() {
    let root = std::env::temp_dir().join(format!("silex-timers-ui-{}", std::process::id()));
    assert!(!root.exists());
    assert!(view(&root).unwrap().1.is_empty());
    assert!(!root.exists());
    let start = |text: &str| interact(&["start".into(), text.into()], &root, &[]).unwrap();
    start("10m Tea");
    start("12m Pasta");
    let (selected, old) = view(&root).unwrap();
    assert_eq!(selected, 1);
    let remove = ["remove".into(), "2".into()];
    interact(&remove, &root, &old).unwrap();
    assert_eq!(start("15m Rice")["id"], 2);
    assert!(interact(&remove, &root, &old).is_err());
    let (_, new) = view(&root).unwrap();
    assert_eq!(new[1]["label"], "Rice");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join("timers.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert!(interact(&remove, &root, &new).is_err());
    drop(lock);
    assert!(interact(&remove, &root, &new).is_ok());
    fs::remove_dir_all(root).unwrap();
}
