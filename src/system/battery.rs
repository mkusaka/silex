//! Sensor-only battery values. Do not expose vendor names, paths or serials.
use super::{Value, json};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Reading {
    percent: u64,
    status: &'static str,
    minutes: Option<u64>,
    health: Option<u64>,
    cycles: Option<u64>,
}

impl Reading {
    pub(super) fn insert(self, sample: &mut Value) {
        sample["battery_percent"] = json!(self.percent);
        sample["battery_status"] = json!(self.status);
        sample["battery_minutes"] = json!(self.minutes);
        sample["battery_health_percent"] = json!(self.health);
        sample["battery_cycles"] = json!(self.cycles);
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn linux(
    read: impl Fn(&str) -> Option<String>,
    ac_online: impl FnOnce() -> bool,
) -> Option<Reading> {
    let number = |key: &str| read(key)?.trim().parse::<u64>().ok();
    if number("present") == Some(0) {
        return None;
    }
    let percent = number("capacity").filter(|n| *n <= 100)?;
    let status = match read("status").as_deref().map(str::trim) {
        Some("Charging") => "Charging",
        Some("Discharging") => "Discharging",
        Some("Full") => "Full",
        Some("Not charging") => "Not charging",
        _ if ac_online() => "Connected",
        _ => "Unknown",
    };
    let estimate = |now, full, rate| {
        let rate = number(rate).filter(|n| *n > 0)?;
        let now = number(now)?;
        let remaining = match status {
            "Charging" => number(full)?.saturating_sub(now),
            "Discharging" => now,
            _ => return None,
        };
        let mins = u128::from(remaining) * 60 / u128::from(rate);
        (mins <= 6000).then_some(mins as u64)
    };
    let health = |full, design| {
        let full = number(full).filter(|n| *n > 0)?;
        let design = number(design).filter(|n| *n > 0)?;
        Some((u128::from(full) * 100 / u128::from(design)).min(100) as u64)
    };
    Some(Reading {
        percent,
        status,
        minutes: estimate("energy_now", "energy_full", "power_now")
            .or_else(|| estimate("charge_now", "charge_full", "current_now")),
        health: health("energy_full", "energy_full_design")
            .or_else(|| health("charge_full", "charge_full_design")),
        cycles: number("cycle_count").filter(|n| (1..=i32::MAX as u64).contains(n)),
    })
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn mac(sample: &str) -> Option<Reading> {
    let line = sample.lines().find(|row| row.contains("%;"))?;
    let (before, after) = line.split_once("%;")?;
    let percent = before
        .split_whitespace()
        .next_back()?
        .parse::<u64>()
        .ok()
        .filter(|n| *n <= 100)?;
    let mut fields = after.split(';').map(str::trim);
    let status = match fields.next()? {
        "charging" => "Charging",
        "discharging" => "Discharging",
        "charged" => "Full",
        _ => "Connected",
    };
    let minutes = fields.next().and_then(|field| {
        if !matches!(status, "Charging" | "Discharging") {
            return None;
        }
        let (hours, mins) = field.split_whitespace().next()?.split_once(':')?;
        let mins = mins.parse::<u64>().ok().filter(|n| *n < 60)?;
        hours
            .parse::<u64>()
            .ok()?
            .checked_mul(60)?
            .checked_add(mins)
            .filter(|n| *n <= 6000)
    });
    Some(Reading {
        percent,
        status,
        minutes,
        cycles: None,
        health: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(data: &str) -> Value {
        let mut sample = json!({});
        let get = |key: &str| {
            data.lines()
                .filter_map(|l| l.split_once('='))
                .find_map(|(k, v)| (k == key).then(|| v.to_owned()))
        };
        if let Some(r) = linux(get, || get("ac_online").as_deref() == Some("1")) {
            r.insert(&mut sample);
        }
        sample
    }
    #[test]
    fn discharge_charge_health_and_cycles_use_consistent_units() {
        let battery = fixture(
            "status=Discharging\ncapacity=61\ncycle_count=212\nenergy_now=30000000\nenergy_full=47000000\nenergy_full_design=50000000\npower_now=10000000",
        );
        assert_eq!(battery["battery_minutes"], 180);
        assert_eq!(battery["battery_health_percent"], 94);
        assert_eq!(battery["battery_cycles"], 212);
        let battery = fixture(
            "status=Charging\ncapacity=40\ncycle_count=0\ncharge_now=2000000\ncharge_full=5000000\ncharge_full_design=4000000\ncurrent_now=1500000",
        );
        assert_eq!(battery["battery_minutes"], 120);
        assert_eq!(battery["battery_health_percent"], 100);
        assert!(battery["battery_cycles"].is_null());
    }
    #[test]
    fn unknown_absent_and_invalid_readings() {
        for row in ["capacity=80\npresent=0", "ac_online=1", "capacity=255"] {
            assert_eq!(fixture(row), json!({}));
        }
        let ac = fixture("capacity=80\nstatus=Unknown\nac_online=1");
        assert_eq!(ac["battery_status"], "Connected");
        for row in [
            "energy_now=200\ncurrent_now=100",
            "energy_now=18446744073709551615\npower_now=1",
            "charge_now=20\ncurrent_now=0",
        ] {
            let sample = fixture(&format!("capacity=40\nstatus=Discharging\n{row}"));
            assert!(sample["battery_minutes"].is_null());
        }
    }
    #[test]
    fn pmset_estimates_are_optional_and_limited_to_battery_line() {
        assert_eq!(
            mac("Battery-0 84%; charging; 0:52 remaining")
                .unwrap()
                .minutes,
            Some(52)
        );
        assert_eq!(
            mac("Battery-0 34%; discharging; 2:12 remaining")
                .unwrap()
                .minutes,
            Some(132)
        );
        for value in [
            "(no estimate)",
            "1:60",
            "999:12",
            "(no estimate)\n1:30 remaining",
        ] {
            assert!(
                mac(&format!("Battery-0 14%; charging; {value}"))
                    .unwrap()
                    .minutes
                    .is_none()
            );
        }
        assert!(mac("battery 120%; charging;").is_none());
        assert!(mac("AC Power").is_none());
    }
}
