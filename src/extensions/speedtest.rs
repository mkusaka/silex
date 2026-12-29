//! Synthetic-output-friendly parsers for Apple, Ookla and Python speed reports.
use crate::services::{Cancel, checked};
use serde_json::Value;
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Metrics {
    pub download: Option<f64>,
    pub upload: Option<f64>,
    pub latency: Option<f64>,
}
fn valid(value: f64) -> Option<f64> {
    (value > 0. && value < 1_000_000.).then_some(value)
}
fn display(v: f64) -> String {
    if v < 0.01 {
        return "<0.01".into();
    }
    let s = if v >= 1000. {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    s.trim_end_matches('0').trim_end_matches('.').into()
}
fn metric(s: &str, time: bool) -> Option<f64> {
    let s = s.trim();
    let index = s.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ','))?;
    let number = s[..index].replace(',', ".").parse::<f64>().ok()?;
    let unit = s[index..]
        .trim()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '/')
        .next()?;
    let factor = match (time, unit) {
        (true, "ms" | "milliseconds" | "millisecond") | (false, "mbps" | "mbit/s") => 1.,
        (true, "seconds") | (false, "gbps" | "gbit/s") => 1000.,
        (false, "kbps" | "kbit/s") => 0.001,
        (false, "bps" | "bit/s") => 0.000001,
        _ => return None,
    };
    valid(number * factor)
}
impl Metrics {
    pub fn labels(self) -> [(&'static str, Option<String>); 3] {
        [
            (
                "Download",
                self.download.map(|v| format!("{} Mbps", display(v))),
            ),
            (
                "Upload",
                self.upload.map(|v| format!("{} Mbps", display(v))),
            ),
            (
                "Idle latency",
                self.latency.map(|v| format!("{} ms", display(v))),
            ),
        ]
    }
    pub fn summary(self) -> String {
        self.labels()
            .into_iter()
            .filter_map(|(k, v)| v.map(|s| format!("{k}: {s}")))
            .collect::<Vec<_>>()
            .join(" · ")
    }
    fn json(&mut self, v: &Value, live: bool) {
        match v["event_type"].as_str() {
            Some("progress") if live => (),
            Some("final") | None => (),
            _ => return,
        }
        let get = |v: &Value, factor: f64| {
            v.as_f64()
                .or_else(|| v.as_str()?.parse().ok())
                .and_then(|n| valid(n * factor))
        };
        self.download = get(&v["dl_throughput"], 1e-6)
            .or_else(|| get(&v["downlink_capacity_mbps"], 1.))
            .or(self.download);
        self.upload = get(&v["ul_throughput"], 1e-6)
            .or_else(|| get(&v["uplink_capacity_mbps"], 1.))
            .or(self.upload);
        self.latency = get(&v["base_rtt"], 1.)
            .or_else(|| get(&v["idle_latency_ms"], 1.))
            .or(self.latency);
        if v["server"].is_object() {
            if v["client"].is_object() {
                self.download = get(&v["download"], 1e-6).or(self.download);
                self.upload = get(&v["upload"], 1e-6).or(self.upload);
                self.latency = get(&v["ping"], 1.).or(self.latency);
            } else {
                self.download = get(&v["download"]["bandwidth"], 8e-6).or(self.download);
                self.upload = get(&v["upload"]["bandwidth"], 8e-6).or(self.upload);
                self.latency = get(&v["ping"]["latency"], 1.).or(self.latency);
            }
        }
    }
    fn line(&mut self, line: &str, live: bool) {
        let line = line
            .replace("\x1b[2K", "")
            .replace("\x1b[K", "")
            .trim()
            .to_ascii_lowercase();
        let Some((key, value)) = line.split_once(':') else {
            return;
        };
        match key.trim() {
            "download" | "downlink capacity" => {
                self.download = metric(value, false).or(self.download)
            }
            "upload" | "uplink capacity" => self.upload = metric(value, false).or(self.upload),
            "idle latency" | "latency" | "ping" => {
                self.latency = metric(value, true).or(self.latency)
            }
            "downlink" | "uplink" if live => {
                let rates = value.replace("capacity ", "");
                if key.trim() == "downlink" {
                    self.download = metric(&rates, false).or(self.download);
                    if let Some((_, v)) = rates.split_once("uplink:") {
                        self.upload = metric(v, false).or(self.upload)
                    }
                } else {
                    self.upload = metric(&rates, false).or(self.upload)
                }
            }
            host if host.starts_with("hosted by ") => {
                self.latency = metric(value, true).or(self.latency)
            }
            _ => (),
        }
    }
    pub fn parse(raw: &str, live: bool) -> Self {
        let mut m = Self::default();
        let mut json = String::new();
        for line in raw.split(['\r', '\n']).map(str::trim) {
            if !json.is_empty() || line.starts_with('{') {
                json.push_str(line);
                if line.ends_with('}') {
                    match serde_json::from_str::<Value>(&json) {
                        Ok(v) => m.json(&v, live),
                        Err(e) if e.is_eof() => continue,
                        _ => (),
                    }
                    json.clear();
                }
            } else {
                m.line(line, live)
            }
        }
        m
    }
}

#[derive(Clone, Debug)]
pub struct Tool {
    binary: PathBuf,
    pub apple: bool,
}
pub(super) fn discover_tool() -> Option<Tool> {
    let path = PathBuf::from("/usr/bin/networkQuality");
    if cfg!(target_os = "macos") && path.is_file() {
        return Some(Tool {
            binary: path,
            apple: true,
        });
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .find_map(|path| {
            let binary = path.join(if cfg!(windows) {
                "speedtest.exe"
            } else {
                "speedtest"
            });
            binary.is_file().then_some(Tool {
                binary,
                apple: false,
            })
        })
}
impl Tool {
    pub fn label(&self) -> &'static str {
        if self.apple {
            "networkQuality"
        } else {
            "speedtest"
        }
    }
    pub fn run(&self, stop: &Cancel, progress: impl Fn(Metrics)) -> Result<Metrics, String> {
        let mut cmd = Command::new(&self.binary);
        if self.apple
            && checked(
                Command::new(&self.binary).arg("--help"),
                None,
                65536,
                stop,
                3,
            )
            .is_ok_and(|b| String::from_utf8_lossy(&b).contains("--json"))
        {
            cmd.arg("--json");
        }
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start speed test.")?;
        let mut stdout = child.stdout.take().ok_or("Missing measurement stream.")?;
        let (tx, rx) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let start = Instant::now();
        let mut last = None;
        let mut raw = Vec::new();
        let result = loop {
            if stop.load(Ordering::Relaxed) {
                break Err("Cancelled");
            }
            if start.elapsed() > Duration::from_secs(120) {
                break Err("Speed test timed out.");
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(chunk) => {
                    if raw.len() + chunk.len() > 1048576 {
                        break Err("Unexpected tool output.");
                    }
                    raw.extend_from_slice(&chunk);
                    if last.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(250)) {
                        progress(Metrics::parse(&String::from_utf8_lossy(&raw), true));
                        last = Some(Instant::now());
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => match child.try_wait() {
                    Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                    Ok(Some(status)) if status.success() => break Ok(()),
                    _ => {
                        break Err(
                            "Speed test failed. Check connectivity and any terms in Terminal.",
                        );
                    }
                },
            }
        };
        if result.is_err() {
            let _ = child.kill();
        }
        let _ = child.wait();
        result?;
        let final_metrics = Metrics::parse(&String::from_utf8_lossy(&raw), false);
        if final_metrics == Metrics::default() {
            return Err("No final readings available.".into());
        }
        Ok(final_metrics)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apple_final_does_not_inherit_progress() {
        let raw = r#"{"event_type":"progress","downlink_capacity_mbps":412.34,"uplink_capacity_mbps":2}
{"event_type":"final",
"dl_throughput":523456000,"base_rtt":12.304,"interface_name":"hidden"}"#;
        assert_eq!(Metrics::parse(raw, true).upload, Some(2.));
        assert_eq!(
            Metrics::parse(raw, false).summary(),
            "Download: 523.46 Mbps · Idle latency: 12.3 ms"
        );
        assert_eq!(
            Metrics::parse(raw.lines().next().unwrap(), false),
            Metrics::default()
        );
    }
    #[test]
    fn normalize_tool_units_and_exclude_metadata() {
        let ookla = r#"{"server":{"name":"sample"},"ping":{"latency":9.8},"download":{"bandwidth":5000000},"upload":{"bandwidth":1000000}}"#;
        let python = r#"{"client":{"ip":"192.0.2.1"},"server":{},"download":40000000,"upload":8000000,"ping":9.8}"#;
        let summary = "Download: 40 Mbps · Upload: 8 Mbps · Idle latency: 9.8 ms";
        for raw in [
            ookla,
            python,
            "Download: 40 Mbit/s\rUpload: 8 Mbps\nHosted by Example [10km]: 9.8 ms\n",
            "Idle latency: 9.8 ms (jitter: 3 ms)\nDownload: 0,04 Gbps\nUpload: 8000 Kbps",
        ] {
            assert_eq!(Metrics::parse(raw, false).summary(), summary)
        }
        let redraw = "\x1b[2KDownlink: capacity 60 Mbps Uplink: capacity 4 Mbps";
        assert_eq!(Metrics::parse(redraw, true).upload, Some(4.));
        assert_eq!(Metrics::parse(redraw, false), Metrics::default());
    }
}
