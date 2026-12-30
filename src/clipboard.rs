//! Opt-in clipboard history. Native capture must supply provenance and privacy hints.
mod assets;
pub use assets::Asset;
mod codec;
pub mod demo;
mod policy;
mod query;
pub use policy::Policy;
pub use query::empty_search_hint;

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 262144;
// PNG1 remains the import format. A successful save replaces valid inline
// image payloads with PNG2 references to private, bounded assets.
pub const PNG_PREFIX: &str = "PNG1:";
pub const PNG_BYTES: usize = 4 * 1024 * 1024;
const PNG_FIELD: usize = PNG_BYTES.div_ceil(3) * 4 + PNG_PREFIX.len();
const ROWS: usize = 20000;
const MAX_FILE: u64 = 128 * 1024 * 1024;

#[repr(u8)]
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    #[default]
    Text,
    Link,
    Code,
    Color,
    Image,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Link => "link",
            Self::Code => "code",
            Self::Color => "color",
            Self::Image => "image",
        }
    }
    fn classify(text: &str) -> Self {
        let t = text.trim_ascii();
        if (t.starts_with("http://") || t.starts_with("https://"))
            && !t.bytes().any(|b| b.is_ascii_whitespace())
        {
            return Self::Link;
        }
        if matches!(t.len(), 4 | 5 | 7 | 9)
            && t.starts_with('#')
            && t[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Self::Color;
        }
        if (8..=64).contains(&t.len()) && t.ends_with(')') && !t.contains('\n') {
            let lower = t.to_ascii_lowercase();
            if ["rgb(", "rgba(", "hsl(", "hsla(", "oklch("]
                .iter()
                .any(|p| lower.starts_with(p))
            {
                return Self::Color;
            }
        }
        if ["git ", "curl ", "{ "].iter().any(|p| t.starts_with(p))
            || t.contains('\n')
                && [
                    "fn ", "struct ", "const ", "SELECT ", "import ", "def ", "{", "=>",
                ]
                .iter()
                .any(|p| t.contains(p))
        {
            return Self::Code;
        }
        Self::Text
    }
}

#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Clip {
    pub pinned: bool,
    pub at: i64,
    pub kind: Kind,
    /// A profile-bound reader for a validated PNG2 reference, never a user path.
    pub asset: Option<Asset>,
    /// Inline PNG, managed digest, plain text or inert legacy reference.
    pub text: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub ocr: Option<String>,
    pub app: String,
    pub bundle: String,
    pub rtf: String,
    pub html: String,
    pub link: String,
}

impl Clip {
    pub fn text(text: String, at: i64) -> Self {
        Self {
            kind: Kind::classify(&text),
            text,
            at,
            ..Self::default()
        }
    }
    pub fn png(&self) -> Option<&str> {
        if self.kind == Kind::Image {
            self.text.strip_prefix(PNG_PREFIX)
        } else {
            None
        }
    }
    fn cost(&self) -> u64 {
        let size = if self.png().is_some() {
            assets::REFERENCE_SIZE
        } else {
            self.text.len()
        };
        self.bytes.saturating_add(
            (size
                + self.ocr.as_ref().map_or(0, String::len)
                + self.rtf.len()
                + self.html.len()
                + self.link.len()) as u64,
        )
    }
}

