//! Windows formatted performance counters report bytes per second directly.
//! Aggregate directions independently. Never publish adapter identities.
use serde_json::{Value, json};

pub(super) const SCRIPT: &str = r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$os=Get-CimInstance Win32_OperatingSystem
$cpu=(Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
$usage=@{}
Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $_.IDProcess -gt 0 } | ForEach-Object { $usage[[int]$_.IDProcess]=$_.PercentProcessorTime }
$p=@(Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 64 | ForEach-Object { @{pid=$_.Id;name=$_.ProcessName;rss_bytes=$_.WorkingSet64;cpu_percent=$usage[$_.Id]} })
$drive=[IO.DriveInfo]::new($env:SystemDrive)
$bat=Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
$net=@(Get-CimInstance Win32_PerfFormattedData_Tcpip_NetworkInterface -ErrorAction SilentlyContinue |
  Where-Object { $_.Name -ne '_Total' -and $_.Name -notmatch 'Loopback' } |
  ForEach-Object { @{rx=$_.BytesReceivedPerSec;tx=$_.BytesSentPerSec} })
@{
 disk_total_bytes=$drive.TotalSize
 disk_free_bytes=$drive.AvailableFreeSpace
 battery_percent=$bat.EstimatedChargeRemaining
 battery_code=$bat.BatteryStatus
 battery_minutes=$bat.EstimatedRunTime
 cpu_percent=$cpu
 memory_total_bytes=1024L*$os.TotalVisibleMemorySize
 memory_used_bytes=1024L*($os.TotalVisibleMemorySize-$os.FreePhysicalMemory)
 processes=$p
 network=$net
} | ConvertTo-Json -Depth 4 -Compress"#;

fn rate(rows: &[Value], field: &str) -> Option<u64> {
    let mut values = rows.iter().filter_map(|r| r[field].as_u64());
    let first = values.next()?;
    values.try_fold(first, u64::checked_add)
}

pub(super) fn parse(text: &str) -> Result<Value, String> {
    let invalid = "invalid system counters";
    let mut sample: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid)?;
    let object = sample.as_object_mut().ok_or(invalid)?;
    let readings = object.remove("network").unwrap_or_default();
    let rows = readings.as_array().map_or(&[][..], Vec::as_slice);
    object.insert("rx_bytes_per_sec".into(), json!(rate(rows, "rx")));
    object.insert("tx_bytes_per_sec".into(), json!(rate(rows, "tx")));
    let code = object.remove("battery_code").and_then(|n| n.as_u64());
    let pct = object
        .get("battery_percent")
        .and_then(Value::as_u64)
        .filter(|v| *v <= 100);
    let status = pct.map(|_| match code {
        Some(1 | 4 | 5) => "Discharging",
        Some(3) => "Full",
        Some(6..=9) => "Charging",
        Some(2 | 11) => "Connected",
        _ => "Unknown",
    });
    let minutes = object
        .get("battery_minutes")
        .and_then(Value::as_u64)
        .filter(|m| status == Some("Discharging") && *m <= 6000);
    object.insert("battery_minutes".into(), json!(minutes));
    object.insert("battery_percent".into(), json!(pct));
    object.insert("battery_status".into(), json!(status));
    Ok(sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_and_remove_transient_data() {
        assert!(SCRIPT.contains("Win32_PerfFormattedData_Tcpip_NetworkInterface"));
        assert!(SCRIPT.contains("$_.Name -ne '_Total'"));
        let sample=parse("\u{feff}{\"network\":[{\"rx\":1200,\"tx\":0},{\"rx\":300,\"tx\":42}],\"cpu_percent\":30,\"processes\":[]}").unwrap();
        assert_eq!(sample["rx_bytes_per_sec"], 1500);
        assert_eq!(sample["tx_bytes_per_sec"], 42);
        assert_eq!(sample["cpu_percent"], 30);
        assert_eq!(sample["processes"], json!([]));
        assert!(sample.get("network").is_none());
        assert!(sample.get("battery_code").is_none());
        assert!(sample["battery_status"].is_null());
    }
    #[test]
    fn missing_or_reset_counters_are_distinct_from_zero() {
        for rows in [
            json!(null),
            json!([]),
            json!([{"rx":-10}]),
            json!([{"rx":u64::MAX},{"rx":1}]),
        ] {
            let s = parse(&json!({"network":rows}).to_string()).unwrap();
            assert!(s["rx_bytes_per_sec"].is_null() && s["tx_bytes_per_sec"].is_null());
        }
        let s = parse(r#"{"network":[{"rx":0,"tx":null}]}"#).unwrap();
        assert_eq!(s["rx_bytes_per_sec"], 0);
        assert!(s["tx_bytes_per_sec"].is_null());
        assert!(parse("[]").is_err());
    }
    #[test]
    fn estimates_require_discharging_and_ignore_windows_sentinel() {
        for (status, minutes, expected) in
            [(1, 125, Some(125)), (1, 71582788, None), (6, 125, None)]
        {
            let sample = parse(
                &json!({"battery_percent":17,"battery_code":status,"battery_minutes":minutes})
                    .to_string(),
            )
            .unwrap();
            assert_eq!(sample["battery_minutes"], json!(expected));
        }
    }
    #[test]
    fn battery_codes_and_out_of_range_sensor() {
        for (code, status) in [
            (1, "Discharging"),
            (3, "Full"),
            (5, "Discharging"),
            (6, "Charging"),
            (7, "Charging"),
            (8, "Charging"),
            (9, "Charging"),
            (2, "Connected"),
            (10, "Unknown"),
        ] {
            let sample =
                parse(&json!({"battery_percent":17,"battery_code":code}).to_string()).unwrap();
            assert_eq!(sample["battery_status"], status);
        }
        let bad = parse(r#"{"battery_percent":255,"battery_code":6}"#).unwrap();
        assert!(bad["battery_status"].is_null() && bad["battery_percent"].is_null());
    }
}
