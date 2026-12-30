//! Only aggregate readings are copied. Process records and host identifiers
//! are never part of the desktop summary.
use super::{Value, scaled};

pub(super) fn battery_label(data: &Value) -> &'static str {
    match data["battery_status"].as_str() {
        Some("Charging") => "Charging",
        Some("Full") => "Charged",
        Some("Discharging") => "On battery",
        Some("Connected" | "Not charging") => "Not charging",
        _ => "Unknown",
    }
}
pub(super) fn battery_note(data: &Value) -> String {
    let status = battery_label(data);
    let mut note = status.to_owned();
    if let Some(mins) = data["battery_minutes"].as_u64().filter(|v| *v <= 6000) {
        let time = if mins >= 60 {
            format!("{}h {}m", mins / 60, mins % 60)
        } else {
            format!("{mins}m")
        };
        match status {
            "Charging" => note = format!("Charging · {time} to full"),
            "On battery" => note = format!("{time} left"),
            _ => {}
        }
    }
    if let Some(h) = data["battery_health_percent"]
        .as_u64()
        .filter(|v| *v <= 100)
    {
        note.push_str(&format!(" · {h}% health"));
    }
    if let Some(c) = data["battery_cycles"].as_u64().filter(|v| *v > 0) {
        note.push_str(&format!(" · {c} cycles"));
    }
    note
}

pub(super) fn memory(data: &Value) -> String {
    if !data["memory_used_bytes"].is_u64()
        || data["memory_total_bytes"].as_u64().unwrap_or_default() == 0
    {
        return "—".into();
    }
    let used = scaled(&data["memory_used_bytes"], 1024, "");
    let total = scaled(&data["memory_total_bytes"], 1024, "");
    let pressure = match data["pressure"].as_str() {
        Some("Warn" | "Warning") => " (Elevated)",
        Some("Critical") => " (Critical)",
        Some("Normal") => " (Normal)",
        _ => "",
    };
    format!("{used} of {total}{pressure}")
}

pub(super) fn disk(data: &Value) -> String {
    if !data["disk_free_bytes"].is_u64()
        || data["disk_total_bytes"].as_u64().unwrap_or_default() == 0
    {
        return "—".into();
    }
    format!(
        "{} free of {}",
        scaled(&data["disk_free_bytes"], 1000, ""),
        scaled(&data["disk_total_bytes"], 1000, "")
    )
}

pub(super) fn summary(data: &Value) -> String {
    let cpu = data["cpu_percent"]
        .as_f64()
        .map_or_else(|| "—".into(), |v| format!("{v:.1}%"));
    let mem = memory(data);
    let disk = disk(data);
    let bat = data["battery_percent"]
        .as_u64()
        .filter(|v| *v <= 100)
        .map_or_else(
            || "No battery".into(),
            |v| format!("{v}% {}", battery_label(data)),
        );
    let net = if data["rx_bytes_per_sec"].is_u64() || data["tx_bytes_per_sec"].is_u64() {
        format!(
            "↓ {} ↑ {}",
            scaled(&data["rx_bytes_per_sec"], 1000, "/s"),
            scaled(&data["tx_bytes_per_sec"], 1000, "/s")
        )
    } else {
        "—".into()
    };
    format!("CPU: {cpu}\nMemory: {mem}\nDisk: {disk}\nBattery: {bat}\nNetwork: {net}")
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reference_summary_and_estimates_exclude_activity_records() {
        let mut data = super::super::super::demo_monitor();
        assert_eq!(
            summary(&data),
            "CPU: 24.6%\nMemory: 19.8 GB of 32.0 GB (Normal)\nDisk: 412 GB free of 994 GB\nBattery: 84% Charging\nNetwork: ↓ 1.3 MB/s ↑ 188 KB/s"
        );
        assert_eq!(
            battery_note(&data),
            "Charging · 52m to full · 94% health · 212 cycles"
        );
        data["battery_status"] = json!("Discharging");
        data["battery_minutes"] = json!(132);
        assert!(battery_note(&data).starts_with("2h 12m left"));
        assert_eq!(
            summary(&json!({})),
            "CPU: —\nMemory: —\nDisk: —\nBattery: No battery\nNetwork: —"
        );
    }
}