#[derive(Default)]
pub struct History {
    pub items: Vec<Clip>,
    pub skipped: usize,
}
impl History {
    pub fn decode(raw: &str) -> Self {
        let mut h = Self::default();
        let mut seen = HashSet::new();
        for (i, line) in raw.lines().enumerate() {
            if line.is_empty() || (i == 0 && line == codec::HEADER) {
                continue;
            }
            if h.items.len() == ROWS {
                h.skipped += 1;
                break;
            }
            if let Some(c) = codec::parse(line) {
                if seen.insert((c.kind == Kind::Image, c.text.clone())) {
                    h.items.push(c);
                }
            } else {
                h.skipped += 1;
            }
        }
        h
    }
    pub fn encode(&self) -> String {
        let mut s = String::from(codec::HEADER);
        s.push('\n');
        for c in &self.items {
            codec::encode(c, &mut s);
        }
        s
    }
    pub fn record(&mut self, mut clip: Clip, policy: &Policy, concealed: bool) -> bool {
        if concealed
            || clip.text.len()
                > if clip.png().is_some() {
                    PNG_FIELD
                } else {
                    LIMIT
                }
            || clip.text.trim_ascii().is_empty()
            || clip.at.unsigned_abs() >= 1_000_000_000_000_000_000
            || clip.app.len() > 256
            || clip.bundle.len() > 256
        {
            return false;
        }
        let image = clip.kind == Kind::Image;
        clip.asset = None;
        if image {
            if clip.width == 0 || clip.height == 0 || clip.bytes >= 1_000_000_000_000 {
                return false;
            }
            clip.html.clear();
            clip.rtf.clear();
            clip.ocr = clip.ocr.filter(|s| s.len() <= LIMIT);
        } else {
            clip.kind = Kind::classify(&clip.text);
            clip.width = 0;
            clip.height = 0;
            clip.bytes = 0;
            clip.ocr = None;
            if clip.html.len() > LIMIT || clip.html.trim().is_empty() {
                clip.html.clear();
            }
            if clip.rtf.len() > LIMIT || clip.rtf.trim().is_empty() {
                clip.rtf.clear();
            }
        }
        clip.link.clear();
        if !policy.permits(&clip) {
            return false;
        }
        let identity = clip.storage_identity();
        if let Some(i) = self.items.iter().position(|c| {
            (c.kind == Kind::Image) == image && (clip.text == c.text || identity == c.text)
        }) {
            let old = self.items.remove(i);
            clip.pinned = old.pinned;
            clip.link = old.link;
            if image && clip.ocr.is_none() {
                clip.ocr = old.ocr;
            }
        } else if self.items.len() >= ROWS {
            return false;
        }
        self.items.insert(0, clip);
        true
    }
    pub fn prune(&mut self, now: i64, age: i64, max: usize, bytes: u64) {
        let mut count = 0;
        let mut total = 0u64;
        let mut exhausted = false;
        let mut first = true;
        self.items.retain(|c| {
            if !c.pinned && age > 0 && now.saturating_sub(c.at) >= age {
                return false;
            }
            let newest = first;
            first = false;
            if c.pinned {
                return true;
            }
            count += 1;
            total = total.saturating_add(c.cost());
            exhausted |= (max > 0 && count > max) || (bytes > 0 && total > bytes);
            newest || !exhausted
        });
    }
    pub fn search(&self, s: &str, now: i64, offset: i64) -> Vec<usize> {
        self.search_at(s, now, offset, |_| None, |_| offset)
    }
    /// Additional in-memory metadata never becomes part of the stored snapshot.
    pub fn search_with_metadata(
        &self,
        s: &str,
        now: i64,
        offset: i64,
        extra: impl Fn(&Clip) -> Option<String>,
    ) -> Vec<usize> {
        self.search_at(s, now, offset, extra, |at| {
            if now.abs_diff(at) <= 3 * 86400
                && let Some(dt) = chrono::DateTime::from_timestamp(at, 0)
            {
                i64::from(dt.with_timezone(&chrono::Local).offset().local_minus_utc())
            } else {
                offset
            }
        })
    }
    fn search_at(
        &self,
        s: &str,
        now: i64,
        offset: i64,
        extra: impl Fn(&Clip) -> Option<String>,
        offset_at: impl Fn(i64) -> i64,
    ) -> Vec<usize> {
        let query = query::Query::parse(s);
        let mut ids: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, c)| query.matches(c, now, offset, &extra, &offset_at))
            .map(|(i, _)| i)
            .collect();
        ids.sort_by_key(|&i| !self.items[i].pinned);
        ids
    }
    /// IDs index this immutable snapshot. Reject the whole queue if any item cannot be joined.
    pub fn together(&self, ids: &[usize], markdown: bool) -> Result<String, String> {
        if ids.is_empty() {
            return Err("empty queue".into());
        }
        let mut out = String::new();
        for (n, &id) in ids.iter().enumerate() {
            let c = self.items.get(id).ok_or("missing clip")?;
            if c.kind == Kind::Image {
                return Err("cannot combine image clips".into());
            }
            if out.len().saturating_add(c.text.len() * 3 + 3) > MAX_FILE as usize {
                return Err("queue too large".into());
            }
            if n > 0 {
                out.push('\n');
            }
            if markdown {
                out.push_str("- ");
                let normalized = c
                    .text
                    .trim_end_matches(['\r', '\n'])
                    .replace("\r\n", "\n")
                    .replace('\r', "\n");
                for (i, line) in normalized.split('\n').enumerate() {
                    if i > 0 {
                        out.push('\n');
                        if !line.is_empty() {
                            out.push_str("  ");
                        }
                    }
                    out.push_str(line);
                }
            } else {
                out.push_str(&c.text);
            }
        }
        Ok(out)
    }
}
fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

