//! macOS counters with an injectable read-only command interface.
use super::*;
pub(super) fn snapshot(
    limit: usize,
    read_command: impl Fn(&str, &[&str]) -> Result<String, String>,
) -> Result<Value, String> {
    let network = || {
        read_command("/usr/sbin/netstat", &["-ibn"])
            .ok()
            .map(|raw| (Instant::now(), telemetry::mac_network(&raw)))
    };
    let first = network();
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
        let mut row = json!({"pid":pid,"name":name,"rss_bytes":rss.saturating_mul(1024),"cpu_percent":percent});
        if limit > 64 {
            row["main_app"] = json!(
                command
                    .split_once(".app/Contents/")
                    .is_some_and(|(_, tail)| tail.starts_with("MacOS/"))
            );
        }
        rows.push((rss, row));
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
    let pressure = sys("kern.memorystatus_vm_pressure_level").map(telemetry::mac_pressure);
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
    let rates = first.and_then(|(start, before)| {
        let wait = Duration::from_millis(120).saturating_sub(start.elapsed());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        let (end, after) = network()?;
        telemetry::rates(&before, &after, end.duration_since(start))
    });
    Ok(
        json!({"cpu_percent":percent,"memory_total_bytes":total,"memory_used_bytes":used,"pressure":pressure,"rx_bytes_per_sec":rates.map(|r|r.0),"tx_bytes_per_sec":rates.map(|r|r.1),"processes":rows.into_iter().take(limit).map(|(_,row)|row).collect::<Vec<_>>()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read_command(program: &str, args: &[&str]) -> Result<String, String> {
        Ok(match program {
            "/usr/sbin/netstat" => "en0 1500 <Link#4> 2 0 12355 2 0 149 0",
            "/bin/ps" => "1 30 20 Sample",
            "/usr/bin/vm_stat" => {
                "Mach Virtual Memory Statistics: (page size of 4096 bytes)\nPages free: 1."
            }
            "/usr/sbin/sysctl" => match args[1] {
                "hw.logicalcpu" => "2",
                "hw.memsize" => "65536",
                "kern.memorystatus_vm_pressure_level" => "4",
                _ => panic!("unexpected sensor"),
            },
            _ => panic!("unexpected command"),
        }
        .into())
    }
    #[test]
    fn mac_snapshot_without_live_software() {
        let sample = snapshot(64, read_command).unwrap();
        assert_eq!(sample["pressure"], "Critical");
        assert_eq!(sample["memory_used_bytes"], 61440);
        assert_eq!(sample["rx_bytes_per_sec"], 0);
        assert_eq!(sample["tx_bytes_per_sec"], 0);
        assert_eq!(sample["cpu_percent"], 10.);
    }

    #[test]
    fn absent_network_and_memory_counters_do_not_mask_processes() {
        let data = snapshot(64, |program, args| {
            if program == "/bin/ps" {
                read_command(program, args)
            } else {
                Err("Unavailable".into())
            }
        })
        .unwrap();
        assert!(data["rx_bytes_per_sec"].is_null());
        assert!(data["tx_bytes_per_sec"].is_null());
        assert!(data["pressure"].is_null());
        assert!(data["memory_used_bytes"].is_null());
        assert_eq!(data["processes"][0]["name"], "Sample");
    }
}
