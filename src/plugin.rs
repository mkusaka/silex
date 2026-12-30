//! Interactive, local Switchblade plugin ABI v1 host.
//! Clipboard and toast requests are previews. No OS side effects are granted.
pub mod logs;
mod trap;
pub use trap::TrapHistory;
#[path = "plugin_http.rs"]
mod network;
#[path = "plugin_stream.rs"]
mod stream;
#[path = "plugin_style.rs"]
mod style;
use minicbor::{Decoder, Encoder};
use serde_json::{Value as Json, json};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::Path,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use wasmi::{
    Caller, Config, Engine, Error, ExternType, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, core::ValType,
};

#[cfg(test)]
mod sdk_choices;
#[cfg(test)]
mod sdk_store;

const PAYLOAD: usize = 4 * 1024 * 1024;
const EVENT: u64 = 5_000_000;
const VIEW: u64 = 2_000_000;
type Wasm<T> = Result<T, Error>;

struct Pack {
    slug: String,
    version: String,
    wasm: String,
    commands: Vec<(String, String)>,
    styles: std::collections::BTreeMap<String, style::Style>,
    style: style::Style,
    mb: usize,
    copy: bool,
    selection: bool,
    domains: Vec<String>,
    review: bool,
    schemes: Vec<String>,
    clipboard: Option<String>,
    notify: bool,
    requests_store: bool,
    root_grant: Option<Storage>,
    storage: Option<Storage>,
}

fn id(s: &str) -> bool {
    let alnum = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    s.bytes().next().is_some_and(alnum) && s.bytes().all(|b| alnum(b) || matches!(b, b'-' | b'_'))
}
/// Presentation values captured before transferring work to the WASM thread.
#[derive(Clone, Copy, Default)]
pub struct Environment {
    pub light: bool,
    pub reduced_motion: bool,
}

impl Environment {
    fn encode(self, e: &mut Encoder<Vec<u8>>) {
        e.map(2 + u64::from(self.reduced_motion))
            .unwrap()
            .str("p")
            .unwrap()
            .str(std::env::consts::OS)
            .unwrap()
            .str("th")
            .unwrap()
            .str(if self.light { "light" } else { "dark" })
            .unwrap();
        if self.reduced_motion {
            e.str("rm").unwrap().bool(true).unwrap();
        }
    }
}

impl Pack {
    fn parse(raw: &str) -> Result<Self, String> {
        use toml::Value;
        let m = toml::from_str::<Value>(raw).map_err(|_| "invalid manifest TOML")?;
        if m.get("schema").and_then(Value::as_integer) != Some(2)
            || m.get("abi").and_then(Value::as_integer) != Some(1)
        {
            return Err("expected schema 2, ABI 1".into());
        }
        let text = |key: &str| {
            m.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let slug = crate::extensions::manifest_slug(&m)
            .unwrap_or_default()
            .to_owned();
        let version = text("version");
        let wasm = text("wasm");
        if !id(&slug)
            || !wasm.ends_with(".wasm")
            || wasm.contains(['/', '\\', ':'])
            || wasm.starts_with('.')
        {
            return Err("expected plugin slug and local wasm filename".into());
        }
        let mut mb = 16;
        if let Some(b) = m.get("budget") {
            let b = b.as_table().ok_or("invalid budget")?;
            if let Some(n) = b.get("memory_mb") {
                mb = n
                    .as_integer()
                    .filter(|n| (16..=64).contains(n))
                    .ok_or("expected 16 to 64 MiB")? as usize;
            }
        }
        let caps = m.get("capabilities");
        let copy = matches!(
            caps.and_then(|c| c.get("clipboard"))
                .and_then(Value::as_str),
            Some("write" | "read_write")
        );
        let notify = caps.and_then(|c| c.get("notify")).and_then(Value::as_bool) == Some(true);
        let style = style::Style::default().inherit(&m);
        let mut styles = std::collections::BTreeMap::new();
        let mut commands = Vec::new();
        if let Some(list) = m.get("commands") {
            for c in list.as_array().ok_or("expected command array")? {
                let name = crate::extensions::command_name(c)
                    .filter(|s| id(s))
                    .ok_or("invalid command name")?;
                let mode = c.get("mode").and_then(Value::as_str).unwrap_or("view");
                if !matches!(mode, "view" | "no-view" | "inline")
                    || commands.iter().any(|(n, _)| n == name)
                {
                    return Err("invalid command mode or duplicate command".into());
                }
                styles.insert(name.to_owned(), style.inherit(c));
                commands.push((name.to_owned(), mode.to_owned()));
            }
        }
        if let Some(widgets) = m.get("widgets") {
            for w in widgets.as_array().ok_or("expected widgets array")? {
                let name = w
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| id(n))
                    .ok_or("invalid widget name")?;
                if commands.iter().any(|(n, _)| n == name) {
                    return Err("duplicate widget name".into());
                }
                styles.insert(name.to_owned(), style.inherit(w));
                commands.push((name.to_owned(), "widget".to_owned()));
            }
        }
        if commands.is_empty() {
            return Err("no commands or widgets".into());
        }
        Ok(Self {
            slug,
            version,
            wasm,
            mb,
            commands,
            styles,
            style,
            copy,
            selection: caps
                .and_then(|c| c.get("selection"))
                .and_then(Value::as_bool)
                == Some(true),
            review: false,
            domains: caps
                .and_then(|c| c.get("http"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_ascii_lowercase)
                .collect(),
            schemes: caps
                .and_then(|c| c.get("open"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_ascii_lowercase)
                .collect(),
            clipboard: matches!(
                caps.and_then(|c| c.get("clipboard"))
                    .and_then(Value::as_str),
                Some("read" | "read_write")
            )
            .then(String::new),
            notify,
            root_grant: None,
            requests_store: caps.and_then(|c| c.get("store")).and_then(Value::as_bool)
                == Some(true),
            storage: None,
        })
    }

    fn input(&self, command: &str, arg: &str) -> Result<Init, String> {
        self.input_for(command, arg, Environment::default(), None, None)
    }

    fn input_for(
        &self,
        command: &str,
        arg: &str,
        environment: Environment,
        prior: Option<trap::Info>,
        selection: Option<&str>,
    ) -> Result<Init, String> {
        let mode = &self
            .commands
            .iter()
            .find(|(name, _)| name == command)
            .ok_or("unknown plugin command")?
            .1;
        let trigger = match mode.as_str() {
            "inline" => "inline",
            "widget" => "widget",
            _ => "cmd",
        };
        let clock = TurnClock::sample();
        let mut e = Encoder::new(Vec::new());
        let selection = selection.filter(|s| !s.is_empty());
        if selection.is_some() && (!self.selection || trigger != "cmd") {
            return Err("selection requires a foreground command with selection permission".into());
        }
        e.map(5 + u64::from(prior.is_some()) + u64::from(selection.is_some()))
            .unwrap()
            .str("tr")
            .unwrap()
            .map(3)
            .unwrap()
            .str("t")
            .unwrap()
            .str(trigger)
            .unwrap()
            .str("n")
            .unwrap()
            .str(command)
            .unwrap()
            .str("a")
            .unwrap()
            .str(arg)
            .unwrap()
            .str("pl")
            .unwrap()
            .map(2)
            .unwrap()
            .str("s")
            .unwrap()
            .str(&self.slug)
            .unwrap()
            .str("v")
            .unwrap()
            .str(&self.version)
            .unwrap()
            .str("env")
            .unwrap();
        environment.encode(&mut e);
        clock.encode(&mut e);
        if let Some(text) = selection {
            e.str("sel").unwrap().str(text).unwrap();
        }
        if let Some(info) = prior {
            info.encode(&mut e);
        }
        let bytes = e.into_writer();
        if bytes.len() > PAYLOAD {
            return Err("oversized plugin input".into());
        }
        Ok(Init { bytes, clock })
    }
}

// A session can outlive removal and reinstallation of identical bytes.
// Check the installation directory while holding the same lock as removal.
#[derive(Clone)]
struct Origin {
    home: std::path::PathBuf,
    dir: std::path::PathBuf,
    metadata: fs::Metadata,
    generation: Option<u64>,
}

impl Origin {
    fn current(&self) -> bool {
        let Some(id) = self.dir.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        let config = self.home.join("config");
        if crate::extensions::lifecycle::generation(&config, id) != Ok(self.generation) {
            return false;
        }
        for root in [config.join("extensions"), config.join("plugins")] {
            let candidate = root.join(id);
            if candidate == self.dir {
                break;
            }
            if root.symlink_metadata().is_ok_and(|m| m.is_dir())
                && candidate.symlink_metadata().is_ok_and(|m| m.is_dir())
            {
                return false;
            }
        }
        let Ok(now) = self.dir.symlink_metadata() else {
            return false;
        };
        if !now.is_dir() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            now.dev() == self.metadata.dev() && now.ino() == self.metadata.ino()
        }
        #[cfg(not(unix))]
        {
            self.metadata
                .created()
                .is_ok_and(|created| now.created().ok() == Some(created))
        }
    }

    fn guard(&self) -> KvResult<File> {
        let id = self
            .dir
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("denied")?;
        let config = self.home.join("config");
        if !config.exists() {
            if !self.current() {
                return Err("denied");
            }
            crate::private_dir(&config).map_err(|_| "io")?;
        }
        let file = crate::extensions::lifecycle::guard(&config, id).map_err(|_| "conflict")?;
        self.current().then_some(file).ok_or("denied")
    }
}

/// Access is scoped to the exact bytes the user approved, including the manifest.
#[derive(Clone)]
pub struct Storage {
    origin: Option<Origin>,
    root: std::path::PathBuf,
    fingerprint: String,
}
type KvResult<T> = Result<T, &'static str>;
const INVALID: &str = "invalid_input";
const MAX_ENTRIES: usize = 65536;
#[derive(Default)]
struct Snapshot {
    rev: u64,
    rows: std::collections::BTreeMap<String, Vec<u8>>,
}
impl Snapshot {
    fn usage(&self) -> usize {
        self.rows.iter().map(|(k, v)| k.len() + v.len()).sum()
    }
    fn apply(&mut self, op: i32, payload: &[u8]) -> KvResult<Vec<u8>> {
        let mut d = Decoder::new(payload);
        let mut e = Encoder::new(Vec::new());
        let mut key = None;
        let mut prefix = "";
        let mut after = "";
        let mut limit = None;
        let mut revision = None;
        let mut ops = None;
        for _ in 0..pairs(&mut d).map_err(|_| INVALID)? {
            match d.str().map_err(|_| INVALID)? {
                "k" => key = Some(d.str().map_err(|_| INVALID)?),
                "p" => prefix = d.str().map_err(|_| INVALID)?,
                "a" => after = d.str().map_err(|_| INVALID)?,
                "l" => limit = Some(d.u32().map_err(|_| INVALID)?.min(512)),
                "r" => revision = Some(d.u64().map_err(|_| INVALID)?),
                "o" => {
                    let count = d
                        .array()
                        .ok()
                        .flatten()
                        .filter(|&n| n <= MAX_ENTRIES as u64)
                        .ok_or(INVALID)?;
                    let mut batch = Vec::new();
                    for _ in 0..count {
                        let mut name = None;
                        let mut value = None;
                        for _ in 0..pairs(&mut d).map_err(|_| INVALID)? {
                            match d.str().map_err(|_| INVALID)? {
                                "k" => name = Some(d.str().map_err(|_| INVALID)?),
                                "v" => value = Some(d.bytes().map_err(|_| INVALID)?),
                                _ => skip(&mut d).map_err(|_| INVALID)?,
                            }
                        }
                        batch.push((
                            name.filter(|s| (1..=1024).contains(&s.len()))
                                .ok_or(INVALID)?,
                            value,
                        ));
                    }
                    ops = Some(batch)
                }
                _ => skip(&mut d).map_err(|_| INVALID)?,
            }
        }
        if d.position() != payload.len() {
            return Err(INVALID);
        }
        match op {
            20 => {
                let value = self.rows.get(key.ok_or(INVALID)?);
                e.map(if value.is_some() { 2 } else { 1 })
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("ob")
                    .unwrap();
                if let Some(v) = value {
                    e.str("v").unwrap().bytes(v).unwrap();
                }
            }
            21 | 23 => {
                if revision.is_some_and(|n| n != self.rev) {
                    return Err("conflict");
                }
                let previous = self.rows.len();
                if op == 21 {
                    for (name, value) in ops.ok_or(INVALID)? {
                        if let Some(v) = value {
                            self.rows.insert(name.into(), v.into());
                        } else {
                            self.rows.remove(name);
                        }
                    }
                } else {
                    self.rows.retain(|key, _| !key.starts_with(prefix));
                }
                if self.usage() > PAYLOAD || self.rows.len() > MAX_ENTRIES {
                    return Err("quota");
                }
                if op == 21 || self.rows.len() != previous {
                    self.rev = self.rev.checked_add(1).ok_or("quota")?;
                }
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("rev")
                    .unwrap()
                    .str("v")
                    .unwrap()
                    .u64(self.rev)
                    .unwrap();
            }
            22 => {
                let rows: Vec<_> = self
                    .rows
                    .iter()
                    .filter(|(k, _)| k.starts_with(prefix) && k.as_str() > after)
                    .take(limit.ok_or(INVALID)? as usize)
                    .collect();
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("ent")
                    .unwrap()
                    .str("v")
                    .unwrap()
                    .array(rows.len() as u64)
                    .unwrap();
                for (k, v) in rows {
                    e.map(2)
                        .unwrap()
                        .str("k")
                        .unwrap()
                        .str(k)
                        .unwrap()
                        .str("v")
                        .unwrap()
                        .bytes(v)
                        .unwrap();
                }
            }
            24 => {
                e.map(3)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("use")
                    .unwrap()
                    .str("u")
                    .unwrap()
                    .u64(self.usage() as u64)
                    .unwrap()
                    .str("l")
                    .unwrap()
                    .u64(PAYLOAD as u64)
                    .unwrap();
            }
            _ => return Err("denied"),
        }
        let out = e.into_writer();
        if out.len() > PAYLOAD {
            return Err("quota");
        }
        Ok(out)
    }
}

impl Snapshot {
    fn encode(&self) -> String {
        let mut e = Encoder::new(Vec::new());
        e.map(2)
            .unwrap()
            .str("r")
            .unwrap()
            .u64(self.rev)
            .unwrap()
            .str("e")
            .unwrap()
            .array(self.rows.len() as u64)
            .unwrap();
        for (k, v) in &self.rows {
            e.array(2).unwrap().str(k).unwrap().bytes(v).unwrap();
        }
        let mut s = String::new();
        for b in e.into_writer() {
            const CH: &[u8] = b"0123456789abcdef";
            s.push(CH[(b >> 4) as usize] as char);
            s.push(CH[(b & 15) as usize] as char);
        }
        s
    }
    fn decode(data: &[u8]) -> Option<Self> {
        if !data.len().is_multiple_of(2) {
            return None;
        }
        let mut buf = Vec::with_capacity(data.len() / 2);
        for pair in data.as_chunks::<2>().0 {
            let hi = (pair[0] as char).to_digit(16)?;
            let lo = (pair[1] as char).to_digit(16)?;
            buf.push((hi * 16 + lo) as u8);
        }
        let mut d = Decoder::new(&buf);
        if d.map().ok()?? != 2 || d.str().ok()? != "r" {
            return None;
        }
        let mut s = Self {
            rev: d.u64().ok()?,
            ..Default::default()
        };
        if d.str().ok()? != "e" {
            return None;
        }
        for _ in 0..d.array().ok()?.filter(|n| *n <= MAX_ENTRIES as u64)? {
            if d.array().ok()?? != 2 {
                return None;
            }
            let k = d.str().ok()?;
            if !(1..=1024).contains(&k.len())
                || s.rows
                    .last_key_value()
                    .is_some_and(|(last, _)| last.as_str() >= k)
            {
                return None;
            }
            s.rows.insert(k.to_owned(), d.bytes().ok()?.to_vec());
        }
        (d.position() == buf.len() && s.usage() <= PAYLOAD).then_some(s)
    }
}
impl Storage {
    fn new(home: &Path, slug: &str, manifest: &[u8], binary: &[u8]) -> Self {
        use sha2::{Digest, Sha256};
        let digest = Sha256::new()
            .chain_update((manifest.len() as u64).to_be_bytes())
            .chain_update(manifest)
            .chain_update(binary)
            .finalize();
        Self {
            origin: None,
            root: home.join("data").join(format!("plugin-{slug}")),
            fingerprint: format!("{digest:x}"),
        }
    }
    pub fn allowed(&self) -> bool {
        self.origin.as_ref().is_none_or(Origin::current)
            && self
                .root
                .parent()
                .is_some_and(|dir| dir.symlink_metadata().is_ok_and(|m| m.is_dir()))
            && bounded_read(&self.root.with_extension("grant"), 64)
                .is_ok_and(|s| s == self.fingerprint.as_bytes())
    }
    fn lock(&self) -> KvResult<File> {
        let path = self.root.with_extension("lock");
        if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
            return Err("io");
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|_| "io")?;
        lock.try_lock().map_err(|_| "conflict")?;
        Ok(lock)
    }
    pub fn set(&self, grant: bool) -> Result<(), &'static str> {
        let _guard = self.origin.as_ref().map(Origin::guard).transpose()?;
        let dir = self.root.parent().ok_or("io")?;
        crate::private_dir(dir).map_err(|_| "io")?;
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("io");
        }
        let _lock = self.lock()?;
        let path = self.root.with_extension("grant");
        if grant {
            crate::save(&path, &self.fingerprint).map_err(|_| "io")
        } else if self.allowed() {
            fs::remove_file(path).map_err(|_| "io")
        } else {
            Ok(())
        }
    }
    /// Clear the granted installation using the same revision and write lock
    /// as a guest clear-prefix request with an empty prefix.
    pub fn reset(&self) -> Result<(), &'static str> {
        let mut quota = 32 * 1024 * 1024;
        self.request(23, &[0xa0], &mut quota).map(|_| ())
    }
    fn request(&self, op: i32, payload: &[u8], remaining: &mut usize) -> KvResult<Vec<u8>> {
        if !self.allowed() {
            return Err("denied");
        }
        let _guard = self.origin.as_ref().map(Origin::guard).transpose()?;
        let _lock = self.lock()?;
        if !self.allowed() {
            return Err("denied");
        }
        let path = self.root.with_extension("kv");
        let mut data = match path.symlink_metadata() {
            Ok(m) => {
                let n = usize::try_from(m.len()).map_err(|_| "io")?;
                *remaining = remaining.checked_sub(n).ok_or("quota")?;
                let raw = bounded_read(&path, 16 * 1024 * 1024).map_err(|_| "io")?;
                Snapshot::decode(&raw).ok_or("io")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Snapshot::default(),
            _ => return Err("io"),
        };
        let prev = data.rev;
        let result = data.apply(op, payload)?;
        if data.rev != prev {
            let text = data.encode();
            *remaining = remaining.checked_sub(text.len()).ok_or("quota")?;
            crate::save(&path, &text).map_err(|_| "io")?;
        }
        Ok(result)
    }
}