pub(crate) fn load(path: &Path) -> Result<History, String> {
    let mut raw = String::new();
    match path.symlink_metadata() {
        Ok(meta) if !meta.is_file() => return Err("expected a regular clipboard file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(History::default()),
        Err(_) => return Err("clipboard metadata unavailable".into()),
        _ => {}
    }
    File::open(path)
        .map_err(|_| "clipboard unavailable")?
        .take(MAX_FILE + 1)
        .read_to_string(&mut raw)
        .map_err(|_| "cannot read clipboard")?;
    if raw.len() as u64 > MAX_FILE {
        return Err("oversized history".into());
    }
    if !raw.starts_with(codec::HEADER) {
        return Err("unknown history format".into());
    }
    let mut history = History::decode(&raw);
    assets::attach(path, &mut history);
    Ok(history)
}

fn save(path: &Path, h: &History) -> Result<(), String> {
    if h.skipped > 0 {
        return Err("history contains unreadable rows, refusing overwrite".into());
    }
    let mut stage = assets::Stage::new(path);
    let data = stage.encode(h)?;
    let tmp = path.with_extension(format!("{}.new", std::process::id()));
    let mut file = private_options()
        .create_new(true)
        .open(&tmp)
        .map_err(|_| "cannot stage clipboard")?;
    let result = file
        .write_all(data.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    if result.and_then(|_| fs::rename(&tmp, path)).is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("cannot save clipboard".into());
    }
    stage.commit();
    Ok(())
}

fn index(s: &str, len: usize) -> Result<usize, String> {
    s.parse::<usize>()
        .ok()
        .filter(|&i| i < len)
        .ok_or_else(|| "invalid clipboard index".into())
}

/// Explicit, local operations only. Clip contents for insertion arrive on stdin.
pub fn cli(args: &[String], root: &Path) -> Result<String, String> {
    let input = if args.first().is_some_and(|s| s == "add") && args.len() <= 2 {
        let mut text = String::new();
        std::io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|_| "invalid clipboard input")?;
        Some(text)
    } else {
        None
    };
    operation(args, root, None, input.map(|text| Clip::text(text, 0)))
}

/// A single user-initiated text paste, with no inferred source app.
pub fn add_text(root: &Path, text: String) -> Result<(), String> {
    operation(&["add".to_owned()], root, None, Some(Clip::text(text, 0))).map(|_| ())
}

/// A read-only UI snapshot. Writers replace the source file atomically.
pub fn snapshot(root: &Path) -> Result<History, String> {
    let mut history = load(&root.join("clipboard.tsv"))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let (_, age, max, bytes) = rules(root)?;
    history.prune(now, age, max, bytes);
    Ok(history)
}

/// Verify the displayed row under the write lock before changing it.
pub fn edit_selected(root: &Path, i: usize, expected: &Clip, delete: bool) -> Result<(), String> {
    let op = if delete { "delete" } else { "pin" };
    operation(
        &[op.to_owned(), i.to_string()],
        root,
        Some(Expected::Row(expected)),
        None,
    )
    .map(|_| ())
}

/// A native copy with source metadata. Reject concealed or unattributed data.
pub fn add_copy(root: &Path, text: String, source: String, concealed: bool) -> Result<(), String> {
    add_content(root, Clip::text(text, 0), source, concealed)
}

/// All explicit native captures pass through the same source and policy guards.
pub fn add_content(root: &Path, clip: Clip, source: String, concealed: bool) -> Result<(), String> {
    if concealed
        || source.trim().is_empty()
        || source.len() > 256
        || source.contains(char::is_control)
    {
        return Err("clipboard input rejected".into());
    }
    operation(&["add".to_owned(), source], root, None, Some(clip)).map(|_| ())
}

/// Attach OCR only to the exact image the user reviewed. Re-evaluate policy
/// under the same lock as the write. Do not change pin state or ordering.
pub fn save_ocr(root: &Path, i: usize, expected: &Clip, text: String) -> Result<(), String> {
    operation(
        &["ocr".into(), i.to_string()],
        root,
        Some(Expected::Row(expected)),
        Some(Clip::text(text, 0)),
    )
    .map(|_| ())
}

// A child may still hold an inherited file description before exec.
struct ClipboardLock(File);
impl Drop for ClipboardLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Apply the confirmation to exactly the visible history snapshot under the writer lock.
pub fn clear_unpinned(root: &Path, expected: &History) -> Result<(), String> {
    operation(&["clear".into()], root, Some(Expected::All(expected)), None).map(|_| ())
}

enum Expected<'a> {
    Row(&'a Clip),
    All(&'a History),
}

fn write_lock(root: &Path) -> Result<ClipboardLock, String> {
    let mut dirs = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dirs.mode(0o700);
    }
    dirs.recursive(true)
        .create(root)
        .map_err(|_| "cannot create clipboard directory")?;
    let lock = private_options()
        .create(true)
        .truncate(false)
        .open(root.join("clipboard.lock"))
        .map_err(|_| "cannot lock clipboard")?;
    lock.try_lock().map_err(|_| "clipboard busy")?;
    Ok(ClipboardLock(lock))
}

