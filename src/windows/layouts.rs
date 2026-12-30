//! Privacy-preserving multi-window layouts. An application label and creation
//! ordinal are enough for persistence. A move additionally needs a fresh,
//! unique PID/window pair and the original reviewed position.
#[cfg(target_os = "macos")]
mod mac;
mod pair;
pub use pair::PairRequest;
mod store;
#[cfg(test)]
mod tests;
mod transaction;

use super::{
    Rect,
    extra::{close, nearest},
    plan,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
const MOVE: u8 = 4 | 8;
const MATCHED: u8 = 16;
const STANDARD: u8 = 32;
const SCALE: i64 = 10_000;
const STALE: &str = "Window identity or position changed. Refresh before continuing.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Window {
    pid: u32,
    wid: u32,
    bundle: String,
    app: String,
    frame: Rect,
    flags: u8,
}
impl Window {
    fn active(&self) -> bool {
        self.flags & (STANDARD | 3) == STANDARD
    }
    fn movable(&self) -> bool {
        self.active() && self.flags & MOVE == MOVE
    }
    fn same(&self, other: &Self) -> bool {
        self.pid == other.pid && self.wid == other.wid && self.bundle == other.bundle
    }
    fn label(&self) -> String {
        format!(
            "{}  ·  {} × {} at {}, {}",
            self.app, self.frame.w, self.frame.h, self.frame.x, self.frame.y
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    screens: Vec<Rect>,
    windows: Vec<Window>,
    ambiguous: HashSet<String>,
}

fn geometry(fields: &[&str]) -> Result<Rect> {
    let mut values = [0; 4];
    for (n, s) in values.iter_mut().zip(fields) {
        let value = s.parse::<f64>().map_err(|_| STALE)?;
        if !value.is_finite() {
            return Err(STALE.into());
        }
        *n = value.round() as i64;
    }
    Rect::checked(values)
}

const DEMO: &str = "WINFRAME_V1
PRIMARY\t900
SCR\t0\t0\t0\t1440\t900\t0\t70\t1440\t805\t2
WFRAME\t101\t2001\tcom.apple.Terminal\tTerminal\t0\t25\t720\t805\t60
WFRAME\t102\t2002\tcom.apple.Safari\tSafari\t720\t25\t720\t402\t60
WFRAME\t103\t2003\tcom.apple.Notes\tNotes\t720\t427\t720\t403\t60
WFRAME\t105\t2004\tcom.apple.Music\tMusic\t120\t90\t900\t600\t61";

impl Snapshot {
    fn parse(raw: &str) -> Result<Self> {
        let mut lines = raw.lines();
        if lines.next() != Some("WINFRAME_V1") {
            return Err(STALE.into());
        }
        let mut screens = vec![];
        let mut windows = vec![];
        let mut ambiguous = HashSet::new();
        let mut height = None;
        for line in lines {
            let fields = line.split('\t').collect::<Vec<_>>();
            match fields.as_slice() {
                ["PRIMARY", h] => {
                    height = Some(h.parse::<f64>().map_err(|_| STALE)?.round() as i64)
                }
                ["SCR", _, _, _, _, _, _, _, _, _, _] => {
                    let bounds = geometry(&fields[2..6])?;
                    let mut v = geometry(&fields[6..10])?;
                    let h = height
                        .filter(|h| (1..=1_000_000).contains(h))
                        .ok_or(STALE)?;
                    v.y = h - v.y - v.h;
                    if screens.len() >= 16 {
                        return Err("Too many displays".into());
                    }
                    screens.push(((bounds.x, h - bounds.y - bounds.h), v));
                }
                ["WAMBIG", bundle] => {
                    ambiguous.insert(bundle.to_lowercase());
                }
                ["WFRAME", wid, pid, bundle, app, _, _, _, _, flags] => {
                    if windows.len() >= 32 {
                        return Err("More than 32 windows. Close some before capturing.".into());
                    }
                    let bundle = bundle.trim().to_owned();
                    let app = store::label(app, &bundle);
                    windows.push(Window {
                        wid: wid.parse().map_err(|_| STALE)?,
                        pid: pid.parse().map_err(|_| STALE)?,
                        bundle,
                        app,
                        frame: geometry(&fields[5..9])?,
                        flags: flags.parse().map_err(|_| STALE)?,
                    });
                }
                ["WFRAME" | "SCR", ..] => return Err(STALE.into()),
                _ => {}
            }
        }
        if screens.is_empty() {
            return Err("No usable displays.".into());
        }
        screens.sort_by_key(|(key, _)| *key);
        let screens = screens.into_iter().map(|(_, v)| v).collect();
        for w in windows.iter().filter(|w| w.active()) {
            let key = w.bundle.to_lowercase();
            if key.is_empty()
                || w.flags & MATCHED == 0
                || !(1..=i32::MAX as u32).contains(&w.wid)
                || !(1..=i32::MAX as u32).contains(&w.pid)
                || windows
                    .iter()
                    .filter(|o| o.active() && o.wid == w.wid)
                    .count()
                    != 1
                || windows
                    .iter()
                    .any(|o| o.active() && o.bundle.to_lowercase() == key && o.pid != w.pid)
            {
                ambiguous.insert(key);
            }
        }
        Ok(Self {
            screens,
            windows,
            ambiguous,
        })
    }
    fn eligible(&self, w: &Window) -> bool {
        w.movable() && !self.ambiguous.contains(&w.bundle.to_lowercase())
    }
    fn candidates(&self, bundle: &str) -> Vec<&Window> {
        let key = bundle.to_lowercase();
        let mut list = self
            .windows
            .iter()
            .filter(|w| w.active() && w.bundle.to_lowercase() == key)
            .collect::<Vec<_>>();
        list.sort_unstable_by_key(|w| w.wid);
        list
    }
    fn capture(&self) -> Vec<Slot> {
        self.windows
            .iter()
            .filter(|w| self.eligible(w))
            .take(8)
            .filter_map(|w| {
                let display = nearest(&self.screens, w.frame).ok()?;
                let ordinal = self
                    .candidates(&w.bundle)
                    .iter()
                    .position(|o| o.wid == w.wid)?;
                Some(Slot {
                    bundle: w.bundle.clone(),
                    app: w.app.clone(),
                    ordinal,
                    display,
                    relative: relative(w.frame, self.screens[display]),
                })
            })
            .collect()
    }
}

fn relative(r: Rect, v: Rect) -> Rect {
    let axis = |start: i64, size: i64, span: i64| {
        let left = start.clamp(0, span);
        let range = (start + size).clamp(left, span) - left;
        let origin = ((left * SCALE + span / 2) / span).min(SCALE - 1);
        (
            origin,
            ((range * SCALE + span / 2) / span).clamp(1, SCALE - origin),
        )
    };
    let (x, w) = axis(r.x - v.x, r.w, v.w);
    let (y, h) = axis(r.y - v.y, r.h, v.h);
    Rect { x, y, w, h }
}
fn absolute(r: Rect, v: Rect) -> Rect {
    let scaled = |base: i64, offset: i64, span: i64| {
        (base as f64 + offset as f64 * span as f64 / SCALE as f64).round() as i64
    };
    Rect {
        x: scaled(v.x, r.x, v.w),
        y: scaled(v.y, r.y, v.h),
        w: scaled(0, r.w, v.w),
        h: scaled(0, r.h, v.h),
    }
    .clamp(v)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot {
    bundle: String,
    app: String,
    ordinal: usize,
    display: usize,
    relative: Rect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    name: String,
    displays: usize,
    slots: Vec<Slot>,
}
#[derive(Clone, Debug)]
struct Change {
    source: Window,
    target: Rect,
}
#[derive(Clone, Debug, Default)]
pub struct Preview {
    version: std::sync::Arc<()>,
    changes: Vec<Change>,
    restore: bool,
    pub unchanged: usize,
    pub missing: usize,
    pub fixed: usize,
}
impl Preview {
    pub fn lines(&self) -> Vec<String> {
        self.changes
            .iter()
            .map(|m| {
                let r = m.target;
                format!(
                    "{} → {} × {} at {}, {}",
                    m.source.label(),
                    r.w,
                    r.h,
                    r.x,
                    r.y
                )
            })
            .collect()
    }
}

pub struct Layouts {
    version: std::sync::Arc<()>,
    config: Option<PathBuf>,
    source: String,
    saved: Vec<Layout>,
    snapshot: Snapshot,
    groups: Vec<Vec<Change>>,
}
impl Layouts {
    pub fn demo() -> Self {
        Self {
            config: None,
            source: String::new(),
            saved: vec![],
            snapshot: Snapshot::parse(DEMO).expect("valid layout fixture"),
            version: Default::default(),
            groups: vec![],
        }
    }
    pub fn open(config: &Path) -> Result<Self> {
        let (source, saved) = store::read(config)?;
        Ok(Self {
            config: Some(config.into()),
            source,
            saved,
            snapshot: transaction::live()?,
            version: Default::default(),
            groups: vec![],
        })
    }
    pub fn windows(&self) -> Vec<(usize, String)> {
        self.snapshot
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| self.snapshot.eligible(w))
            .map(|(i, w)| (i, w.label()))
            .collect()
    }
    pub fn skipped(&self) -> usize {
        self.snapshot.windows.len() - self.windows().len().min(8)
    }
    pub fn pair(&self, left: usize, right: usize, gap: i64) -> Result<Preview> {
        let s = &self.snapshot;
        let window = |i: usize| s.windows.get(i).filter(|w| s.eligible(w)).ok_or(STALE);
        let (a, b) = (window(left)?, window(right)?);
        if a.same(b) {
            return Err("Choose two different windows.".into());
        }
        let v = s.screens[nearest(&s.screens, a.frame)?];
        let mut result = Preview {
            version: self.version.clone(),
            ..Default::default()
        };
        for (op, source) in [("right-half", b), ("left-half", a)] {
            let target = plan(op, v, source.frame, gap.clamp(0, 64))?;
            if target.w.min(target.h) < 120 {
                return Err("Display too small for pairing.".into());
            }
            result.changes.push(Change {
                source: source.clone(),
                target,
            });
        }
        Ok(result)
    }
    pub fn preview(&self, index: usize) -> Result<Preview> {
        let layout = self.saved.get(index).ok_or(STALE)?;
        let s = &self.snapshot;
        if layout.displays != s.screens.len() {
            return Err("The display count has changed.".into());
        }
        let mut result = Preview {
            version: self.version.clone(),
            ..Default::default()
        };
        for slot in &layout.slots {
            if s.ambiguous.contains(&slot.bundle.to_lowercase()) {
                return Err("The layout contains an ambiguous application.".into());
            }
            let list = s.candidates(&slot.bundle);
            let Some(&source) = list.get(slot.ordinal) else {
                result.missing += 1;
                continue;
            };
            if !source.movable() {
                result.fixed += 1;
                continue;
            }
            let target = absolute(slot.relative, s.screens[slot.display]);
            if close(source.frame, target, 1) {
                result.unchanged += 1;
            } else {
                result.changes.push(Change {
                    source: source.clone(),
                    target,
                });
            }
        }
        Ok(result)
    }
}

pub(crate) fn valid_profile(raw: &str) -> bool {
    !raw.is_empty() && raw.len() <= 256 * 1024 && store::decode(raw).is_ok()
}
