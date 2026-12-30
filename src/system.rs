//! Read-only system counters and bounded storage scans.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod battery;
pub mod storage_review;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod telemetry;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const MAX_DEPTH: usize = 32;
const MAX_ENTRIES: usize = 100_000;
const MAX_ROWS: usize = 512;
const MAX_TIME: Duration = Duration::from_secs(5);

#[cfg(unix)]
fn allocation(meta: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks().saturating_mul(512)
}
#[cfg(not(unix))]
fn allocation(meta: &fs::Metadata) -> u64 {
    meta.len()
}

#[cfg(windows)]
fn is_link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn is_link(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
}

#[derive(Default)]
struct Part {
    name: String,
    folder: bool,
    bytes: u64,
    logical: u64,
    files: u64,
    folders: u64,
    identity: Option<String>,
    children: Vec<Part>,
}
impl Part {
    fn add(&mut self, child: Part, retain: usize) {
        self.bytes = self.bytes.saturating_add(child.bytes);
        self.logical = self.logical.saturating_add(child.logical);
        self.files = self.files.saturating_add(child.files);
        self.folders = self
            .folders
            .saturating_add(child.folders)
            .saturating_add(u64::from(child.folder));
        if retain > 0 {
            let at = self.children.partition_point(|item| {
                item.bytes > child.bytes || (item.bytes == child.bytes && item.name <= child.name)
            });
            if at < retain {
                self.children.insert(at, child);
                self.children.truncate(retain);
            }
        }
    }
    fn json(&self) -> Value {
        let mut row = json!({"name":self.name,"folder":self.folder,"bytes":self.bytes,"logical_bytes":self.logical,
            "files":self.files,"folders":self.folders,"children":self.children.iter().map(Part::json).collect::<Vec<_>>()});
        if let Some(identity) = &self.identity {
            row["identity"] = json!(identity);
        }
        row
    }
}
struct Scan {
    start: Instant,
    limit: usize,
    visited: usize,
    skipped: usize,
    links: usize,
    duplicate: usize,
    incomplete: bool,
    #[cfg(target_os = "macos")]
    review: bool,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    seen: std::collections::HashSet<(u64, u64)>,
}
impl Scan {
    fn measure(&mut self, path: &Path, meta: &fs::Metadata, depth: usize) -> Part {
        let mut part = Part {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            folder: meta.is_dir(),
            ..Part::default()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.dev() != self.device {
                self.skipped += 1;
                return part;
            }
            if meta.is_file() && meta.nlink() > 1 && !self.seen.insert((meta.dev(), meta.ino())) {
                self.duplicate += 1;
                return part;
            }
        }
        #[cfg(target_os = "macos")]
        if self.review && depth == 1 {
            part.identity = storage_review::identity(meta);
        }
        if meta.is_file() {
            part.files = 1;
            part.bytes = allocation(meta);
            part.logical = meta.len();
            return part;
        }
        if !meta.is_dir() || depth >= MAX_DEPTH {
            self.skipped += 1;
            return part;
        }
        let Ok(entries) = fs::read_dir(path) else {
            self.skipped += 1;
            return part;
        };
        let retain = match depth {
            0 => MAX_ROWS,
            1 => 16,
            _ => 0,
        };
        for entry in entries {
            if self.visited >= self.limit || self.start.elapsed() >= MAX_TIME {
                self.incomplete = true;
                break;
            }
            self.visited += 1;
            let Ok(entry) = entry else {
                self.skipped += 1;
                continue;
            };
            let child = entry.path();
            let Ok(info) = fs::symlink_metadata(&child) else {
                self.skipped += 1;
                continue;
            };
            if is_link(&info) {
                self.links += 1;
                continue;
            }
            if !info.is_dir() && !info.is_file() {
                self.skipped += 1;
                continue;
            }
            part.add(self.measure(&child, &info, depth + 1), retain);
            if self.incomplete {
                break;
            }
        }
        part
    }
}
fn storage(path: &Path, limit: usize) -> Result<Value, String> {
    scan_directory(path, limit, false)
}
/// Internal desktop snapshot. The CLI never includes filesystem identities.
pub fn inspect_storage(path: &str) -> Result<Value, String> {
    scan_directory(Path::new(path), MAX_ENTRIES, true)
}
fn scan_directory(path: &Path, limit: usize, _review: bool) -> Result<Value, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if is_link(&meta) || !meta.is_dir() {
        return Err("storage requires a directory, excluding links".into());
    }
    let mut scan = Scan {
        start: Instant::now(),
        limit,
        visited: 0,
        skipped: 0,
        links: 0,
        duplicate: 0,
        incomplete: false,
        #[cfg(target_os = "macos")]
        review: _review,
        #[cfg(unix)]
        device: std::os::unix::fs::MetadataExt::dev(&meta),
        #[cfg(unix)]
        seen: std::collections::HashSet::new(),
    };
    let result = scan.measure(path, &meta, 0);
    Ok(json!({
        "bytes":result.bytes,"logical_bytes":result.logical,"files":result.files,"folders":result.folders,
        "truncated":scan.incomplete,
        "accounting":if cfg!(unix){"allocated"}else{"logical"},
        "visited":scan.visited,"skipped":scan.skipped,"links":scan.links,
        "duplicate_files":scan.duplicate,"partial":scan.incomplete||scan.skipped>0,
        "rows":result.children.iter().map(Part::json).collect::<Vec<_>>()
    }))
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::io::Read;
    fn read(path: impl AsRef<Path>) -> Option<String> {
        let mut text = String::new();
        fs::File::open(path)
            .ok()?
            .take(32768)
            .read_to_string(&mut text)
            .ok()?;
        Some(text)
    }
    pub(super) fn battery() -> Option<battery::Reading> {
        let root = Path::new("/sys/class/power_supply");
        ["BAT0", "BAT1", "BAT2"].into_iter().find_map(|name| {
            let dir = root.join(name);
            battery::linux(
                |key| read(dir.join(key)),
                || {
                    ["AC", "AC0", "ACAD", "ADP0", "ADP1"].iter().any(|id| {
                        read(root.join(id).join("online")).is_some_and(|v| v.trim() == "1")
                    })
                },
            )
        })
    }
    fn memory(text: &str, key: &str) -> Option<u64> {
        text.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    }
    fn ticks(text: &str) -> Option<(u64, u64)> {
        let values = text
            .lines()
            .next()?
            .strip_prefix("cpu ")?
            .split_whitespace()
            .take(8)
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let total = values.iter().try_fold(0u64, |s, &v| s.checked_add(v))?;
        let idle = values
            .get(3)?
            .checked_add(values.get(4).copied().unwrap_or(0))?;
        Some((total.checked_sub(idle)?, total))
    }
    fn used_memory(text: &str) -> Option<u64> {
        let total = memory(text, "MemTotal:")?;
        let available = memory(text, "MemAvailable:").or_else(|| {
            let free = memory(text, "MemFree:")?;
            ["Buffers:", "Cached:", "SReclaimable:"]
                .iter()
                .try_fold(free, |sum, key| {
                    sum.checked_add(memory(text, key).unwrap_or_default())
                })
        })?;
        Some(total.saturating_sub(available))
    }
    fn cpu(a: (u64, u64), b: (u64, u64)) -> Option<f64> {
        let total = b.1.checked_sub(a.1)?;
        let busy = b.0.checked_sub(a.0)?;
        (total > 0).then(|| (busy.min(total) as f64) * 100. / total as f64)
    }
    // Fields 14, 15 and 22 in procfs stat. A task name can itself include ')'.
    fn task_ticks(text: &str) -> Option<(u64, u64)> {
        let mut fields = text.rsplit_once(')')?.1.split_whitespace();
        let user = fields.nth(11)?.parse::<u64>().ok()?;
        let system = fields.next()?.parse::<u64>().ok()?;
        let start = fields.nth(6)?.parse::<u64>().ok()?;
        Some((start, user.checked_add(system)?))
    }
    #[test]
    fn task_load_checks_pid_reuse_and_resets() {
        let a = task_ticks("42 (some) name) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20")
            .unwrap();
        assert_eq!(a, (19, 23));
        assert_eq!(task_percent(a, (19, 26), 48, 4), Some(25.));
        assert_eq!(task_percent(a, (19, 47), 48, 4), Some(200.));
        for (b, total, n) in [
            ((20, 26), 48, 4),
            ((19, 22), 48, 4),
            ((19, 26), 0, 4),
            ((19, 26), 48, 0),
        ] {
            assert_eq!(task_percent(a, b, total, n), None);
        }
        assert_eq!(task_ticks("42 (name) S 0"), None);
    }
    fn task_sample(pid: u32) -> Option<(u64, u64)> {
        task_ticks(&read(format!("/proc/{pid}/stat"))?)
    }
    fn task_percent(
        before: (u64, u64),
        after: (u64, u64),
        total: u64,
        cores: usize,
    ) -> Option<f64> {
        if before.0 != after.0 || total == 0 || cores == 0 {
            return None;
        }
        let ticks = after.1.checked_sub(before.1)?;
        Some(ticks.min(total) as f64 * 100. * cores as f64 / total as f64)
    }
    fn process_rows(limit: usize) -> Vec<(u64, u32, String)> {
        let mut rows = Vec::new();
        let Ok(pids) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        for entry in pids.flatten().take(4096) {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Some(info) = read(entry.path().join("status")) else {
                continue;
            };
            let name = info
                .lines()
                .next()
                .and_then(|s| s.strip_prefix("Name:"))
                .unwrap_or_default()
                .trim();
            let bytes = memory(&info, "VmRSS:").unwrap_or(0);
            rows.push((bytes, pid, name.to_owned()));
        }
        rows.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        rows.truncate(limit);
        rows
    }
    pub(super) fn monitor(limit: usize) -> Result<Value, String> {
        let sample = || {
            let raw = read("/proc/stat");
            let cores = raw.as_deref().map_or(0, |s| {
                s.lines()
                    .filter(|line| {
                        line.strip_prefix("cpu")
                            .and_then(|n| n.as_bytes().first())
                            .is_some_and(u8::is_ascii_digit)
                    })
                    .count()
            });
            let cpu = raw.as_deref().and_then(ticks);
            let net = read("/proc/net/dev").map(|s| telemetry::linux_network(&s));
            (Instant::now(), cpu, net, cores)
        };
        let rows = process_rows(limit);
        let (t0, c0, n0, cores) = sample();
        let first: Vec<_> = rows.iter().map(|(_, pid, _)| task_sample(*pid)).collect();
        std::thread::sleep(Duration::from_millis(120));
        let (t1, c1, n1, cores_after) = sample();
        let elapsed = t1.duration_since(t0).as_secs_f64();
        let mem = read("/proc/meminfo").ok_or("memory counters unavailable")?;
        let used = used_memory(&mem);
        let pressure = telemetry::linux_pressure(
            read("/proc/pressure/memory").as_deref(),
            used,
            memory(&mem, "MemTotal:"),
        );
        let swap =
            memory(&mem, "SwapTotal:").and_then(|v| v.checked_sub(memory(&mem, "SwapFree:")?));
        let valid = (0.05..=5.).contains(&elapsed);
        let percent = c0.zip(c1).filter(|_| valid).and_then(|(a, b)| cpu(a, b));
        let total = c0
            .zip(c1)
            .filter(|_| valid && cores == cores_after)
            .and_then(|(a, b)| b.1.checked_sub(a.1));
        let processes: Vec<_> = rows
            .into_iter()
            .zip(first)
            .map(|((rss, pid, name), prev)| {
                let current = task_sample(pid);
                let load = prev
                    .zip(total)
                    .and_then(|(a, t)| task_percent(a, current?, t, cores));
                let mut row = json!({"name":name,"pid":pid,"rss_bytes":rss,"cpu_percent":load});
                if limit > 64
                    && let Some((a, b)) = prev.zip(current)
                    && a.0 == b.0
                {
                    row["start_ticks"] = json!(a.0);
                }
                row
            })
            .collect();
        let rates = n0
            .zip(n1)
            .and_then(|(a, b)| telemetry::rates(&a, &b, t1.duration_since(t0)));
        Ok(
            json!({"cpu_percent":percent,"memory_total_bytes":memory(&mem,"MemTotal:"),"memory_used_bytes":used,
            "pressure":pressure,"swap_used_bytes":swap,"rx_bytes_per_sec":rates.map(|r|r.0),
            "tx_bytes_per_sec":rates.map(|r|r.1),"processes":processes}),
        )
    }
    #[cfg(test)]
    #[test]
    fn counters() {
        assert_eq!(ticks("cpu  20 0 10 100 30 0 0 0 1 5"), Some((30, 160)));
        assert_eq!(cpu((10, 100), (20, 140)), Some(25.));
        assert_eq!(cpu((10, 100), (1, 110)), None);
        assert_eq!(cpu((10, 100), (10, 100)), None);
        assert_eq!(
            telemetry::linux_network("lo: 10 0 0 0 0 0 0 0 5\neth0: 23 0 0 0 0 0 0 0 12")
                .get("eth0"),
            Some(&(23, 12))
        );
        assert_eq!(
            used_memory(
                "MemTotal: 30 kB\nMemFree: 2 kB\nBuffers: 3 kB\nCached: 4 kB\nSReclaimable: 1 kB"
            ),
            Some(20480)
        );
        assert_eq!(memory("MemTotal: 20 kB", "MemTotal:"), Some(20480));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn parse_volume(text: &str) -> Option<(u64, u64)> {
    let mut fields = text.lines().last()?.split_whitespace().rev();
    if fields.next()? != "/" {
        return None;
    }
    fields.next()?.strip_suffix('%')?;
    let free = fields.next()?.parse::<u64>().ok()?.checked_mul(1024)?;
    fields.next()?;
    let total = fields.next()?.parse::<u64>().ok()?.checked_mul(1024)?;
    (free <= total && total > 0).then_some((total, free))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn volume() -> Option<(u64, u64)> {
    read_command("/bin/df", &["-kP", "/"])
        .ok()
        .and_then(|s| parse_volume(&s))
}
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn read_command(program: &str, args: &[&str]) -> Result<String, String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let pipe = child.stdout.take().ok_or("missing stdout")?;
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        pipe.take(1_048_576)
            .read_to_end(&mut data)
            .map(|_| String::from_utf8_lossy(&data).into_owned())
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if !status.success() {
                return Err("system counters unavailable".into());
            }
            break;
        }
        if start.elapsed() > MAX_TIME {
            let _ = child.kill();
            let _ = child.wait();
            return Err("system counters timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    reader
        .join()
        .map_err(|_| "counter reader failed")?
        .map_err(|e| e.to_string())
}
#[cfg(any(target_os = "macos", test))]
mod mac;

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    pub(super) fn monitor(limit: usize) -> Result<Value, String> {
        mac::snapshot(limit, read_command)
    }
}

#[cfg(any(windows, test))]
mod windows;

#[cfg(windows)]
mod platform {
    use super::*;
    pub(super) fn monitor(limit: usize) -> Result<Value, String> {
        let text = read_command(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &windows::SCRIPT.replace("-First 64", &format!("-First {limit}")),
            ],
        )?;
        windows::parse(&text)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    pub(super) fn monitor(_: usize) -> Result<serde_json::Value, String> {
        Err("unsupported platform".into())
    }
}

/// Larger interactive sample without publishing process identity data in CLI output.
pub fn process_snapshot() -> Result<Value, String> {
    platform::monitor(256)
}

/// A structured snapshot for desktop workers. Never run a scan on the UI thread.
pub fn snapshot(args: &[String]) -> Result<Value, String> {
    match args {
        [verb] if verb == "monitor" => {
            let sample = platform::monitor(64)?;
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            let sample = {
                let mut sample = sample;
                if let Some((total, free)) = volume() {
                    sample["disk_total_bytes"] = json!(total);
                    sample["disk_free_bytes"] = json!(free);
                }
                #[cfg(target_os = "linux")]
                let battery = platform::battery();
                #[cfg(target_os = "macos")]
                let battery = read_command("/usr/bin/pmset", &["-g", "batt"])
                    .ok()
                    .and_then(|s| battery::mac(&s));
                if let Some(reading) = battery {
                    reading.insert(&mut sample);
                }
                sample
            };
            Ok(sample)
        }
        [verb, path] if verb == "storage" => storage(Path::new(path), MAX_ENTRIES),
        _ => Err("expected monitor or storage DIRECTORY".into()),
    }
}
pub fn cli(args: &[String]) -> Result<String, String> {
    Ok(snapshot(args)?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_sensors_skip_bad_values() {
        assert_eq!(
            parse_volume("Filesystem ...\nDisk 100 40 60 40% /\n"),
            Some((102400, 61440))
        );
        assert_eq!(parse_volume("Disk 10 20 30 40% /"), None);
    }
    #[test]
    fn storage_accounting_and_limits() {
        let root = std::env::temp_dir().join(format!("silex-storage-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("folder")).unwrap();
        fs::write(root.join("a"), b"abc").unwrap();
        fs::write(root.join("folder").join("b"), b"12345").unwrap();
        #[cfg(unix)]
        {
            fs::hard_link(root.join("a"), root.join("second")).unwrap();
            std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        }
        let data = storage(&root, MAX_ENTRIES).unwrap();
        assert_eq!(data["logical_bytes"], 8);
        assert_eq!(data["files"], 2);
        assert_eq!(data["folders"], 1);
        assert!(!data.to_string().contains("identity"));
        assert_eq!(data["truncated"], false);
        assert_eq!(data["partial"], false);
        #[cfg(unix)]
        {
            assert_eq!(data["duplicate_files"], 1);
            assert_eq!(data["links"], 1);
        }
        assert_eq!(storage(&root, 1).unwrap()["partial"], true);
        assert!(storage(&root.join("a"), MAX_ENTRIES).is_err());
        fs::remove_dir_all(root).unwrap()
    }
    #[test]
    fn stable_top_rows() {
        let mut root = Part::default();
        for (name, bytes) in [("z", 1), ("b", 4), ("a", 4), ("c", 2)] {
            root.add(
                Part {
                    name: name.into(),
                    bytes,
                    ..Part::default()
                },
                2,
            )
        }
        assert_eq!(root.bytes, 11);
        assert_eq!(root.children[0].name, "a");
        assert_eq!(root.children[1].name, "b");
    }
}