/// Persist an explicitly saved limit change. Never create a history just
/// because a setting changed. Re-read both inputs after locking so a stale
/// settings panel cannot replace an intervening clipboard write.
pub(crate) fn apply_saved_limits(root: &Path) -> Result<(), String> {
    let path = root.join("clipboard.tsv");
    if !path
        .try_exists()
        .map_err(|_| "clipboard metadata unavailable")?
    {
        return Ok(());
    }
    let _held = write_lock(root)?;
    let mut history = load(&path)?;
    let previous = assets::owned(&history);
    let before = history.items.len();
    let (_, age, max, bytes) = rules(root)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    history.prune(now, age, max, bytes);
    if history.items.len() != before {
        save(&path, &history)?;
        assets::reclaim(&path, previous, &history);
    }
    Ok(())
}

fn operation(
    args: &[String],
    root: &Path,
    expected: Option<Expected<'_>>,
    input: Option<Clip>,
) -> Result<String, String> {
    let _held = write_lock(root)?;
    let path = root.join("clipboard.tsv");
    let mut h = load(&path)?;
    let previous = assets::owned(&h);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let (policy, age, max, bytes) = rules(root)?;
    h.prune(now, age, max, bytes);
    let expected = match expected {
        Some(Expected::Row(row)) => Some(row),
        Some(Expected::All(snapshot))
            if snapshot.items != h.items || snapshot.skipped != h.skipped =>
        {
            return Err("History changed. Refresh before clearing.".into());
        }
        _ => None,
    };
    let (command, rest) = args
        .split_first()
        .map_or(("list", &[][..]), |(s, a)| (s.as_str(), a));
    match command{
        "list"=>{
            let ids=h.search(&rest.join(" "),now,0);
            return Ok(ids.into_iter().map(|i|{
                let c=&h.items[i];
                format!("{}\t{}\t{}\t{}",i,if c.pinned{"*"}else{"-"},c.kind.name(),if c.has_png(){format!("PNG {}x{}",c.width,c.height)}else{codec::escaped(&c.text)})
            }).collect::<Vec<_>>().join("\n"));
        }
        "deck" if !rest.is_empty()=>{
            let md=match rest[0].as_str(){"markdown"=>true,"lines"=>false,_=>return Err("expected markdown or lines".into())};
            let ids=rest[1..].iter().map(|s|index(s,h.items.len())).collect::<Result<Vec<_>,_>>()?;
            return h.together(&ids,md);
        }
        "add" if rest.len()<=1=>{
            let mut clip=input.ok_or("missing clipboard input")?;
            clip.at=now;
            clip.pinned=false;
            clip.app=rest.first().cloned().unwrap_or_default();

            if !h.record(clip,&policy,false){return Err("clipboard input rejected".into());}
        }
        "ocr" if rest.len()==1 && expected.is_some()=>{
            let i=index(&rest[0],h.items.len())?;
            let clip=&mut h.items[i];
            if expected!=Some(&*clip)||!clip.has_png(){return Err("Image changed. Refresh before saving.".into());}
            let text=input.ok_or("missing OCR text")?.text;
            if text.trim().is_empty() || text.len()>LIMIT{return Err("Invalid OCR text.".into());}
            clip.ocr=Some(text);
            if !policy.permits(clip){return Err("OCR rejected by clipboard policy.".into());}
        }
        "pin"|"delete" if rest.len()==1=>{
            let i=index(&rest[0],h.items.len())?;
            if expected.is_some_and(|c|c!=&h.items[i]){return Err("history changed, refresh before editing".into());}
            if command=="pin"{h.items[i].pinned = !h.items[i].pinned;}else{h.items.remove(i);}
        }
        "clear" if rest.is_empty()=>h.items.retain(|c|c.pinned),
        _=>return Err("expected list [query], add [app], pin INDEX, delete INDEX, clear or deck lines|markdown INDEX...".into())
    }
    h.prune(now, age, max, bytes);
    save(&path, &h)?;
    assets::reclaim(&path, previous, &h);
    Ok("ok".into())
}

fn rules(root: &Path) -> Result<(Policy, i64, usize, u64), String> {
    let (recording, ignore_apps, patterns, age, max, bytes) =
        crate::settings::registry::clipboard_rules(root)?;
    Ok((
        Policy {
            recording,
            ignore_apps,
            patterns,
        },
        age,
        max,
        bytes,
    ))
}

#[cfg(test)]
#[path = "clipboard/tests.rs"]
mod tests;
