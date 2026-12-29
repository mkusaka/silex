//! Read-only system counters and bounded storage scans.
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
    children: Vec<Part>,
}
impl Part {
    fn add(&mut self, child: Part, retain: usize) {
        self.bytes = self.bytes.saturating_add(child.bytes);
        self.logical = self.logical.saturating_add(child.logical);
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
        json!({"name":self.name,"folder":self.folder,"bytes":self.bytes,"logical_bytes":self.logical,"children":self.children.iter().map(Part::json).collect::<Vec<_>>()})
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
        if meta.is_file() {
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
        #[cfg(unix)]
        device: std::os::unix::fs::MetadataExt::dev(&meta),
        #[cfg(unix)]
        seen: std::collections::HashSet::new(),
    };
    let result = scan.measure(path, &meta, 0);
    Ok(json!({
        "bytes":result.bytes,"logical_bytes":result.logical,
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
    pub(super) fn battery() -> Option<(u64, String)> {
        ["BAT0", "BAT1", "BAT2"].into_iter().find_map(|name| {
            let dir = Path::new("/sys/class/power_supply").join(name);
            let pct = read(dir.join("capacity"))?.trim().parse::<u64>().ok()?;
            let status = read(dir.join("status"))?;
            let status = match status.trim() {
                "Charging" | "Discharging" | "Full" | "Not charging" => status.trim(),
                _ => "Unknown",
            };
            (pct <= 100).then(|| (pct, status.into()))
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
    fn network(text: &str) -> Option<(u64, u64)> {
        let mut count = None;
        for line in text.lines() {
            let Some((name, body)) = line.split_once(':') else {
                continue;
            };
            if name.trim() == "lo" {
                continue;
            }
            let mut f = body.split_whitespace();
            let rx = f.next()?.parse::<u64>().ok()?;
            let tx = f.nth(7)?.parse::<u64>().ok()?;
            let (r, s) = count.unwrap_or((0u64, 0u64));
            count = Some((r.checked_add(rx)?, s.checked_add(tx)?));
        }
        count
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
    fn process_rows() -> Vec<(u64, u32, String)> {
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
        rows.truncate(64);
        rows
    }
    pub(super) fn monitor() -> Result<Value, String> {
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
            let net = read("/proc/net/dev").and_then(|s| network(&s));
            (Instant::now(), cpu, net, cores)
        };
        let rows = process_rows();
        let (t0, c0, n0, cores) = sample();
        let first: Vec<_> = rows.iter().map(|(_, pid, _)| task_sample(*pid)).collect();
        std::thread::sleep(Duration::from_millis(120));
        let (t1, c1, n1, cores_after) = sample();
        let elapsed = t1.duration_since(t0).as_secs_f64();
        let mem = read("/proc/meminfo").ok_or("memory counters unavailable")?;
        let used =
            memory(&mem, "MemTotal:").and_then(|v| v.checked_sub(memory(&mem, "MemAvailable:")?));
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
                let load = prev
                    .zip(total)
                    .and_then(|(a, t)| task_percent(a, task_sample(pid)?, t, cores));
                json!({"name":name,"pid":pid,"rss_bytes":rss,"cpu_percent":load})
            })
            .collect();
        let net = n0.zip(n1).filter(|_| valid);
        let rate = |delta: Option<u64>| delta.map(|v| (v as f64 / elapsed).round() as u64);
        Ok(
            json!({"cpu_percent":percent,"memory_total_bytes":memory(&mem,"MemTotal:"),"memory_used_bytes":used,
            "swap_used_bytes":swap,"rx_bytes_per_sec":rate(net.and_then(|(a,b)|b.0.checked_sub(a.0))),
            "tx_bytes_per_sec":rate(net.and_then(|(a,b)|b.1.checked_sub(a.1))),"processes":processes}),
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
            network("lo: 10 0 0 0 0 0 0 0 5\neth0: 23 0 0 0 0 0 0 0 12"),
            Some((23, 12))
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
#[cfg(any(target_os = "macos", test))]
fn parse_battery(sample: &str) -> Option<(u64, String)> {
    let (before, after) = sample.split_once("%;")?;
    let pct = before.split_whitespace().next_back()?.parse::<u64>().ok()?;
    let state = match after.split(';').next()?.trim() {
        "charging" => "Charging",
        "discharging" => "Discharging",
        "charged" => "Full",
        _ => "Connected",
    };
    (pct <= 100).then(|| (pct, state.into()))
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
#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    pub(super) fn monitor() -> Result<Value, String> {
        let text = read_command("/bin/ps", &["-axo", "pid=,rss=,%cpu=,comm="])?;
        let mut rows = Vec::new();
        let mut sum = 0.;
        for line in text.lines().take(4096) {
            let mut f = line.split_whitespace();
            let (Some(pid), Some(rss), Some(percent)) = (
                f.next().and_then(|s| s.parse::<u32>().ok()),
                f.next().and_then(|s| s.parse::<u64>().ok()),
                f.next().and_then(|s| s.parse::<f64>().ok()),
            ) else {
                continue;
            };
            let command = f.collect::<Vec<_>>().join(" ");
            let name = Path::new(&command)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            sum += percent;
            rows.push((rss,json!({"pid":pid,"name":name,"rss_bytes":rss.saturating_mul(1024),"cpu_percent":percent})));
        }
        rows.sort_unstable_by_key(|v| std::cmp::Reverse(v.0));
        let sys = |key: &str| {
            read_command("/usr/sbin/sysctl", &["-n", key])
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        let total = sys("hw.memsize");
        let percent = sys("hw.logicalcpu")
            .filter(|n| *n > 0)
            .map(|n| (sum / n as f64).clamp(0., 100.));
        let used = read_command("/usr/bin/vm_stat", &[]).ok().and_then(|s| {
            let page = s
                .lines()
                .next()?
                .split_whitespace()
                .find_map(|s| s.parse::<u64>().ok())?;
            let free = s
                .lines()
                .find_map(|line| line.strip_prefix("Pages free:"))?
                .trim()
                .trim_end_matches('.')
                .parse::<u64>()
                .ok()?;
            total?.checked_sub(free.checked_mul(page)?)
        });
        Ok(
            json!({"cpu_percent":percent,"memory_total_bytes":total,"memory_used_bytes":used,"processes":rows.into_iter().take(64).map(|(_,row)|row).collect::<Vec<_>>()}),
        )
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    pub(super) fn monitor() -> Result<Value, String> {
        let script = r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$os=Get-CimInstance Win32_OperatingSystem
$cpu=(Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
$usage=@{}
Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $_.IDProcess -gt 0 } | ForEach-Object { $usage[[int]$_.IDProcess]=$_.PercentProcessorTime }
$p=@(Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 64 | ForEach-Object { @{pid=$_.Id;name=$_.ProcessName;rss_bytes=$_.WorkingSet64;cpu_percent=$usage[$_.Id]} })
$drive=[IO.DriveInfo]::new($env:SystemDrive)
$bat=Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
$status=switch($bat.BatteryStatus){1 {'Discharging'} 3 {'Full'} 6 {'Charging'} default {'Connected'}}
@{disk_total_bytes=$drive.TotalSize;disk_free_bytes=$drive.AvailableFreeSpace;battery_percent=$bat.EstimatedChargeRemaining;battery_status=$status;cpu_percent=$cpu;memory_total_bytes=1024L*$os.TotalVisibleMemorySize;memory_used_bytes=1024L*($os.TotalVisibleMemorySize-$os.FreePhysicalMemory);processes=$p} | ConvertTo-Json -Depth 4 -Compress"#;
        let text = read_command(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", script],
        )?;
        serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| "invalid system counters".into())
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    pub(super) fn monitor() -> Result<serde_json::Value, String> {
        Err("unsupported platform".into())
    }
}

/// A structured snapshot for desktop workers. Never run a scan on the UI thread.
pub fn snapshot(args: &[String]) -> Result<Value, String> {
    match args {
        [verb] if verb == "monitor" => {
            let sample = platform::monitor()?;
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
                    .and_then(|s| parse_battery(&s));
                if let Some((pct, status)) = battery {
                    sample["battery_percent"] = json!(pct);
                    sample["battery_status"] = json!(status);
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
        assert_eq!(
            parse_battery("Battery-0 84%; charging; 0:52 remaining"),
            Some((84, "Charging".into()))
        );
        assert_eq!(parse_battery("battery 120%; charging;"), None);
        assert_eq!(parse_battery("AC Power"), None);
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