struct Timer {
    id: u64,
    previous: u64,
    due: u64,
    interval: u64,
    repeat: bool,
}
#[derive(Default)]
struct Schedule {
    timers: Vec<Timer>,
    last_id: u64,
    resume: Option<u64>,
}
struct Init {
    bytes: Vec<u8>,
    clock: TurnClock,
}

/// Timer deadlines and ClockNow use the exact timestamps delivered to the guest.
/// A single monotonic origin also keeps values ordered across command reloads.
#[derive(Clone, Copy)]
struct TurnClock {
    wall_ms: u64,
    mono_ms: u64,
}

fn wall_clock() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn monotonic_ms() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

impl TurnClock {
    fn sample() -> Self {
        Self {
            wall_ms: wall_clock(),
            mono_ms: monotonic_ms(),
        }
    }

    fn encode(self, e: &mut Encoder<Vec<u8>>) {
        e.str("now")
            .unwrap()
            .u64(self.wall_ms)
            .unwrap()
            .str("mono")
            .unwrap()
            .u64(self.mono_ms)
            .unwrap();
    }
}

impl Schedule {
    fn schedule(&mut self, now: u64, ms: u32, repeat: bool) -> Option<u64> {
        if self.timers.len() >= 64 {
            return None;
        }
        let interval = u64::from(ms.max(16));
        self.last_id = self.last_id.checked_add(1)?;
        self.timers.push(Timer {
            id: self.last_id,
            previous: now,
            due: now.saturating_add(interval),
            interval,
            repeat,
        });
        Some(self.last_id)
    }
    fn wait(&self, now: u64) -> Option<u64> {
        self.timers
            .iter()
            .map(|t| t.due)
            .chain(self.resume)
            .min()
            .map(|n| n.saturating_sub(now))
    }
    fn due(&mut self, clock: TurnClock) -> Option<Vec<u8>> {
        let now = clock.mono_ms;
        let index = self
            .timers
            .iter()
            .enumerate()
            .filter(|(_, t)| t.due <= now)
            .min_by_key(|(_, t)| t.due)
            .map(|(i, _)| i);
        let mut e = Encoder::new(Vec::new());
        if self
            .resume
            .is_some_and(|n| n <= now && index.is_none_or(|i| n <= self.timers[i].due))
        {
            self.resume = None;
            e.map(1).unwrap().str("t").unwrap().str("cont").unwrap();
        } else {
            let mut t = self.timers.remove(index?);
            e.map(5)
                .unwrap()
                .str("t")
                .unwrap()
                .str("tick")
                .unwrap()
                .str("i")
                .unwrap()
                .u64(t.id)
                .unwrap();
            clock.encode(&mut e);
            e.str("dt")
                .unwrap()
                .u64(now.saturating_sub(t.previous).min(1000))
                .unwrap();
            if t.repeat {
                t.previous = now;
                t.due = now.saturating_add(t.interval);
                self.timers.push(t)
            }
        }
        Some(e.into_writer())
    }
}

struct Host {
    queue: network::Queue,
    clock: TurnClock,
    schedule: Schedule,
    logs: std::collections::VecDeque<logs::Entry>,
    storage: Option<Storage>,
    disk_budget: usize,
    store_calls: u32,

