//! Per-interface deltas and memory pressure thresholds from system_monitor.blood.
//! Names are used only while correlating samples and never enter the JSON reply.
use std::{collections::BTreeMap, time::Duration};

pub(super) type Counters = BTreeMap<String, (u64, u64)>;

fn counted(name: &str) -> bool {
    !name.is_empty()
        && ![
            "lo", "utun", "ipsec", "gif", "stf", "tun", "tap", "wg", "docker", "veth", "br-",
            "virbr", "bridge",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn mac_network(raw: &str) -> Counters {
    raw.lines()
        .filter_map(|line| {
            // netstat -ibn emits IP aliases as separate rows. Keep only the
            // link row. A point-to-point interface can have no address column.
            let mut columns = line.split_whitespace();
            let name = columns.next()?.trim_end_matches('*');
            if !counted(name) || !columns.nth(1)?.starts_with("<Link#") {
                return None;
            }
            let mut tail = columns.rev();
            let tx = tail.nth(1)?.parse().ok()?;
            let rx = tail.nth(2)?.parse().ok()?;
            Some((name.to_owned(), (rx, tx)))
        })
        .collect()
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn linux_network(raw: &str) -> Counters {
    raw.lines()
        .filter_map(|line| {
            let (name, data) = line.split_once(':')?;
            let name = name.trim();
            if !counted(name) {
                return None;
            }
            let mut fields = data.split_whitespace();
            let rx = fields.next()?.parse().ok()?;
            let tx = fields.nth(7)?.parse().ok()?;
            Some((name.to_owned(), (rx, tx)))
        })
        .collect()
}

pub(super) fn rates(first: &Counters, second: &Counters, dt: Duration) -> Option<(u64, u64)> {
    if !(Duration::from_millis(50)..=Duration::from_secs(5)).contains(&dt)
        || first.is_empty()
        || second.is_empty()
    {
        return None;
    }
    let bps = |n: u64| u64::try_from(n as u128 * 1_000_000_000 / dt.as_nanos()).ok();
    let mut rx = 0_u64;
    let mut tx = 0_u64;
    for (id, &(received, sent)) in second {
        if let Some(&(prev_rx, prev_tx)) = first.get(id) {
            rx = rx.checked_add(bps(received.saturating_sub(prev_rx))?)?;
            tx = tx.checked_add(bps(sent.saturating_sub(prev_tx))?)?;
        }
    }
    Some((rx, tx))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn mac_pressure(level: u64) -> &'static str {
    match level {
        4.. => "Critical",
        2 => "Warn",
        _ => "Normal",
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn linux_pressure(
    psi: Option<&str>,
    used: Option<u64>,
    total: Option<u64>,
) -> Option<&'static str> {
    let stall = psi.and_then(|data| {
        data.lines().find_map(|line| {
            let mut tokens = line.split_whitespace();
            if tokens.next()? != "some" {
                return None;
            }
            let v = tokens.next()?.strip_prefix("avg10=")?;
            if !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return None;
            }
            v.parse::<f64>().ok().filter(|v| (0.0..=100.0).contains(v))
        })
    });
    if let Some(pct) = stall {
        return Some(if pct >= 25. {
            "Critical"
        } else if pct >= 5. {
            "Warn"
        } else {
            "Normal"
        });
    }
    let used = used? as u128;
    let total = total? as u128;
    if total == 0 || used > total {
        return None;
    }
    Some(if used * 100 >= total * 95 {
        "Critical"
    } else if used * 100 >= total * 85 {
        "Warn"
    } else {
        "Normal"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn netstat_uses_link_rows_only_and_ignores_tunnels() {
        let a = mac_network(
            "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nen0 1500 <Link#4> aa:00:bb:11:cc:22 1 0 12345 1 0 123 0\nen0 1500 192.0.2 192.0.2.1 1 0 99000 1 0 77 0\nen9* 1500 <Link#8> 0 0 56 0 0 19 0\nutun0 1500 <Link#5> 1 0 7654 1 0 987 0\nlo0 16384 <Link#1> 1 0 7700 1 0 6600 0",
        );
        assert_eq!(a.len(), 2);
        assert_eq!(a["en0"], (12345, 123));
        assert_eq!(a["en9"], (56, 19));
        let b = mac_network(
            "en0 1500 <Link#4> 2 0 12355 2 0 149 0\nen1 1500 <Link#6> 2 0 50000 2 0 77000 0",
        );
        assert_eq!(rates(&a, &b, Duration::from_millis(200)), Some((50, 130)));
    }
    #[test]
    fn rates_survive_interface_changes_and_isolate_resets() {
        let a = linux_network(
            "enp0: 50 0 0 0 0 0 0 0 2\nwlan0: 4 0 0 0 0 0 0 0 9\nbad: 0\nwg1: 500 0 0 0 0 0 0 0 900",
        );
        let b = linux_network(
            "enp0: 3 0 0 0 0 0 0 0 102\nwlan0: 8 0 0 0 0 0 0 0 1\neth0: 5000 0 0 0 0 0 0 0 1000\nbr-x: 5500 0 0 0 0 0 0 0 900",
        );
        assert_eq!(a.len(), 2);
        assert_eq!(b.len(), 3);
        assert_eq!(rates(&a, &b, Duration::from_millis(120)), Some((33, 833)));
        assert_eq!(rates(&a, &b, Duration::from_millis(49)), None);
        assert_eq!(rates(&a, &b, Duration::from_millis(5001)), None);
        assert_eq!(rates(&a, &b, Duration::from_millis(50)), Some((80, 2000)));
    }
    #[test]
    fn pressure_prefers_stall_time_and_falls_back_to_used_fraction() {
        for (level, expected) in [(1, "Normal"), (2, "Warn"), (4, "Critical")] {
            assert_eq!(mac_pressure(level), expected);
        }
        for (sample, expected) in [
            ("4.99", "Normal"),
            ("5.00", "Warn"),
            ("24.99", "Warn"),
            ("25", "Critical"),
        ] {
            let raw = format!("full avg10=90.0\nsome avg10={sample} avg60=0.01");
            assert_eq!(
                linux_pressure(Some(&raw), Some(99), Some(100)),
                Some(expected)
            );
        }
        for (amount, expected) in [(84, "Normal"), (85, "Warn"), (94, "Warn"), (95, "Critical")] {
            assert_eq!(
                linux_pressure(Some("some avg10=x"), Some(amount), Some(100)),
                Some(expected)
            );
        }
        assert_eq!(linux_pressure(None, None, None), None);
    }
}
