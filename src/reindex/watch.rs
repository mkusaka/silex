//! A passive desktop subscription. Probe directory metadata only. A scan
//! runs through the existing single-flight path when a change settles.
use super::Launcher;
use crate::platform;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};

const CAP: usize = 256;
const PERIOD: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct CatalogWatch(Option<Subscription>);

struct Subscription {
    roots: Arc<[String]>,
    files: bool,
    dirty: Arc<AtomicBool>,
    // Closing the last sender wakes and terminates the worker.
    changes: mpsc::SyncSender<Vec<PathBuf>>,
}

fn parents(app: &Launcher) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    app.rows
        .iter()
        .take_while(|row| matches!(row.kind, "app" | "file"))
        .filter_map(|row| {
            let (_, path) = row.key.split_once(':')?;
            let parent = Path::new(path).parent()?;
            (parent.is_absolute() && seen.insert(parent)).then(|| parent.to_owned())
        })
        .take(CAP)
        .collect()
}

fn directories(roots: &[PathBuf], nested: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    roots
        .iter()
        .cloned()
        .chain(nested)
        .filter(|p| p.is_absolute() && seen.insert(p.clone()))
        .take(CAP)
        .collect()
}

type Stamps = HashMap<PathBuf, Option<SystemTime>>;

fn sample(stamps: &mut Stamps, mut read: impl FnMut(&Path) -> Option<SystemTime>) -> bool {
    let mut changed = false;
    for (path, old) in stamps {
        let stamp = read(path);
        changed |= stamp != *old;
        *old = stamp;
    }
    changed
}

fn stamp(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

// Queue a single refresh after a quiet sample. Do not starve a busy
// directory forever, or run a new scan for every file in an installation.
#[derive(Default)]
struct Debounce(u8);
impl Debounce {
    fn tick(&mut self, changed: bool) -> bool {
        if changed && self.0 < 4 {
            self.0 += 1;
            return false;
        }
        std::mem::take(&mut self.0) > 0
    }
}

fn monitor(
    roots: Vec<PathBuf>,
    mut nested: Vec<PathBuf>,
    changes: mpsc::Receiver<Vec<PathBuf>>,
    dirty: Arc<AtomicBool>,
    wake: impl Fn(),
) {
    let mut stamps = Stamps::new();
    let mut debounce = Debounce::default();
    loop {
        // Retain earlier stamps across a rescan so edits made while it ran
        // are not discarded when installing the new subscription set.
        stamps = directories(&roots, nested)
            .into_iter()
            .map(|path| {
                let value = stamps.remove(&path).unwrap_or_else(|| stamp(&path));
                (path, value)
            })
            .collect();
        loop {
            match changes.recv_timeout(PERIOD) {
                Ok(next) => {
                    nested = next;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if debounce.tick(sample(&mut stamps, stamp))
                        && !dirty.swap(true, Ordering::AcqRel)
                    {
                        wake();
                    }
                }
            }
        }
    }
}

impl CatalogWatch {
    /// Called by a live desktop only. No filesystem work occurs on the GUI thread.
    pub fn sync(&mut self, app: &Launcher, wake: impl Fn() + Send + 'static) {
        if app.demo || app.awaiting_catalog {
            self.0 = None;
            return;
        }
        let files = app.files_enabled();
        if self
            .0
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.roots, &app.catalog_roots) && s.files == files)
        {
            return;
        }
        let roots = app.catalog_roots.clone();
        let home = app.home.clone();
        let nested = parents(app);
        let dirty = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(1);
        self.0 = Some(Subscription {
            roots: roots.clone(),
            files,
            dirty: dirty.clone(),
            changes: sender,
        });
        // A spawn failure disables this subscription. Manual scans still work.
        let _ = std::thread::Builder::new()
            .name("silex-catalog-watch".into())
            .spawn(move || {
                let mut dirs = platform::application_roots();
                if files {
                    let config = platform::file_roots(&home.join("config"), &roots);
                    dirs.extend(
                        config
                            .lines()
                            .map(str::trim)
                            .filter(|line| !line.starts_with('#'))
                            .map(PathBuf::from)
                            .filter(|path| path.is_absolute())
                            .take(CAP),
                    );
                }
                monitor(dirs, nested, receiver, dirty, wake);
            });
    }

    pub fn take_change(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|s| s.dirty.swap(false, Ordering::AcqRel))
    }

    pub fn update_parents(&self, app: &Launcher) {
        if let Some(s) = &self.0
            && Arc::ptr_eq(&s.roots, &app.catalog_roots)
        {
            let _ = s.changes.try_send(parents(app));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_directories_never_trigger_a_scan_and_bursts_coalesce() {
        let t = SystemTime::UNIX_EPOCH;
        let mut stamps = Stamps::from([(PathBuf::from("fixture"), None)]);
        let mut debounce = Debounce::default();
        for (stamp, fire) in [
            (None, false),
            (Some(t), false),
            (Some(t + PERIOD), false),
            (Some(t + PERIOD), true),
            (Some(t + PERIOD), false),
            (None, false),
            (None, true),
        ] {
            assert_eq!(debounce.tick(sample(&mut stamps, |_| stamp)), fire);
        }
        assert_eq!((0..10).filter(|_| debounce.tick(true)).count(), 2);
    }

    #[test]
    fn bounded_watch_keeps_roots_ahead_of_duplicate_parents() {
        let root = if cfg!(windows) {
            PathBuf::from(r"Q:\fixture")
        } else {
            PathBuf::from("/fixture")
        };
        let dirs = directories(
            &[root.clone(), root.clone(), PathBuf::from("relative")],
            (0..CAP + 10).map(|n| root.join(n.to_string())).collect(),
        );
        assert_eq!(dirs.len(), CAP);
        assert_eq!(dirs[0], root);
        assert_eq!(dirs[1], root.join("0"));
    }

    #[test]
    fn a_demo_never_subscribes() {
        let app = Launcher::demo_catalog(Default::default(), true);
        let mut watcher = CatalogWatch::default();
        watcher.sync(&app, || panic!("no wake"));
        assert!(watcher.0.is_none());
        assert!(!watcher.take_change());
    }
}