    limits: StoreLimits,
    input: Vec<u8>,
    output: Vec<u8>,
    reply: Vec<u8>,
    effects: Vec<Json>,
    paste_id: u64,
    allow: bool,
    copy: bool,
    schemes: Vec<String>,
    clipboard: Option<String>,
    notify: bool,
    remaining: usize,
}
fn approved_web_link(raw: &str, schemes: &[String]) -> Option<String> {
    if raw.len() > 2048 || !raw.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "https" | "http")
        || !schemes
            .iter()
            .any(|s| s == &scheme || s == &format!("{scheme}:") || s == &format!("{scheme}://"))
        || rest.starts_with('/')
        || rest.split(['/', '?', '#']).next()?.contains('@')
    {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url.into())
}
impl Host {
    fn charge(&mut self, n: usize) -> Wasm<()> {
        self.remaining = self
            .remaining
            .checked_sub(n + 64)
            .ok_or_else(|| Error::new("plugin I/O budget exhausted"))?;
        Ok(())
    }
    fn dispatch(&mut self, op: i32, payload: &[u8], fuel: u64) -> Wasm<i32> {
        if !self.allow {
            return Err(Error::new("host calls forbidden during pure stage"));
        }
        self.charge(payload.len())?;
        let mut d = Decoder::new(payload);
        let mut e = Encoder::new(Vec::new());
        let malformed = || Error::new("malformed plugin request");
        match op {
            1 if self.queue.review => {
                if let Some(id) = self.queue.enqueue(payload) {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("req")
                        .unwrap()
                        .str("i")
                        .unwrap()
                        .u64(id)
                        .unwrap();
                } else {
                    self.reply = b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied".to_vec();
                    return Ok(self.reply.len() as i32);
                }
            }
            2 if self.queue.review => {
                if pairs(&mut d)? != 1 || d.str().ok() != Some("i") {
                    return Err(malformed());
                }
                self.queue
                    .pending
                    .remove(&d.u64().map_err(|_| malformed())?);
                e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
            }
            20..=24 if self.storage.is_some() => {
                let result = if self.store_calls == 0 {
                    Err("quota")
                } else {
                    self.store_calls -= 1;
                    self.storage.as_ref().ok_or_else(malformed)?.request(
                        op,
                        payload,
                        &mut self.disk_budget,
                    )
                };
                match result {
                    Ok(reply) => {
                        self.charge(reply.len())?;
                        self.reply = reply;
                        return Ok(self.reply.len() as i32);
                    }
                    Err(kind) => {
                        e.map(2)
                            .unwrap()
                            .str("t")
                            .unwrap()
                            .str("err")
                            .unwrap()
                            .str("e")
                            .unwrap()
                            .map(1)
                            .unwrap()
                            .str("k")
                            .unwrap()
                            .str(kind)
                            .unwrap();
                    }
                }
            }
            10 if self.clipboard.as_ref().is_some_and(|text| !text.is_empty()) => {
                let mut max = None;
                for _ in 0..pairs(&mut d)? {
                    match d.str().map_err(|_| malformed())? {
                        "n" => max = Some(d.u32().map_err(|_| malformed())? as usize),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                let text = self.clipboard.as_deref().ok_or_else(malformed)?;
                let text =
                    &text[..text.floor_char_boundary(max.ok_or_else(malformed)?.min(text.len()))];
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("clip")
                    .unwrap()
                    .str("c")
                    .unwrap()
                    .map(1)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str(text)
                    .unwrap();
                self.charge(e.writer().len())?;
            }
            40 | 41 => {
                if self.effects.len() >= 64 {
                    return Err(Error::new("too many previews"));
                }
                let mut raw = None;
                for _ in 0..pairs(&mut d)? {
                    match d.str().map_err(|_| malformed())? {
                        "u" => raw = Some(d.str().map_err(|_| malformed())?),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                if op == 41 {
                    self.effects
                        .push(json!({"kind":"close","text":"Close this session"}));
                } else if let Some(url) =
                    approved_web_link(raw.ok_or_else(malformed)?, &self.schemes)
                {
                    self.effects.push(json!({"kind":"open","text":url}));
                } else {
                    self.reply = b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied".to_vec();
                    return Ok(self.reply.len() as i32);
                }
                e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
            }
            50..=52 => {
                let mut id = None;
                let mut ms = None;
                for _ in 0..pairs(&mut d)? {
                    match d.str().map_err(|_| malformed())? {
                        "ms" => ms = Some(d.u32().map_err(|_| malformed())?),
                        "i" => id = Some(d.u64().map_err(|_| malformed())?),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                if op == 52 {
                    let id = id.ok_or_else(malformed)?;
                    self.schedule.timers.retain(|t| t.id != id);
                    e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
                } else if let Some(id) =
                    self.schedule
                        .schedule(self.clock.mono_ms, ms.ok_or_else(malformed)?, op == 51)
                {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("timer")
                        .unwrap()
                        .str("i")
                        .unwrap()
                        .u64(id)
                        .unwrap();
                } else {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("err")
                        .unwrap()
                        .str("e")
                        .unwrap()
                        .map(1)
                        .unwrap()
                        .str("k")
                        .unwrap()
                        .str("quota")
                        .unwrap();
                }
            }
            60 => {
                e.map(3).unwrap().str("t").unwrap().str("clk").unwrap();
                self.clock.encode(&mut e);
            }
            62 => {
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("fuel")
                    .unwrap()
                    .str("v")
                    .unwrap()
                    .u64(fuel)
                    .unwrap();
            }
            63 => {
                self.schedule.resume = Some(self.clock.mono_ms.saturating_add(16));
                e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
            }
            70 => {
                let mut message = None;
                let mut level = None;
                for _ in 0..pairs(&mut d)? {
                    match d.str().map_err(|_| malformed())? {
                        "l" => level = Some(d.str().map_err(|_| malformed())?),
                        "m" => message = Some(d.str().map_err(|_| malformed())?),
                        _ => skip(&mut d)?,
                    }
                }
                let level = level
                    .filter(|s| matches!(*s, "debug" | "info" | "warn" | "error"))
                    .ok_or_else(malformed)?;
                let entry = logs::Entry::new(level, message.ok_or_else(malformed)?);
                if self.logs.len() >= logs::LIMIT {
                    self.logs.pop_front();
                }
                self.logs.push_back(entry);
                e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
            }
            61 => {
                let mut count = None;
                for _ in 0..pairs(&mut d)? {
                    match d.str().map_err(|_| malformed())? {
                        "n" if count.is_none() => count = Some(d.u32().map_err(|_| malformed())?),
                        "n" => return Err(malformed()),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                let n = count.ok_or_else(malformed)? as usize;
                if n > 4096 {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("err")
                        .unwrap()
                        .str("e")
                        .unwrap()
                        .map(2)
                        .unwrap()
                        .str("k")
                        .unwrap()
                        .str("invalid_input")
                        .unwrap()
                        .str("d")
                        .unwrap()
                        .str("random byte request exceeds MAX_RANDOM_BYTES")
                        .unwrap();
                } else {
                    self.charge(n)?;
                    let mut buf = vec![0; n];
                    if n != 0 {
                        getrandom::fill(&mut buf).map_err(|_| Error::new("random unavailable"))?;
                    }
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("b")
                        .unwrap()
                        .str("v")
                        .unwrap()
                        .bytes(&buf)
                        .unwrap();
                }
            }
            11 | 12 | 30 if (matches!(op, 11 | 12) && self.copy) || (op == 30 && self.notify) => {
                if self.effects.len() >= 64 {
                    return Err(Error::new("too many previews"));
                }
                let mut value = None;
                for _ in 0..pairs(&mut d)? {
                    match (op, d.str().map_err(|_| malformed())?) {
                        (11 | 12, "c") => {
                            for _ in 0..pairs(&mut d)? {
                                match d.str().map_err(|_| malformed())? {
                                    "t" => value = Some(d.str().map_err(|_| malformed())?),
                                    "c" => {
                                        if d.bool().map_err(|_| malformed())? {
                                            return Err(Error::new(
                                                "concealed clipboard previews are disabled",
                                            ));
                                        }
                                    }
                                    _ => skip(&mut d)?,
                                }
                            }
                        }
                        (30, "m") => value = Some(d.str().map_err(|_| malformed())?),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                let kind = match op {
                    11 => "copy",
                    12 => "paste",
                    _ => "toast",
                };
                let raw = value.ok_or_else(malformed)?;
                let preview = if op == 12 {
                    clean_text(raw, true)
                } else {
                    sanitized(raw)
                };
                let mut effect = json!({"kind":kind,"text":preview});
                if op == 12 {
                    self.paste_id = self.paste_id.checked_add(1).ok_or_else(malformed)?;
                    effect["request"] = self.paste_id.into();
                }
                if op == 12 && !raw.is_empty() && raw == preview {
                    effect["complete"] = Json::Bool(true);
                }
                self.effects.push(effect);
                if op == 12 {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("req")
                        .unwrap()
                        .str("i")
                        .unwrap()
                        .u64(self.paste_id)
                        .unwrap();
                } else {
                    e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
                }
            }
            _ => {
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("err")
                    .unwrap()
                    .str("e")
                    .unwrap()
                    .map(1)
                    .unwrap()
                    .str("k")
                    .unwrap()
                    .str("denied")
                    .unwrap();
            }
        }
        self.reply = e.into_writer();
        Ok(self.reply.len() as i32)
    }
}
fn memory(c: &Caller<'_, Host>) -> Wasm<Memory> {
    c.get_export("memory")
        .and_then(|v| v.into_memory())
        .ok_or_else(|| Error::new("missing memory"))
}

fn transfer(mut c: Caller<'_, Host>, ptr: u32, len: u32, reply: bool) -> Wasm<i32> {
    let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
    let n = (len as usize).min(if reply {
        state.reply.len()
    } else {
        state.input.len()
    });
    state.charge(n)?;
    if n > 0 {
        let src = if reply { &state.reply } else { &state.input };
        let dst = mem
            .get_mut(ptr as usize..)
            .and_then(|s| s.get_mut(..n))
            .ok_or_else(|| Error::new("invalid guest buffer"))?;
        dst.copy_from_slice(&src[..n]);
    }
    Ok(n as i32)
}
fn bytes(mem: &[u8], ptr: u32, len: u32) -> Wasm<&[u8]> {
    if len == 0 {
        return Ok(&[]);
    }
    if len as usize > PAYLOAD {
        return Err(Error::new("plugin payload too large"));
    }
    mem.get(ptr as usize..)
        .and_then(|s| s.get(..len as usize))
        .ok_or_else(|| Error::new("invalid guest buffer"))
}
fn linker(engine: &Engine) -> Result<Linker<Host>, wasmi::errors::LinkerError> {
    let mut l = Linker::new(engine);
    l.func_wrap(
        "env",
        "plugin_input_read",
        |c: Caller<'_, Host>, p: u32, n: u32| transfer(c, p, n, false),
    )?;
    l.func_wrap(
        "env",
        "plugin_host_reply",
        |c: Caller<'_, Host>, p: u32, n: u32| transfer(c, p, n, true),
    )?;
    l.func_wrap(
        "env",
        "plugin_output_write",
        |mut c: Caller<'_, Host>, p: u32, n: u32| -> Wasm<()> {
            let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
            let buf = bytes(mem, p, n)?;
            state.charge(buf.len())?;
            state.output = buf.to_vec();
            Ok(())
        },
    )?;
    l.func_wrap(
        "env",
        "plugin_host_call",
        |mut c: Caller<'_, Host>, op: i32, p: u32, n: u32| -> Wasm<i32> {
            let fuel = c.get_fuel()?;
            let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
            state.dispatch(op, bytes(mem, p, n)?, fuel)
        },
    )?;
    Ok(l)
}
fn validate(module: &Module, mb: usize) -> Result<(), String> {
    use ValType::{I32, I64};
    let Some(ExternType::Memory(mem)) = module.get_export("memory") else {
        return Err("missing memory export".into());
    };
    if mem.minimum() > mb as u64 * 16 {
        return Err("memory exceeds plugin budget".into());
    }
    let check = |ty: &ExternType, params: &[ValType], results: &[ValType]| {
        ty.func()
            .is_some_and(|f| f.params() == params && f.results() == results)
    };
    for (name, params, result) in [
        ("plugin_abi_version", &[][..], I32),
        ("plugin_init", &[I32][..], I64),
        ("plugin_update", &[I64, I32][..], I32),
        ("plugin_view", &[I64, I32][..], I32),
    ] {
        if !module
            .get_export(name)
            .is_some_and(|ty| check(&ty, params, &[result]))
        {
            return Err(format!("missing or invalid export {name}"));
        }
    }
    for import in module.imports() {
        let ty = import.ty();
        if import.module() != "env"
            || !match import.name() {
                "plugin_input_read" | "plugin_host_reply" => check(ty, &[I32, I32], &[I32]),
                "plugin_output_write" => check(ty, &[I32, I32], &[]),
                "plugin_host_call" => check(ty, &[I32, I32, I32], &[I32]),
                _ => false,
            }
        {
            return Err("unknown plugin import or signature".into());
        }
    }
    Ok(())
}

fn sanitized(value: &str) -> String {
    clean_text(value, false)
}
fn clean_text(value: &str, multiline: bool) -> String {
    value.chars().filter(|c| (multiline && matches!(*c,'\n'|'\t')) || !c.is_control()&&!matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')).take(2048).collect()
}

fn invalid() -> Error {
    Error::new("invalid plugin CBOR")
}
fn pairs(d: &mut Decoder<'_>) -> Wasm<u64> {
    d.map()
        .ok()
        .flatten()
        .filter(|&n| n <= 128)
        .ok_or_else(invalid)
}
fn skip(d: &mut Decoder<'_>) -> Wasm<()> {
    d.skip().map_err(|_| invalid())
}

fn identifier(d: &mut Decoder<'_>) -> Wasm<String> {
    let raw = d.str().map_err(|_| invalid())?;
    if raw.len() > 1024 || raw != sanitized(raw) {
        return Err(invalid());
    }
    Ok(raw.to_owned())
}
fn actions(d: &mut Decoder<'_>) -> Wasm<Vec<Json>> {
    let count = d
        .array()
        .ok()
        .flatten()
        .filter(|&n| n <= 64)
        .ok_or_else(invalid)?;
    let mut result = Vec::new();
    for _ in 0..count {
        let mut a = json!({});
        for _ in 0..pairs(d)? {
            match d.str().map_err(|_| invalid())? {
                "i" => a["id"] = json!(identifier(d)?),
                "ic" => {
                    if let Some(name) = style::icon(d.str().map_err(|_| invalid())?) {
                        a["icon"] = json!(name);
                    }
                }
                k @ ("t" | "sc" | "cf") => {
                    let key = match k {
                        "t" => "title",
                        "sc" => "shortcut",
                        _ => "confirm",
                    };
                    a[key] = json!(clean_text(d.str().map_err(|_| invalid())?, k == "cf"));
                }
                "d" => a["destructive"] = json!(d.bool().map_err(|_| invalid())?),
                _ => skip(d)?,
            }
        }
        if a["id"].as_str().is_some_and(|id| !id.is_empty()) && a["title"].is_string() {
            result.push(a)
        }
    }
    Ok(result)
}
fn read_items(d: &mut Decoder<'_>, items: &mut Vec<Json>, sections: bool) -> Wasm<()> {
    let n = d
        .array()
        .ok()
        .flatten()
        .filter(|&n| n <= 4096)
        .ok_or_else(invalid)?;
    for _ in 0..n {
        let start = items.len();
        let mut item = json!({});
        for _ in 0..pairs(d)? {
            match d.str().map_err(|_| invalid())? {
                "it" if sections => read_items(d, items, false)?,
                "t" if sections => {
                    item["section"] = json!(sanitized(d.str().map_err(|_| invalid())?))
                }
                "kw" if !sections => {
                    let count = d
                        .array()
                        .ok()
                        .flatten()
                        .filter(|n| *n <= 64)
                        .ok_or_else(invalid)?;
                    let mut words = Vec::new();
                    for _ in 0..count {
                        words.push(sanitized(d.str().map_err(|_| invalid())?));
                    }
                    item["keywords"] = json!(words);
                }
                "i" if !sections => item["id"] = json!(identifier(d)?),
                "a" if !sections => item["actions"] = json!(actions(d)?),
                "ic" if !sections => {
                    if let Some(name) = style::icon(d.str().map_err(|_| invalid())?) {
                        item["icon"] = json!(name);
                    }
                }
                "tn" if !sections => {
                    if let Some(name) = style::tint(d.str().map_err(|_| invalid())?) {
                        item["tint"] = json!(name);
                    }
                }
                k @ ("t" | "s" | "cp" | "ac" | "md") if !sections => {
                    let name = match k {
                        "t" => "title",
                        "s" => "subtitle",
                        "md" => "detail",
                        "ac" => "accessory",
                        _ => "completion",
                    };
                    item[name] = json!(clean_text(d.str().map_err(|_| invalid())?, k == "md"));
                }
                _ => skip(d)?,
            }
        }
        if sections {
            for row in &mut items[start..] {
                row["section"] = item["section"].clone();
            }
        } else if items.len() < 128 {
            items.push(item);
        }
    }
    Ok(())
}

fn form_fields(d: &mut Decoder<'_>, options: bool) -> Wasm<Vec<Json>> {
    let n = d
        .array()
        .ok()
        .flatten()
        .filter(|n| *n <= 64)
        .ok_or_else(invalid)?;
    let mut output = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..n {
        let mut field = json!({});
        // CBOR maps may put the field value before the control type.
        let mut text_value = None;
        for _ in 0..pairs(d)? {
            match d.str().map_err(|_| invalid())? {
                "i" if !options => field["id"] = json!(identifier(d)?),
                "v" if d.datatype().ok() == Some(minicbor::data::Type::Bool) => {
                    text_value = None;
                    field["value"] = json!(d.bool().map_err(|_| invalid())?)
                }
                "v" => text_value = Some(d.str().map_err(|_| invalid())?),
                "o" if !options => field["options"] = json!(form_fields(d, true)?),
                k @ ("t" | "l" | "ph" | "er") => {
                    let key = match k {
                        "t" => "type",
                        "l" => "label",
                        "ph" => "placeholder",
                        _ => "error",
                    };
                    field[key] = json!(sanitized(d.str().map_err(|_| invalid())?));
                }
                _ => skip(d)?,
            }
        }
        if let Some(value) = text_value {
            let multiline = !options && field["type"] == "area";
            field["value"] = json!(clean_text(value, multiline));
        }
        if options {
            if !field["value"].is_string() || !field["label"].is_string() {
                return Err(invalid());
            }
        } else {
            let key = field["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(invalid)?;
            if !seen.insert(key.to_owned()) {
                return Err(invalid());
            }
            match field["type"].as_str() {
                Some("check") => {
                    field["value"] = json!(field["value"].as_bool().unwrap_or_default())
                }
                Some("text" | "area" | "drop") => {
                    field["value"] = json!(field["value"].as_str().unwrap_or_default())
                }
                Some("secret") => field["value"] = Json::Null,
                _ => return Err(invalid()),
            }
        }
        output.push(field);
    }
    Ok(output)
}

fn form_entry(e: &mut Encoder<Vec<u8>>, field: &Json) -> Wasm<()> {
    let id = field["id"]
        .as_str()
        .filter(|s| s.len() <= 2048)
        .ok_or_else(invalid)?;
    let kind = match field["type"].as_str() {
        Some("text" | "area") => "text",
        Some("check") => "bool",
        Some("drop") => "choice",
        _ => return Err(invalid()),
    };
    e.str("i")
        .unwrap()
        .str(id)
        .unwrap()
        .str("v")
        .unwrap()
        .map(2)
        .unwrap()
        .str("t")
        .unwrap()
        .str(kind)
        .unwrap()
        .str("v")
        .unwrap();
    if kind == "bool" {
        e.bool(field["value"].as_bool().ok_or_else(invalid)?)
            .unwrap();
    } else {
        let text = field["value"]
            .as_str()
            .filter(|s| s.len() <= 16384)
            .ok_or_else(invalid)?;
        e.str(text).unwrap();
    }
    Ok(())
}

pub enum Event<'a> {
    Http(u64, Option<(u16, &'a [u8])>, bool),
    HttpQuota(u64),
    PasteDone(u64, bool),
    HttpHead(u64, u16),
    HttpChunk(u64, &'a [u8]),
    HttpFinished(u64, u16),
    Wake,
    Field(&'a Json),
    Submit(&'a [Json]),
    Query(&'a str),
    Select(&'a str),
    Action(&'a str, &'a str),
    Back,
    Refresh,
    End,
    Suspend,
    Resume,
}
impl Event<'_> {
    fn payload(&self) -> Wasm<Vec<u8>> {
        let mut e = Encoder::new(Vec::new());
        let fields: &[(&str, &str)] = match self {
            Self::PasteDone(id, done) => {
                e.map(if *done { 2 } else { 3 })
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("pdone")
                    .unwrap()
                    .str("i")
                    .unwrap()
                    .u64(*id)
                    .unwrap();
                if !*done {
                    e.str("err")
                        .unwrap()
                        .map(1)
                        .unwrap()
                        .str("k")
                        .unwrap()
                        .str("denied")
                        .unwrap();
                }
                return Ok(e.into_writer());
            }
            Self::HttpHead(id, status) => return Ok(network::head(*id, *status)),
            Self::HttpChunk(id, bytes) => return network::chunk(*id, bytes),
            Self::HttpFinished(id, status) => return Ok(network::finished(*id, *status)),
            Self::HttpQuota(id) => return Ok(network::quota(*id)),
            Self::Http(id, result, approved) => return Ok(network::done(*id, *result, *approved)),
            Self::Field(field) => {
                e.map(3).unwrap().str("t").unwrap().str("field").unwrap();
                form_entry(&mut e, field)?;
                return Ok(e.into_writer());
            }
            Self::Submit(rows) => {
                if rows.len() > 64 {
                    return Err(invalid());
                }
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("submit")
                    .unwrap()
                    .str("f")
                    .unwrap()
                    .array(rows.len() as u64)
                    .unwrap();
                for field in *rows {
                    e.map(2).unwrap();
                    form_entry(&mut e, field)?;
                }
                return Ok(e.into_writer());
            }
            Self::Wake => return Err(invalid()),
            Self::Query(q) => &[("t", "query"), ("q", q)],
            Self::Select(i) => &[("t", "select"), ("i", i)],
            Self::Action(a, m) => &[("t", "action"), ("i", a), ("m", m)],
            Self::Back => &[("t", "back")],
            Self::Refresh => &[("t", "refresh"), ("r", "user")],
            Self::End => &[("t", "end")],
            Self::Suspend => &[("t", "suspend")],
            Self::Resume => &[("t", "resume")],
        };
        e.map(fields.len() as u64).unwrap();
        for (key, s) in fields {
            if s.len() > PAYLOAD {
                return Err(Error::new("oversized plugin event"));
            }
            e.str(key).unwrap().str(s).unwrap();
        }
        let result = e.into_writer();
        if result.len() > PAYLOAD {
            return Err(Error::new("oversized plugin event"));
        }
        Ok(result)
    }
}
pub struct Session {
    invocation: Option<trap::Invocation>,
    log_origin: Option<Origin>,
    store: Store<Host>,
    instance: wasmi::Instance,
    mem: Memory,
    handle: i64,
    style: style::Style,
    slug: String,
    used: u64,
    stopped: bool,
    suspended: bool,
    root_grant: Option<Storage>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.mem.data_mut(&mut self.store).fill(0);
        if !self.store.data().logs.is_empty()
            && let Some(origin) = &self.log_origin
            && let Ok(_guard) = origin.guard()
        {
            logs::flush(&origin.home, &self.slug, &self.store.data().logs);
        }
    }
}
impl Session {
    fn start(module: &Module, p: &Pack, input: Init) -> Wasm<Self> {
        Self::start_tracked(module, p, input, None)
    }
    fn start_tracked(
        module: &Module,
        p: &Pack,
        input: Init,
        invocation: Option<trap::Invocation>,
    ) -> Wasm<Self> {
        let Init {
            bytes: input,
            clock,
        } = input;
        let engine = module.engine();
        let limits = StoreLimitsBuilder::new()
            .memory_size(p.mb * 1024 * 1024)
            .table_elements(65536)
            .tables(1)
            .memories(1)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let mut queue = network::Queue::default();
        queue.domains = p.domains.clone();
        queue.review = p.review;
        let host = Host {
            queue,
            clock,
            schedule: Schedule::default(),
            logs: Default::default(),
            limits,
            storage: p.storage.clone(),
            disk_budget: PAYLOAD * 16,
            store_calls: 128,
            input: Vec::new(),
            output: Vec::new(),
            reply: Vec::new(),
            effects: Vec::new(),
            paste_id: 0,
            allow: false,
            copy: p.copy,
            schemes: p.schemes.clone(),
            clipboard: p.clipboard.clone(),
            notify: p.notify,
            remaining: PAYLOAD * 4,
        };
        let mut store = Store::new(engine, host);
        store.limiter(|s| &mut s.limits);
        store.set_fuel(EVENT)?;
        let instance = linker(engine)?
            .instantiate(&mut store, module)?
            .start(&mut store)?;
        let mem = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| Error::new("missing guest memory"))?;
        let result = (|| {
            if instance.get_export(&store, "__wasm_call_ctors").is_some() {
                instance
                    .get_typed_func::<(), ()>(&store, "__wasm_call_ctors")?
                    .call(&mut store, ())?;
            }
            let abi = instance
                .get_typed_func::<(), i32>(&store, "plugin_abi_version")?
                .call(&mut store, ())?;
            if abi != 1 {
                return Err(Error::new("unsupported plugin ABI"));
            }
            let n = input.len() as i32;
            store.set_fuel(EVENT)?;
            store.data_mut().input = input;
            store.data_mut().allow = true;
            let handle = instance
                .get_typed_func::<i32, i64>(&store, "plugin_init")?
                .call(&mut store, n)
                .inspect_err(|_| {
                    if let Some(run) = &invocation {
                        run.record("init", EVENT, store.get_fuel().ok());
                    }
                })?;
            if handle == 0 {
                return Err(Error::new("plugin init failed"));
            }
            let used = EVENT - store.get_fuel()?;
            Ok((handle, used))
        })();
        match result {
            Ok((handle, used)) => Ok(Self {
                invocation,
                log_origin: None,
                store,
                instance,
                mem,
                handle,
                slug: p.slug.clone(),
                style: p.style.clone(),
                used,
                stopped: false,
                suspended: false,
                root_grant: p.root_grant.clone(),
            }),
            Err(e) => {
                mem.data_mut(&mut store).fill(0);
                Err(e)
            }
        }
    }
    fn step(&mut self, event: Option<Event<'_>>) -> Wasm<Json> {
        let mut store = &mut self.store;
        let clock = TurnClock::sample();
        store.data_mut().clock = clock;
        let instance = self.instance;
        let handle = self.handle;
        let used = self.used;
        let mut update_fuel = 0;
        // Only the host-created CBOR envelope is outside the body quota.
        let suspending = matches!(event, Some(Event::Suspend));
        let event_limit = if matches!(event, Some(Event::Http(..))) {
            network::MAX_EVENT
        } else {
            PAYLOAD
        };
        let event = match event {
            Some(ev @ (Event::HttpHead(id, _) | Event::HttpChunk(id, _))) => {
                if !store
                    .data()
                    .queue
                    .pending
                    .get(&id)
                    .is_some_and(|r| r.stream)
                {
                    return Err(Error::new("unknown HTTP stream"));
                }
                Some(ev.payload()?)
            }
            Some(
                ev @ (Event::Http(id, _, _) | Event::HttpQuota(id) | Event::HttpFinished(id, _)),
            ) => {
                store
                    .data_mut()
                    .queue
                    .pending
                    .remove(&id)
                    .ok_or_else(|| Error::new("unknown HTTP request"))?;
                Some(ev.payload()?)
            }
            Some(Event::Wake) => store.data_mut().schedule.due(clock),
            Some(ev) => Some(ev.payload()?),
            None => None,
        };
        if let Some(event) = event {
            store.data_mut().allow = true;
            let len = event.len();
            if len > event_limit {
                return Err(Error::new("query event too large"));
            }
            store.data_mut().input = event;
            store.data_mut().output.clear();
            store.data_mut().reply.clear();
            store.set_fuel(EVENT)?;
            let status = instance
                .get_typed_func::<(i64, i32), i32>(&store, "plugin_update")?
                .call(&mut store, (handle, len as i32))
                .inspect_err(|_| {
                    if let Some(run) = &self.invocation {
                        run.record("update", EVENT, store.get_fuel().ok());
                    }
                })?;
            if !matches!(status, 0 | 1) {
                return Err(Error::new("plugin update failed"));
            }
            update_fuel = EVENT - store.get_fuel()?;
        }
        store.data_mut().allow = false;
        store.data_mut().input.clear();
        store.data_mut().reply.clear();
        store.data_mut().output.clear();
        if suspending {
            // The guest can flush granted storage and logs. Never
            // render a hidden view or forward new effects to the next panel.
            store.data_mut().effects.clear();

            return Ok(Json::Null);
        }
        store.set_fuel(VIEW)?;
        let status = instance
            .get_typed_func::<(i64, i32), i32>(&store, "plugin_view")?
            .call(&mut store, (handle, 0))
            .inspect_err(|_| {
                if let Some(run) = &self.invocation {
                    run.record("view", VIEW, store.get_fuel().ok());
                }
            })?;
        if status != 0 {
            return Err(Error::new("plugin view failed"));
        }
        let mut d = Decoder::new(&store.data().output);
        let mut view = None;
        let mut items = Vec::new();
        let mut metadata = json!({});
        if !store.data().queue.pending.is_empty() {
            metadata["requests"] = json!(
                store
                    .data()
                    .queue
                    .pending
                    .iter()
                    .map(|(i, request)| json!({"id":i,"url":request.url,"stream":request.stream}))
                    .collect::<Vec<_>>()
            );
        }
        if store.data().clipboard.is_some() {
            metadata["clipboard_input"] = json!(true);
        }
        if let Some(ms) = store.data().schedule.wait(monotonic_ms()) {
            metadata["wake_ms"] = json!(ms);
        }
        let mut widget_icon = None;
        for _ in 0..pairs(&mut d)? {
            match d.str().map_err(|_| invalid())? {
                "t" => view = Some(d.str().map_err(|_| invalid())?),
                "ic" if d.datatype().ok() == Some(minicbor::data::Type::String) => {
                    widget_icon = Some(d.str().map_err(|_| invalid())?);
                }
                "sd" => metadata["split"] = json!(d.bool().map_err(|_| invalid())?),
                "fb" => metadata["fallback"] = json!(d.bool().map_err(|_| invalid())?),
                "pb" => metadata["pin_bottom"] = json!(d.bool().map_err(|_| invalid())?),
                "co" => metadata["columns"] = json!(d.u8().map_err(|_| invalid())?.clamp(1, 8)),
                "ld" => metadata["loading"] = json!(d.bool().map_err(|_| invalid())?),
                "mt" => metadata["attributes"] = json!(form_fields(&mut d, true)?),
                "cm" => metadata["command"] = json!(identifier(&mut d)?),
                "ar" => metadata["arg"] = json!(identifier(&mut d)?),
                "em" => {
                    for _ in 0..pairs(&mut d)? {
                        match d.str().map_err(|_| invalid())? {
                            k @ ("t" | "m") => {
                                metadata[if k == "t" {
                                    "empty_title"
                                } else {
                                    "empty_message"
                                }] = json!(sanitized(d.str().map_err(|_| invalid())?))
                            }
                            _ => skip(&mut d)?,
                        }
                    }
                }
                "f" => metadata["fields"] = json!(form_fields(&mut d, false)?),
                "sb" => metadata["submit"] = json!(sanitized(d.str().map_err(|_| invalid())?)),
                "it" => read_items(&mut d, &mut items, false)?,
                "sc" => read_items(&mut d, &mut items, true)?,
                "a" => metadata["actions"] = json!(actions(&mut d)?),
                "bk" => metadata["back"] = json!(d.bool().map_err(|_| invalid())?),
                k @ ("ti" | "er" | "v" | "ph" | "sl" | "fm" | "md" | "d") => {
                    let name = match k {
                        "ti" => "title",
                        "er" => "error",
                        "v" => "value",
                        "sl" => "selected",
                        "fm" => "filter",
                        "md" | "d" => "detail",
                        _ => "placeholder",
                    };
                    metadata[name] = json!(clean_text(
                        d.str().map_err(|_| invalid())?,
                        matches!(k, "md" | "d")
                    ));
                }
                _ => skip(&mut d)?,
            }
        }
        let view = view
            .filter(|s| {
                matches!(
                    *s,
                    "none" | "list" | "grid" | "detail" | "form" | "inline" | "widget"
                )
            })
            .ok_or_else(|| Error::new("unrecognized plugin view"))?;
        if d.position() != store.data().output.len() {
            return Err(Error::new("trailing view data"));
        }
        if matches!(view, "list" | "grid") {
            self.style.apply(&mut items);
        } else if view == "widget" {
            self.style.widget(&mut metadata, widget_icon);
        }
        Ok(
            json!({"slug":self.slug,"view":view,"items":items,"metadata":metadata,"previews":store.data().effects,
            "init_fuel":used,"update_fuel":update_fuel,"view_fuel":VIEW-store.get_fuel()?}),
        )
    }
    pub fn logs(&self) -> impl Iterator<Item = &str> {
        self.store
            .data()
            .logs
            .iter()
            .map(|entry| entry.display.as_str())
    }
    pub fn send(&mut self, event: Event<'_>) -> Result<Json, String> {
        if self.stopped
            || self
                .root_grant
                .as_ref()
                .is_some_and(|grant| !grant.allowed())
        {
            self.stopped = true;
            return Err("Plugin stopped.".into());
        }
        if self.suspended != matches!(event, Event::Resume) {
            return Err("Unexpected plugin lifecycle transition.".into());
        }
        // Receipts apply only to the current frame and are single use.
        if let Event::PasteDone(id, _) = &event
            && !self.store.data().effects.iter().any(|p| {
                p["kind"] == "paste" && p["complete"] == true && p["request"].as_u64() == Some(*id)
            })
        {
            return Err("Unknown paste receipt.".into());
        }
        let suspending = matches!(event, Event::Suspend);
        if suspending {
            self.store.data_mut().clipboard = None;
        }
        self.store.data_mut().effects.clear();
        self.store.data_mut().remaining = PAYLOAD * 4;
        self.store.data_mut().disk_budget = PAYLOAD * 16;
        self.store.data_mut().store_calls = 128;
        let result = self
            .step(Some(event))
            .map_err(|e| format!("plugin stopped: {e}"));
        self.suspended = suspending && result.is_ok();
        if result.is_err() {
            self.stopped = true;
            self.mem.data_mut(&mut self.store).fill(0);
        }
        result
    }
    /// Finalize a desktop session. Do not wake a guest already suspended.
    pub fn retire(&mut self) {
        if !self.stopped && !self.suspended {
            let _ = self.send(Event::Suspend);
        }
        self.stopped = true;
        self.store.data_mut().queue.pending.clear();
        self.store.data_mut().schedule = Schedule::default();
        self.mem.data_mut(&mut self.store).fill(0);
    }

    pub fn open(home: &Path, key: &str) -> Result<(Self, Json), String> {
        Self::prepare(home, key)?.launch()
    }
    pub fn prepare(home: &Path, key: &str) -> Result<Prepared, String> {
        Self::prepare_with_argument(home, key, "")
    }
    pub fn prepare_with_argument(home: &Path, key: &str, arg: &str) -> Result<Prepared, String> {
        Self::prepare_in(home, key, arg, Environment::default())
    }

    pub fn prepare_in(
        home: &Path,
        key: &str,
        arg: &str,
        environment: Environment,
    ) -> Result<Prepared, String> {
        Self::prepare_tracked(home, key, arg, environment, None)
    }
    pub fn prepare_tracked(
        home: &Path,
        key: &str,
        arg: &str,
        environment: Environment,
        history: Option<(TrapHistory, TrapHistory)>,
    ) -> Result<Prepared, String> {
        if arg.len() > 2048 {
            return Err("Argument too long.".into());
        }
        let (slug, name) = key
            .strip_prefix("ext:")
            .and_then(|s| s.split_once('/'))
            .filter(|(s, n)| id(s) && id(n))
            .ok_or("Invalid command ID.")?;
        let off = crate::extensions::disabled(&home.join("config"));
        if off.contains(slug) || off.contains(&format!("{slug}/{name}")) {
            return Err("Plugin or command is disabled.".into());
        }
        let dir = directories(home)
            .into_iter()
            .find(|dir| dir.file_name().and_then(|s| s.to_str()) == Some(slug))
            .ok_or("Plugin is not installed.")?;
        let origin = Origin {
            home: home.to_path_buf(),
            generation: crate::extensions::lifecycle::generation(&home.join("config"), slug)?,
            metadata: dir
                .symlink_metadata()
                .map_err(|_| "Plugin directory unavailable.")?,
            dir,
        };
        let (mut p, raw, binary, module) = load(&origin.dir)?;
        if !origin.current() {
            return Err("Plugin installation changed during loading.".into());
        }
        if slug != p.slug {
            return Err("Unexpected plugin slug.".into());
        }
        let storage = || {
            let mut store = Storage::new(home, slug, &raw, &binary);
            store.origin = Some(origin.clone());
            store
        };
        if p.requests_store {
            p.storage = Some(storage());
        }
        let (invocation, prior) = if let Some((previous, next)) = history {
            let run = trap::Invocation::new(&origin, storage().fingerprint, next);
            let info = run.previous(previous);
            (Some(run), info)
        } else {
            (None, None)
        };
        let input = p.input_for(name, arg, environment, prior, None)?;
        p.style = p.styles.remove(name).unwrap_or_default();
        let root = p
            .commands
            .iter()
            .find(|(n, mode)| n == name && matches!(mode.as_str(), "widget" | "inline"))
            .map(|(_, mode)| {
                let mut grant = storage();
                grant.root = home.join("data").join(format!("root-{mode}-{slug}+{name}"));
                grant
            });
        let refresh = if root.is_some() {
            std::str::from_utf8(&raw)
                .ok()
                .and_then(|s| toml::from_str::<toml::Value>(s).ok())
                .and_then(|v| {
                    v.get("widgets")?
                        .as_array()?
                        .iter()
                        .find(|w| w.get("name").and_then(toml::Value::as_str) == Some(name))?
                        .get("refresh_s")?
                        .as_integer()
                })
                .unwrap_or(60)
                .clamp(60, 86400) as u64
        } else {
            60
        };
        Ok(Prepared {
            invocation,
            log_origin: Some(origin),
            module,
            p,
            input,
            root,
            refresh,
        })
    }
}
pub struct Prepared {
    invocation: Option<trap::Invocation>,
    log_origin: Option<Origin>,
    refresh: u64,
    root: Option<Storage>,
    module: Module,
    p: Pack,
    input: Init,
}
impl Prepared {
    pub fn root_grant(&self) -> Option<Storage> {
        self.root.clone()
    }
    pub fn isolated_root(mut self) -> Result<Self, String> {
        let grant = self
            .root
            .take()
            .filter(Storage::allowed)
            .ok_or("Root integration has not been approved for this build.")?;
        self.p.root_grant = Some(grant);
        self.log_origin = None;
        self.p.review = false;
        self.p.storage = None;
        self.p.clipboard = None;
        Ok(self)
    }
    pub fn storage(&self) -> Option<Storage> {
        self.p.storage.clone()
    }
    pub fn review_requests(mut self) -> Self {
        self.p.review = self.p.root_grant.is_none();
        self
    }
    pub fn with_clipboard(mut self, text: String) -> Result<Self, String> {
        if text.len() > 16384 || self.p.clipboard.is_none() {
            return Err("Clipboard text unavailable or too long.".into());
        }
        self.p.clipboard = Some(text);
        Ok(self)
    }
    pub fn launch(self) -> Result<(Session, Json), String> {
        let mut state = Session::start_tracked(&self.module, &self.p, self.input, self.invocation)
            .map_err(|e| e.to_string())?;
        state.log_origin = self.log_origin;
        let mut view = state.step(None).map_err(|e| e.to_string())?;
        if view["view"] == "widget" {
            view["metadata"]["refresh_s"] = json!(self.refresh);
        }
        Ok((state, view))
    }
}
fn execute(module: &Module, p: &Pack, input: Init, query: Option<&str>) -> Wasm<Json> {
    Session::start(module, p, input)?.step(query.map(Event::Query))
}

fn bounded_read(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= max)
    {
        return Err("missing or oversized plugin file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(|_| "cannot read plugin file")?;
    if bytes.len() as u64 > max {
        return Err("oversized plugin file".into());
    }
    Ok(bytes)
}
fn engine() -> Engine {
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    Engine::new(&cfg)
}

fn load(dir: &Path) -> Result<(Pack, Vec<u8>, Vec<u8>, Module), String> {
    let raw = bounded_read(&dir.join("switchblade.toml"), 1024 * 1024)?;
    let p = Pack::parse(std::str::from_utf8(&raw).map_err(|_| "non-UTF-8 plugin manifest")?)?;
    let bytes = bounded_read(&dir.join(&p.wasm), 16 * 1024 * 1024)?;
    if !bytes.starts_with(b"\0asm") {
        return Err("expected a binary WebAssembly module".into());
    }
    let module = Module::new(&engine(), &bytes[..])
        .map_err(|e| format!("invalid or unsupported WASM module: {e}"))?;
    validate(&module, p.mb)?;
    Ok((p, raw, bytes, module))
}

fn directories(home: &Path) -> Vec<std::path::PathBuf> {
    let mut result = Vec::new();
    for sub in ["config/extensions", "config/plugins", "extensions"] {
        let root = home.join(sub);
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut list = entries
            .take(256)
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect::<Vec<_>>();
        list.sort();
        result.extend(list);
    }
    result
}
/// Scan permission markers only. Revalidate the exact module before execution.
pub fn root_catalog(home: &Path) -> Vec<(String, u64)> {
    let root = home.join("data");
    if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return vec![];
    }
    let Ok(entries) = fs::read_dir(root) else {
        return vec![];
    };
    let mut result = Vec::new();
    for entry in entries.take(4096).flatten() {
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        let Some(key) = file.strip_suffix(".grant") else {
            continue;
        };
        let widget = key.starts_with("root-widget-");
        let Some((slug, name)) = key
            .strip_prefix("root-inline-")
            .or_else(|| key.strip_prefix("root-widget-"))
            .and_then(|v| v.split_once('+'))
            .filter(|(s, n)| id(s) && id(n))
        else {
            continue;
        };
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        result.push((format!("ext:{slug}/{name}"), if widget { 60 } else { 0 }));
        if result.len() >= 256 {
            break;
        }
    }
    result.sort();
    result
}
pub fn installed(home: &Path) -> Vec<(String, String, String)> {
    let off = crate::extensions::disabled(&home.join("config"));
    catalog(home)
        .into_iter()
        .filter(|(id, _, _)| {
            let key = id.trim_start_matches("ext:");
            key.split_once('/')
                .is_some_and(|(slug, _)| !off.contains(slug) && !off.contains(key))
        })
        .collect()
}
pub(crate) fn catalog(home: &Path) -> Vec<(String, String, String)> {
    let mut result = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for path in directories(home) {
        let Some(slug) = path.file_name().and_then(|s| s.to_str()).filter(|s| id(s)) else {
            continue;
        };
        if !seen.insert(slug.to_owned()) {
            continue;
        }
        let Ok(buf) = bounded_read(&path.join("switchblade.toml"), 1024 * 1024) else {
            continue;
        };
        let Ok(raw) = std::str::from_utf8(&buf) else {
            continue;
        };
        let Ok(pack) = Pack::parse(raw) else { continue };
        if pack.slug != slug
            || !path
                .join(&pack.wasm)
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
        {
            continue;
        }
        let Ok(manifest) = toml::from_str::<toml::Value>(raw) else {
            continue;
        };
        for group in ["commands", "widgets"] {
            for row in manifest
                .get(group)
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .take(128)
            {
                let Some(name) = crate::extensions::command_name(row) else {
                    continue;
                };
                let title = sanitized(
                    row.get("title")
                        .and_then(toml::Value::as_str)
                        .unwrap_or(name),
                );
                let kw = row
                    .get("keywords")
                    .and_then(toml::Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(toml::Value::as_str)
                    .unwrap_or(name);
                result.push((format!("ext:{slug}/{name}"), title, sanitized(kw)));
                if result.len() == 1024 {
                    return result;
                }
            }
        }
    }
    result
}

pub fn install(home: &Path, source: &Path) -> Result<String, String> {
    Installation::prepare(source, None)?.apply(home)
}

/// Keep the reviewed bytes stable across an interactive confirmation.
pub(crate) struct Installation {
    pack: Pack,
    raw: Vec<u8>,
    bytes: Vec<u8>,
}

impl Installation {
    pub(crate) fn prepare(source: &Path, expected: Option<&str>) -> Result<Self, String> {
        let (pack, raw, bytes, _) = load(source)?;
        if expected.is_some_and(|s| s.as_bytes() != raw.as_slice()) {
            return Err("Manifest changed during review.".into());
        }
        Ok(Self { pack, raw, bytes })
    }
    pub(crate) fn apply(self, home: &Path) -> Result<String, String> {
        let Self { pack, raw, bytes } = self;
        crate::extensions::lifecycle::publish(
            &home.join("config"),
            &pack.slug,
            &[(&pack.wasm, &bytes), ("switchblade.toml", &raw)],
        )?;
        Ok(json!({"installed":pack.slug,"commands":pack.commands.len()}).to_string())
    }
}
/// Check the declarations without loading, compiling or running a WebAssembly module.
pub(crate) fn validate_manifest(raw: &str) -> Result<(), String> {
    Pack::parse(raw).map(|_| ())
}

/// Only the explicit local CLI path supplies this reader. Never sample a
/// platform clipboard or pass a system selection to a root provider.
fn selection_input(p: &Pack, name: &str, arg: &str, reader: impl Read) -> Result<Init, String> {
    if !p.selection
        || !p
            .commands
            .iter()
            .any(|(n, mode)| n == name && !matches!(mode.as_str(), "inline" | "widget"))
    {
        return Err("selection requires a foreground command with selection permission".into());
    }
    let mut text = String::new();
    reader
        .take((PAYLOAD + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| "expected a UTF-8 selection")?;
    if text.len() > PAYLOAD {
        return Err("selection exceeds plugin input limit".into());
    }
    p.input_for(name, arg, Environment::default(), None, Some(&text))
}

pub fn cli_with_selection(args: &[String], reader: impl Read) -> Result<String, String> {
    let [dir, name, rest @ ..] = args else {
        return Err("expected plugin run --selection-stdin DIR NAME [ARG]".into());
    };
    let (mut p, _, _, module) = load(Path::new(dir))?;
    let input = selection_input(&p, name, &rest.join(" "), reader)?;
    p.style = p.styles.remove(name).unwrap_or_default();
    execute(&module, &p, input, None)
        .map(|j| j.to_string())
        .map_err(|e| format!("plugin stopped: {e}"))
}

pub fn cli(args: &[String]) -> Result<String, String> {
    let (dir, run) = match args {
        [op, dir] if op == "validate" => (dir, None),
        [op, dir, name, rest @ ..] if op == "run" => (dir, Some((name, rest.join(" ")))),
        _ => return Err("expected plugin validate DIR or plugin run DIR NAME [ARG]".into()),
    };
    let dir = Path::new(dir);
    let (mut p, _, _, module) = load(dir)?;
    if let Some((name, arg)) = run {
        let input = p.input(name, &arg)?;
        p.style = p.styles.remove(name).unwrap_or_default();
        execute(
            &module,
            &p,
            input,
            p.commands
                .iter()
                .any(|(n, m)| n == name && m == "inline")
                .then_some(arg.as_str()),
        )
        .map(|j| j.to_string())
        .map_err(|e| format!("plugin stopped: {e}"))
    } else {
        Ok(json!({"slug":p.slug,"abi":1,"memory_mb":p.mb,"commands":p.commands,"clipboard_preview":p.copy,"notification_preview":p.notify,"store_requested":p.requests_store}).to_string())
    }
}

#[cfg(test)]
mod test_guest;

#[cfg(test)]
mod tests {
    use super::test_guest::GUEST_WASM;
    use super::*;
    const SAMPLE: &str = r#"schema=2
abi=1
slug="test"
version="1"
wasm="plugin.wasm"
[capabilities]
notify=true
[[commands]]
name="show"
mode="no-view"
"#;
    #[test]
    fn explicit_selection_is_scoped_to_a_granted_command() {
        let mut pack = Pack::parse(SAMPLE).unwrap();
        let mut source = std::io::Cursor::new("日本語\n");
        assert!(selection_input(&pack, "show", "", &mut source).is_err());
        assert_eq!(source.position(), 0);
        pack = Pack::parse(&SAMPLE.replace("notify=true", "notify=true\nselection=true")).unwrap();
        assert!(selection_input(&pack, "missing", "", &mut source).is_err());
        assert_eq!(source.position(), 0);
        let frame = selection_input(&pack, "show", "arg", &mut source)
            .unwrap()
            .bytes;
        let mut d = Decoder::new(&frame);
        let mut found = false;
        for _ in 0..d.map().unwrap().unwrap() {
            if d.str().unwrap() == "sel" {
                assert_eq!(d.str().unwrap(), "日本語\n");
                found = true;
            } else {
                d.skip().unwrap();
            }
        }
        assert!(found);
        assert_eq!(d.position(), frame.len());
        assert!(selection_input(&pack, "show", "", &[0xff][..]).is_err());
        assert!(selection_input(&pack, "show", "", std::io::repeat(b'x')).is_err());
        pack.commands[0].1 = "inline".into();
        assert!(selection_input(&pack, "show", "", &b"x"[..]).is_err());
    }

    const GUEST: &str = r#"(module
        (import "env" "plugin_input_read" (func $read (param i32 i32) (result i32)))
        (import "env" "plugin_output_write" (func $write (param i32 i32)))
        (import "env" "plugin_host_call" (func $call (param i32 i32 i32) (result i32)))
        (import "env" "plugin_host_reply" (func $reply (param i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "\a1\61t\64none")
        (data (i32.const 16) "\a1\61m\62hi")
        (func (export "plugin_abi_version") (result i32) i32.const 1)
        (func (export "plugin_init") (param i32) (result i64)
            i32.const 32 local.get 0 call $read drop
            i32.const 30 i32.const 16 i32.const 6 call $call drop
            i32.const 32 i32.const 16 call $reply drop
            i64.const 1)
        (func (export "plugin_update") (param i64 i32) (result i32) i32.const 0)
        (func (export "plugin_view") (param i64 i32) (result i32)
            i32.const 0 i32.const 8 call $write i32.const 0))"#;
    fn run(wat: &str, raw: &str) -> Result<Json, String> {
        let p = Pack::parse(raw)?;
        let m = Module::new(&engine(), wat).unwrap();
        validate(&m, p.mb)?;
        execute(&m, &p, p.input("show", "")?, Some("query")).map_err(|e| e.to_string())
    }
    #[test]
    fn environment_preserves_the_default_encoding_and_optional_motion_flag() {
        for light in [false, true] {
            for reduced_motion in [false, true] {
                let mut bytes = Encoder::new(Vec::new());
                Environment {
                    light,
                    reduced_motion,
                }
                .encode(&mut bytes);
                let raw = bytes.into_writer();
                let mut d = Decoder::new(&raw);
                assert_eq!(d.map().unwrap(), Some(if reduced_motion { 3 } else { 2 }));
                assert_eq!(d.str().unwrap(), "p");
                assert_eq!(d.str().unwrap(), std::env::consts::OS);
                assert_eq!(d.str().unwrap(), "th");
                assert_eq!(d.str().unwrap(), if light { "light" } else { "dark" });
                if reduced_motion {
                    assert_eq!(d.str().unwrap(), "rm");
                    assert!(d.bool().unwrap());
                }
                assert_eq!(d.position(), raw.len());
            }
        }
    }
    #[test]
    fn oversized_random_request_returns_typed_error_and_empty_request_still_works() {
        let pack = Pack::parse(SAMPLE).unwrap();
        let module = Module::new(&engine(), GUEST).unwrap();
        let mut session = Session::start(&module, &pack, pack.input("show", "").unwrap()).unwrap();
        let host = session.store.data_mut();
        host.allow = true;
        host.dispatch(61, b"\xa1\x61n\x19\x10\x01", 0).unwrap();
        let mut d = Decoder::new(&host.reply);
        assert_eq!(d.map().unwrap(), Some(2));
        assert_eq!(d.str().unwrap(), "t");
        assert_eq!(d.str().unwrap(), "err");
        assert_eq!(d.str().unwrap(), "e");
        assert_eq!(d.map().unwrap(), Some(2));
        assert_eq!(d.str().unwrap(), "k");
        assert_eq!(d.str().unwrap(), "invalid_input");
        assert_eq!(d.str().unwrap(), "d");
        assert_eq!(
            d.str().unwrap(),
            "random byte request exceeds MAX_RANDOM_BYTES"
        );
        assert_eq!(d.position(), host.reply.len());
        host.dispatch(61, b"\xa2\x61x\xf5\x61n\x00", 0).unwrap();
        assert_eq!(host.reply, b"\xa2\x61t\x61b\x61v\x40");
        assert!(host.dispatch(61, b"\xa1\x61n\x00\x00", 0).is_err());
        assert!(host.dispatch(61, b"\xa2\x61n\x00\x61n\x00", 0).is_err());
    }
    #[test]
    fn web_preview_and_manual_input() {
        let allowed = vec!["https://".to_owned()];
        assert_eq!(
            approved_web_link("https://example.org", &allowed).as_deref(),
            Some("https://example.org/")
        );
        for url in [
            "file:///x",
            "http://example.org",
            "https://a@example.org",
            "https://foo\\bar",
            "https:///example.org",
            "https://a\nb",
        ] {
            assert!(approved_web_link(url, &allowed).is_none());
        }
        let mut p =
            Pack::parse(&SAMPLE.replace("notify=true", "clipboard='read'\nopen=['https://']"))
                .unwrap();
        assert_eq!(p.schemes, allowed);
        p.clipboard = Some("a日本".into());
        let module = Module::new(&engine(), GUEST).unwrap();
        let mut session = Session::start(&module, &p, p.input("show", "").unwrap()).unwrap();
        let host = session.store.data_mut();
        host.allow = true;
        host.dispatch(10, b"\xa1\x61n\x02", 0).unwrap();
        assert_eq!(host.reply, b"\xa2\x61t\x64clip\x61c\xa1\x61t\x61a");
        host.dispatch(40, b"\xa1\x61u\x73https://example.org", 0)
            .unwrap();
        assert_eq!(host.effects[0]["text"], "https://example.org/");
        host.dispatch(41, b"\xa0", 0).unwrap();
        assert_eq!(host.effects[1]["kind"], "close");
    }
    #[test]
    #[ignore = "requires the compiled stream SDK example"]
    fn sdk_stream_round_trip() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("sdk/target/wasm32-unknown-unknown/release/examples/stream.wasm");
        let bytes = fs::read(example).unwrap();
        let module = Module::new(&engine(), &bytes[..]).unwrap();
        let mut pack =
            Pack::parse(&SAMPLE.replace("notify=true", "notify=true\nhttp=['example.invalid']"))
                .unwrap();
        pack.review = true;
        for approve in [false, true] {
            let mut guest =
                Session::start(&module, &pack, pack.input("show", "").unwrap()).unwrap();
            let (&id, request) = guest.store.data().queue.pending.first_key_value().unwrap();
            assert_eq!(request.url, "https://example.invalid/fixture");
            assert!(request.stream);
            // Replay the network boundary locally, including non-UTF-8 content.
            let (view, expected) = if approve {
                guest.send(Event::HttpHead(id, 200)).unwrap();
                guest.send(Event::HttpChunk(id, b"hello")).unwrap();
                guest.send(Event::HttpChunk(id, &[0, 255])).unwrap();
                (
                    guest.send(Event::HttpFinished(id, 200)).unwrap(),
                    "Received 7 bytes",
                )
            } else {
                let url = request.url.clone();
                (
                    guest
                        .review_get(id, &url, false, &Default::default())
                        .unwrap(),
                    "Request incomplete",
                )
            };
            assert!(guest.store.data().queue.pending.is_empty());
            assert_eq!(view["previews"], json!([{"kind":"toast","text":expected}]));
        }
        let buffered = || pack.input("show", "buffered").unwrap();
        let mut guest = Session::start(&module, &pack, buffered()).unwrap();
        let pending = &guest.store.data().queue.pending;
        assert_eq!(pending.len(), 1);
        let (&id, request) = pending.first_key_value().unwrap();
        assert_eq!(id, 2);
        assert!(!request.stream);
        assert_eq!(
            request.url,
            "https://example.invalid/fixture?topic=one+two&topic=%E4%B8%89"
        );
        let view = guest
            .send(Event::Http(id, Some((200, b"\xff\x00x")), true))
            .unwrap();
        assert_eq!(
            view["previews"],
            json!([{"kind":"toast","text":"Received 3 bytes"}])
        );
        assert!(guest.store.data().queue.pending.is_empty());

        // The guest cannot enqueue either request in a session lacking review.
        let input = buffered();
        pack.review = false;
        assert!(Session::start(&module, &pack, input).is_err());
    }

    #[test]
    fn http_stream_stays_pending_until_the_terminal_event() {
        let mut pack = Pack::parse(SAMPLE).unwrap();
        pack.review = true;
        pack.domains = vec!["example.org".into()];
        let module = Module::new(&engine(), GUEST).unwrap();
        let mut guest = Session::start(&module, &pack, pack.input("show", "").unwrap()).unwrap();
        let id = guest
            .store
            .data_mut()
            .queue
            .enqueue(b"\xa2au\x73https://example.orgasfstream")
            .unwrap();
        let frame = guest.send(Event::HttpHead(id, 200)).unwrap();
        assert_eq!(frame["metadata"]["requests"][0]["stream"], true);
        for chunk in [b"first".as_slice(), b"second"] {
            guest.send(Event::HttpChunk(id, chunk)).unwrap();
            assert!(guest.store.data().queue.pending.contains_key(&id));
        }
        let final_view = guest.send(Event::HttpFinished(id, 200)).unwrap();
        assert!(final_view["metadata"]["requests"].is_null());
        assert!(guest.send(Event::HttpChunk(id, b"late")).is_err());
    }

    #[test]
    fn call_permission_and_cbor_view() {
        let j = run(GUEST, SAMPLE).unwrap();
        assert_eq!(j["view"], "none");
        assert_eq!(j["previews"][0]["text"], "hi");
        let denied = run(GUEST, &SAMPLE.replace("true", "false")).unwrap();
        assert_eq!(denied["previews"], json!([]));
    }
    #[test]
    fn isolated_install_and_update() {
        let home =
            std::env::temp_dir().join(format!("silex-session-{}", getrandom::u64().unwrap()));
        let src = home.join("source");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("switchblade.toml"), SAMPLE).unwrap();
        fs::write(src.join("plugin.wasm"), GUEST_WASM).unwrap();
        install(&home, &src).unwrap();
        assert!(install(&home, &src).is_err());
        assert_eq!(
            installed(&home),
            vec![(
                "ext:test/show".to_string(),
                "show".to_string(),
                "show".to_string()
            )]
        );
        let manage = |op: &str, id: &str| {
            crate::extensions::cli(&[op.into(), id.into()], &home.join("config")).unwrap()
        };
        manage("disable", "test/show");
        assert!(installed(&home).is_empty());
        assert!(Session::open(&home, "ext:test/show").is_err());
        let pack: Json = serde_json::from_str(&manage("inspect", "test")).unwrap();
        assert_eq!(pack["commands"][0]["enabled"], false);
        manage("disable", "test");
        manage("enable", "test/show");
        assert!(installed(&home).is_empty());
        manage("enable", "test");
        assert_eq!(installed(&home).len(), 1);
        assert!(Session::open(&home, "ext:../show").is_err());
        assert!(
            Session::prepare(&home, "ext:test/show")
                .unwrap()
                .storage()
                .is_none()
        );
        let (mut session, first) = Session::open(&home, "ext:test/show").unwrap();
        assert_eq!(first["previews"][0]["text"], "hi");
        for msg in [
            Event::Back,
            Event::Refresh,
            Event::End,
            Event::Query("abc"),
            Event::Action("refresh", "row"),
            Event::Select("row"),
        ] {
            assert_eq!(session.send(msg).unwrap()["previews"], json!([]));
        }
        let (mut leaving, _) = Session::open(&home, "ext:test/show").unwrap();
        assert_eq!(Event::Suspend.payload().unwrap(), b"\xa1\x61t\x67suspend");
        assert_eq!(leaving.send(Event::Suspend).unwrap(), Json::Null);
        assert!(leaving.store.data().effects.is_empty());
        assert!(leaving.send(Event::Refresh).is_err());
        assert!(leaving.send(Event::Suspend).is_err());
        assert_eq!(Event::Resume.payload().unwrap(), b"\xa1\x61t\x66resume");
        assert!(leaving.send(Event::Resume).is_ok());
        assert!(leaving.send(Event::Resume).is_err());
        assert!(leaving.send(Event::Refresh).is_ok());
        assert_eq!(
            Event::PasteDone(7, true).payload().unwrap(),
            b"\xa2\x61t\x65pdone\x61i\x07"
        );
        assert_eq!(
            Event::PasteDone(7, false).payload().unwrap(),
            b"\xa3\x61t\x65pdone\x61i\x07\x63err\xa1\x61k\x66denied"
        );
        leaving
            .store
            .data_mut()
            .effects
            .push(json!({"kind":"paste","request":7,"complete":true}));
        assert!(leaving.send(Event::PasteDone(8, true)).is_err());
        assert!(leaving.send(Event::PasteDone(7, false)).is_ok());
        assert!(leaving.send(Event::PasteDone(7, true)).is_err());
        leaving.retire();
        assert!(leaving.mem.data(&leaving.store).iter().all(|b| *b == 0));
        assert!(leaving.send(Event::Refresh).is_err());
        assert!(leaving.send(Event::Suspend).is_err());
        assert!(session.send(Event::Query(&"a".repeat(PAYLOAD))).is_err());
        assert!(session.send(Event::Refresh).is_err());
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn fallback_without_config_stays_read_only_until_granted_and_retires_on_purge() {
        let home =
            std::env::temp_dir().join(format!("silex-fallback-{}", getrandom::u64().unwrap()));
        let src = home.join("extensions/test");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("switchblade.toml"),
            SAMPLE.replace("notify=true", "notify=true\nstore=true"),
        )
        .unwrap();
        fs::write(src.join("plugin.wasm"), GUEST_WASM).unwrap();
        let prepare = || {
            Session::prepare(&home, "ext:test/show")
                .unwrap()
                .storage()
                .unwrap()
        };
        let fallback = prepare();
        assert!(!home.join("config").exists());
        assert!(!home.join("data").exists());
        fallback.set(true).unwrap();
        assert!(fallback.allowed());
        install(&home, &src).unwrap();
        assert!(!fallback.allowed());
        let grant = home.join("data/plugin-test.grant");
        let approved = fs::read(&grant).unwrap();
        let remove = ["ext", "remove", "test"].map(String::from);
        crate::extensions::lifecycle::cli(&home, &remove, false)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(&grant).unwrap(), approved);
        assert!(fallback.set(false).is_err());
        let reopened = prepare();
        assert!(reopened.allowed());
        install(&home, &src).unwrap();
        let args = ["ext", "remove", "test", "--purge"].map(String::from);
        crate::extensions::lifecycle::cli(&home, &args, false)
            .unwrap()
            .unwrap();
        assert!(fallback.set(true).is_err());
        assert!(reopened.set(true).is_err());
        assert!(!grant.exists());
        assert!(!prepare().allowed());
        assert_eq!(fs::read(src.join("plugin.wasm")).unwrap(), GUEST_WASM);
        prepare().set(true).unwrap();
        assert!(!fallback.allowed());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn stale_session_cannot_restore_grants_or_logs_after_purge_and_reinstall() {
        let home = std::env::temp_dir().join(format!("silex-purge-{}", getrandom::u64().unwrap()));
        let src = home.join("source");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("switchblade.toml"),
            SAMPLE.replace("notify=true", "notify=true\nstore=true"),
        )
        .unwrap();
        fs::write(src.join("plugin.wasm"), GUEST_WASM).unwrap();
        install(&home, &src).unwrap();
        let prepared = Session::prepare(&home, "ext:test/show").unwrap();
        let store = prepared.storage().unwrap();
        let (mut session, _) = prepared.launch().unwrap();
        session
            .store
            .data_mut()
            .logs
            .push_back(logs::Entry::new("info", "started"));
        let lock = crate::extensions::lifecycle::guard(&home.join("config"), "test").unwrap();
        assert!(store.set(true).is_err());
        assert!(!home.join("data").exists());
        drop(lock);
        store.set(true).unwrap();
        let args = ["ext", "remove", "test", "--purge"].map(String::from);
        crate::extensions::lifecycle::cli(&home, &args, false)
            .unwrap()
            .unwrap();
        install(&home, &src).unwrap();
        assert!(store.set(true).is_err());
        assert!(!home.join("data/plugin-test.grant").exists());
        drop(session);
        assert!(!home.join("share/plugin-test.log").exists());
        let prepared = Session::prepare(&home, "ext:test/show").unwrap();
        prepared.storage().unwrap().set(true).unwrap();
        assert!(!store.allowed());
        let (mut session, _) = prepared.launch().unwrap();
        session
            .store
            .data_mut()
            .logs
            .push_back(logs::Entry::new("info", "ready"));
        drop(session);
        assert!(
            fs::read_to_string(home.join("share/plugin-test.log"))
                .unwrap()
                .ends_with("[INFO] ready\n")
        );
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn grant_revoke_and_atomic_storage() {
        let home = std::env::temp_dir().join(format!("silex-store-{}", getrandom::u64().unwrap()));
        let store = Storage::new(&home, "example", b"m", b"wasm");
        let mut budget = PAYLOAD * 16;
        let commit = b"\xa2\x61r\x00\x61o\x82\xa2\x61k\x61b\x61v\x41B\xa2\x61k\x61a\x61v\x41A";
        assert_eq!(store.request(21, commit, &mut budget), Err("denied"));
        assert!(!home.exists());
        store.set(true).unwrap();
        assert!(store.allowed());
        for other in [
            Storage::new(&home, "another", b"m", b"wasm"),
            Storage::new(&home, "example", b"m", b"new"),
            Storage::new(&home, "example", b"mm", b"wasm"),
        ] {
            assert!(!other.allowed());
        }
        let path = store.root.with_extension("kv");
        store.request(21, commit, &mut budget).unwrap();
        let encoded = fs::read_to_string(&path).unwrap();
        assert_eq!(encoded, "a261720161658282616141418261624142");
        assert_eq!(store.request(21, commit, &mut budget), Err("conflict"));
        assert_eq!(fs::read_to_string(&path).unwrap(), encoded);
        assert_eq!(
            store.request(20, b"\xa1\x61k\x61b", &mut budget).unwrap(),
            b"\xa2\x61t\x62ob\x61v\x41B"
        );
        let rows = store
            .request(22, b"\xa2\x61a\x61a\x61l\x02", &mut budget)
            .unwrap();
        assert_eq!(rows, b"\xa2\x61t\x63ent\x61v\x81\xa2\x61k\x61b\x61v\x41B");
        assert!(
            store
                .request(24, b"\xa0", &mut budget)
                .unwrap()
                .starts_with(b"\xa3\x61t\x63use\x61u\x04")
        );
        store.request(23, b"\xa1\x61p\x61a", &mut budget).unwrap();
        assert_eq!(
            store.request(20, b"\xa1\x61k\x61a", &mut budget).unwrap(),
            b"\xa1\x61t\x62ob"
        );
        store.set(false).unwrap();
        assert_eq!(store.request(24, b"\xa0", &mut budget), Err("denied"));
        store.set(true).unwrap();
        fs::write(&path, b"corrupt").unwrap();
        assert_eq!(store.request(21, commit, &mut budget), Err("io"));
        assert_eq!(fs::read(&path).unwrap(), b"corrupt");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn widget_uses_local_icons_and_manifest_fallbacks_in_any_map_order() {
        let guest = GUEST
            .replace(
                r#"(data (i32.const 0) "\a1\61t\64none")"#,
                r#"(data (i32.const 1024) "\a2\62ic\69newspaper\61t\66widget")"#,
            )
            .replace(
                "i32.const 0 i32.const 8 call $write",
                "i32.const 1024 i32.const 23 call $write",
            );
        let manifest = SAMPLE.replace("slug=", "icon='globe'\ntitle='News'\ntint='yellow'\nslug=");
        let result = run(&guest, &manifest).unwrap();
        assert_eq!(result["metadata"]["icon"], "newspaper");
        assert_eq!(result["metadata"]["tint"], "amber");
        assert_eq!(result["metadata"]["title"], "News");
        let invalid = guest.replace("newspaper", "bad/path!");
        assert_eq!(
            run(&invalid, &manifest).unwrap()["metadata"]["icon"],
            "globe"
        );
        assert_eq!(
            run(&invalid, SAMPLE).unwrap()["metadata"]["icon"],
            "puzzlepiece.extension.fill"
        );
    }
    #[test]
    fn icon_tiles_accept_catalog_names_and_discard_external_references() {
        let mut items = vec![];
        let bytes =
            b"\x83\xa2\x62ic\x66number\x62tn\x68 VIOLET \xa2\x62ic\x68a/b.file\x62tn\x67unknown";
        // Include a URL and a known, case-insensitive tint on a separate item.
        let mut encoded = bytes.to_vec();
        encoded.extend_from_slice(b"\xa2\x62ic\x69https://x\x62tn\x64CYAN");
        read_items(&mut Decoder::new(&encoded), &mut items, false).unwrap();
        assert_eq!(
            items,
            vec![
                json!({"icon":"number","tint":"purple"}),
                json!({}),
                json!({"tint":"teal"})
            ]
        );
        let bad = b"\x81\xa1\x62ic\x01";
        assert!(read_items(&mut Decoder::new(bad), &mut items, false).is_err());
    }

    #[test]
    fn section_metadata_after_rows() {
        let bytes = b"\x81\xa2\x62it\x81\xa2\x62kw\x81\x61k\x62md\x63a\nb\x61t\x61S";
        let mut items = Vec::new();
        read_items(&mut Decoder::new(bytes), &mut items, true).unwrap();
        assert_eq!(
            items[0],
            json!({"keywords":["k"],"section":"S","detail":"a\nb"})
        );
        assert_eq!(clean_text("hello\u{202e}\nworld", false), "helloworld");
    }
    #[test]
    fn form_textareas_preserve_lines_in_either_map_order() {
        let bytes = b"\x83\xa3\x61v\x65a\n\tb\x00\x61t\x64area\x61i\x61x\
            \xa3\x61i\x61y\x61t\x64area\x61v\x63a\nb\
            \xa3\x61v\x64a\n\tb\x61i\x61z\x61t\x64text";
        let fields = form_fields(&mut Decoder::new(bytes), false).unwrap();
        assert_eq!(fields[0]["value"], "a\n\tb");
        assert_eq!(fields[1]["value"], "a\nb");
        assert_eq!(fields[2]["value"], "ab");
    }
    #[test]
    fn form_values_and_secret_denial() {
        let bytes = b"\x82\xa3\x61t\x65check\x61i\x61x\x61v\xf5\xa2\x61t\x66secret\x61i\x61s";
        let fields = form_fields(&mut Decoder::new(bytes), false).unwrap();
        assert_eq!(fields[0]["value"], true);
        let event = Event::Field(&fields[0]).payload().unwrap();
        assert_eq!(
            event,
            b"\xa3\x61t\x65field\x61i\x61x\x61v\xa2\x61t\x64bool\x61v\xf5"
        );
        assert!(Event::Submit(&fields).payload().is_err());
        assert!(
            Event::Submit(&fields[..1])
                .payload()
                .unwrap()
                .starts_with(b"\xa2\x61t\x66submit\x61f\x81")
        );
    }
    #[test]
    fn action_icons_are_local_and_custom_prompts_keep_line_breaks() {
        let mut e = Encoder::new(Vec::new());
        e.array(2).unwrap();
        for name in ["number", "https://example.invalid/icon"] {
            e.map(4)
                .unwrap()
                .str("i")
                .unwrap()
                .str("id")
                .unwrap()
                .str("t")
                .unwrap()
                .str("Plain\nTitle")
                .unwrap()
                .str("ic")
                .unwrap()
                .str(name)
                .unwrap()
                .str("cf")
                .unwrap()
                .str("Confirm?\nSecond line\u{202e}")
                .unwrap();
        }
        let rows = actions(&mut Decoder::new(&e.into_writer())).unwrap();
        assert_eq!(rows[0]["icon"], "number");
        assert_eq!(rows[0]["title"], "PlainTitle");
        assert_eq!(rows[0]["confirm"], "Confirm?\nSecond line");
        assert!(rows[1].get("icon").is_none());
    }

    #[test]
    fn init_clock_and_timer_share_a_turn_timestamp() {
        fn timestamps(bytes: &[u8]) -> (u64, u64) {
            let mut d = Decoder::new(bytes);
            let mut now = None;
            let mut mono = None;
            for _ in 0..d.map().unwrap().unwrap() {
                match d.str().unwrap() {
                    "now" => now = Some(d.u64().unwrap()),
                    "mono" => mono = Some(d.u64().unwrap()),
                    _ => d.skip().unwrap(),
                }
            }
            (now.unwrap(), mono.unwrap())
        }
        let pack = Pack::parse(SAMPLE).unwrap();
        let module = Module::new(&engine(), GUEST).unwrap();
        let init = pack.input("show", "").unwrap();
        let first = timestamps(&init.bytes);
        let mut guest = Session::start(&module, &pack, init).unwrap();
        let host = guest.store.data_mut();
        host.allow = true;
        host.dispatch(60, b"", 0).unwrap();
        assert_eq!(timestamps(&host.reply), first);
        host.clock = TurnClock {
            wall_ms: 9000,
            mono_ms: 4200,
        };
        host.dispatch(50, b"\xa1\x62ms\x18\x20", 0).unwrap();
        assert_eq!(host.schedule.wait(4200), Some(32));
        host.clock = TurnClock {
            wall_ms: 9001,
            mono_ms: 4232,
        };
        let tick = host.schedule.due(host.clock).unwrap();
        host.dispatch(60, b"", 0).unwrap();
        assert_eq!(timestamps(&host.reply), (9001, 4232));
        assert_eq!(timestamps(&tick), timestamps(&host.reply));
        let next = pack.input("show", "").unwrap();
        assert!(timestamps(&next.bytes).1 >= first.1);
    }

    #[test]
    fn timer_deadlines_yield_and_quota() {
        let at = |mono_ms| TurnClock {
            wall_ms: 1000,
            mono_ms,
        };
        let mut s = Schedule::default();
        assert_eq!(s.schedule(0, 1, false), Some(1));
        assert_eq!(s.schedule(0, 20, true), Some(2));
        assert_eq!(s.wait(4), Some(12));
        assert!(s.due(at(15)).is_none());
        assert!(s.due(at(16)).unwrap().starts_with(b"\xa5\x61t\x64tick"));
        assert!(s.due(at(2000)).is_some());
        assert!(s.due(at(2000)).is_none());
        s.resume = Some(2001);
        assert_eq!(s.due(at(2001)).unwrap(), b"\xa1\x61t\x64cont");
        for _ in 1..64 {
            assert!(s.schedule(0, 1, false).is_some())
        }
        assert_eq!(s.schedule(0, 1, false), None);
    }
    #[test]
    fn enforce_limits() {
        assert!(Pack::parse(&SAMPLE.replace("plugin.wasm", "../bad.wasm")).is_err());
        assert!(Pack::parse(&format!("{SAMPLE}\n[budget]\nmemory_mb=999")).is_err());
        assert!(run(&GUEST.replace("memory\") 1", "memory\") 300"), SAMPLE).is_err());
        assert!(
            run(
                &GUEST.replace("i64.const 1", "(loop br 0) i64.const 1"),
                SAMPLE
            )
            .is_err()
        );
        assert!(
            run(
                &GUEST.replace("i32.const 8 call $write", "i32.const -1 call $write"),
                SAMPLE
            )
            .is_err()
        );
        assert!(
            run(
                &GUEST.replace("i64.const 1", "i32.const 300 memory.grow drop i64.const 1"),
                SAMPLE
            )
            .is_err()
        );
    }
    #[test]
    fn pure_view_and_import_types() {
        assert!(
            run(
                &GUEST.replace(
                    "i32.const 8 call $write",
                    "i32.const 8 i32.const 0 call $call drop"
                ),
                SAMPLE
            )
            .is_err()
        );
        assert!(run(&GUEST.replace("plugin_host_reply", "unknown"), SAMPLE).is_err());
        assert!(run(&GUEST.replace("plugin_view", "other_export"), SAMPLE).is_err());
    }

    #[test]
    #[ignore = "requires built, unmodified Switchblade v0.1.3 sample modules"]
    fn upstream_samples() {
        let root = std::env::var_os("SILEX_PLUGIN_FIXTURES")
            .expect("set SILEX_PLUGIN_FIXTURES to the built plugins directory");
        let invoke = |name: &str, command: &str, extra: &str| {
            let dir = Path::new(&root).join(name).to_string_lossy().into_owned();
            let args = ["run".to_owned(), dir, command.into(), extra.into()];
            let result = cli(&args).unwrap();
            serde_json::from_str::<Json>(&result).unwrap()
        };
        let coin = invoke("coin-flip", "flip", "");
        assert_eq!(coin["view"], "none");
        assert_eq!(coin["previews"][0]["kind"], "copy");
        assert!(matches!(
            coin["previews"][0]["text"].as_str(),
            Some("Heads" | "Tails")
        ));
        assert_eq!(coin["previews"][1]["kind"], "toast");
        let list = invoke("uuid", "generate", "");
        assert_eq!(list["view"], "list");
        let rows = list["items"].as_array().unwrap();
        assert_eq!(rows.len(), 8);
        for item in rows {
            let bytes = item["title"].as_str().unwrap().as_bytes();
            assert_eq!(bytes.len(), 36);
            assert_eq!(bytes[14], b'4');
            assert!(matches!(bytes[19], b'8' | b'9' | b'a' | b'b'));
        }
        let inline = invoke("uuid", "inline", "uuid");
        assert_eq!(inline["view"], "inline");
        assert_eq!(inline["items"].as_array().unwrap().len(), 1);
        let home = std::env::temp_dir().join(format!("silex-uuid-{}", getrandom::u64().unwrap()));
        install(&home, &Path::new(&root).join("uuid")).unwrap();
        let (mut session, view) = Session::open(&home, "ext:uuid/generate").unwrap();
        let id = view["items"][0]["id"].as_str().unwrap();
        assert_eq!(view["items"][0]["actions"][0]["id"], "copy");
        assert_eq!(view["metadata"]["filter"], "host");
        assert_eq!(
            session.send(Event::Select(id)).unwrap()["items"],
            view["items"]
        );
        let copied = session.send(Event::Action("copy", id)).unwrap();
        assert_eq!(copied["previews"][0]["kind"], "copy");
        assert_eq!(copied["previews"][0]["text"], id);
        assert_ne!(
            session.send(Event::Action("regenerate", "")).unwrap()["items"][0]["id"],
            id
        );
        let prepared = Session::prepare(&home, "ext:uuid/generate").unwrap();
        let grant = prepared.storage().unwrap();
        assert!(!grant.allowed());
        grant.set(true).unwrap();
        let (mut permitted, fresh) = prepared.launch().unwrap();
        assert_eq!(fresh["items"][0]["accessory"], "0 copied");
        permitted.send(Event::Action("copy", "")).unwrap();
        let (_, resumed) = Session::open(&home, "ext:uuid/generate").unwrap();
        assert_eq!(resumed["items"][0]["accessory"], "1 copied");
        grant.set(false).unwrap();
        let (_, offline) = Session::open(&home, "ext:uuid/generate").unwrap();
        assert_eq!(offline["items"][0]["accessory"], "0 copied");
        let source = Session::prepare(&home, "ext:uuid/inline").unwrap();
        let permission = source.root_grant().unwrap();
        assert!(source.isolated_root().is_err());
        permission.set(true).unwrap();
        assert_eq!(root_catalog(&home), vec![("ext:uuid/inline".into(), 0)]);
        let (mut provider, _) = Session::prepare(&home, "ext:uuid/inline")
            .unwrap()
            .isolated_root()
            .unwrap()
            .launch()
            .unwrap();
        let suggestions = provider.send(Event::Query("uuid")).unwrap();
        let value = suggestions["items"][0]["title"].as_str().unwrap();
        let copied = provider.send(Event::Action("copy", value)).unwrap();
        assert_eq!(copied["previews"][0]["text"], value);
        permission.set(false).unwrap();
        assert!(provider.send(Event::Query("uuid")).is_err());
        assert!(root_catalog(&home).is_empty());
        let (mut quick, _) = Session::open(&home, "ext:uuid/inline").unwrap();
        assert_eq!(
            quick.send(Event::Query("uuid")).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(quick.send(Event::Query("no")).unwrap()["items"], json!([]));
        install(&home, &Path::new(&root).join("hackernews")).unwrap();
        let card = Session::prepare(&home, "ext:hackernews/top-story").unwrap();
        let allow_card = card.root_grant().unwrap();
        allow_card.set(true).unwrap();
        let (_, widget) = card
            .review_requests()
            .isolated_root()
            .unwrap()
            .launch()
            .unwrap();
        assert_eq!(widget["metadata"]["refresh_s"], 300);
        assert_eq!(widget["metadata"]["command"], "top");
        assert!(widget["metadata"]["requests"].is_null());
        allow_card.set(false).unwrap();
        let (mut hn, start) = Session::prepare(&home, "ext:hackernews/top")
            .unwrap()
            .review_requests()
            .launch()
            .unwrap();
        assert_eq!(
            start["metadata"]["requests"][0]["url"],
            "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=30"
        );
        let sample = br#"{"hits":[{"objectID":"42","title":"Synthetic story"}]}"#;
        let results = hn.send(Event::Http(1, Some((200, sample)), true)).unwrap();
        assert_eq!(results["items"][0]["title"], "Synthetic story");
        assert_eq!(results["metadata"]["split"], true);
        assert!(results["metadata"]["requests"].is_null());
        let action = hn.send(Event::Action("comments", "42")).unwrap();
        assert_eq!(
            action["previews"][0]["text"],
            "https://news.ycombinator.com/item?id=42"
        );
        assert_eq!(action["previews"][1]["kind"], "close");
        let pending = hn.send(Event::Query("first")).unwrap();
        assert_eq!(pending["metadata"]["requests"][0]["id"], 2);
        let replaced = hn.send(Event::Query("second")).unwrap();
        let requests = replaced["metadata"]["requests"].as_array().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["id"], 3);
        let target = requests[0]["url"].as_str().unwrap();
        let stop = crate::services::Cancel::default();
        assert!(hn.review_get(2, target, false, &stop).is_err());
        let denied = hn.review_get(3, target, false, &stop).unwrap();
        assert!(
            denied["metadata"]["error"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        fs::remove_dir_all(home).unwrap();
        let paste = invoke("uuid", "paste", "");
        assert_eq!(paste["previews"][0]["kind"], "paste");
        assert_eq!(paste["view"], "none");
        assert_eq!(paste["previews"][0]["complete"], true);
        for (name, command, kind) in [
            ("hackernews", "top", "list"),
            ("hackernews", "top-story", "widget"),
            ("github", "prs", "list"),
        ] {
            let offline = invoke(name, command, "");
            assert_eq!(offline["view"], kind);
            assert!(
                offline["metadata"]["error"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
            );
        }
    }
}
