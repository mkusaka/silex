//! FFmpeg receives a single video input and emits unmirrored raw RGBA.
//! A supervisor can stop the capture even when the reader is blocked.
use super::{H, W, scan};
use eframe::egui;
use std::{
    io::{BufReader, Read},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Device {
    pub name: String,
    source: String,
}

fn command() -> Command {
    let mut c = Command::new("ffmpeg");
    c.env_remove("FFREPORT")
        .args(["-nostdin", "-hide_banner"])
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
fn normalize(os: &str, output: &str) -> Vec<Device> {
    let mut devices = Vec::new();
    for line in output.lines() {
        match os {
            "windows" => {
                if let Some(text) = line.trim_end().strip_suffix(" (video)")
                    && let Some((_, name)) = text.split_once('"')
                    && let Some(name) = name.strip_suffix('"')
                    && !name.is_empty()
                    && !name.contains([':', '"'])
                    && !name.chars().any(char::is_control)
                {
                    devices.push(Device {
                        name: name.into(),
                        source: format!("video={name}"),
                    });
                }
            }
            "macos" => {
                if line.contains("AVFoundation audio devices") {
                    break;
                }
                if let Some((_, tail)) = line.rsplit_once('[')
                    && let Some((id, name)) = tail.split_once("] ")
                    && id.parse::<u8>().is_ok()
                    && !name.to_ascii_lowercase().starts_with("capture screen")
                    && !name.contains(':')
                    && !name.chars().any(char::is_control)
                    && !name.starts_with(|c: char| c.is_ascii_digit())
                    && !matches!(name, "none" | "default")
                    && !name.trim().is_empty()
                {
                    devices.push(Device {
                        name: name.into(),
                        source: format!("{name}:none"),
                    });
                }
            }
            "linux"
                if line
                    .strip_prefix("video")
                    .is_some_and(|id| id.parse::<u8>().is_ok()) =>
            {
                devices.push(Device {
                    name: line.into(),
                    source: format!("/dev/{line}"),
                });
            }
            _ => {}
        }
        if devices.len() >= 32 {
            break;
        }
    }
    devices
}

pub(super) fn discover() -> Result<Vec<Device>, String> {
    let os = std::env::consts::OS;
    let devices = if os == "linux" {
        let mut nodes: Vec<_> = std::fs::read_dir("/dev")
            .map_err(|_| "Camera devices unavailable")?
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .into_string()
                    .ok()
                    .filter(|s| !s.chars().any(char::is_control))
            })
            .collect();
        nodes.sort();
        normalize(os, &nodes.join("\n"))
    } else {
        let args = match os {
            "macos" => ["-f", "avfoundation", "-list_devices", "true", "-i", ""],
            "windows" => ["-f", "dshow", "-list_devices", "true", "-i", "dummy"],
            _ => return Err("Camera preview is unavailable on this platform.".into()),
        };
        let mut child = command()
            .args(args)
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|_| "Install FFmpeg to list and preview cameras.")?;
        let (tx, rx) = mpsc::sync_channel(1);
        let stderr = child.stderr.take().ok_or("Camera discovery failed")?;
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.take(128 * 1024).read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let result = rx.recv_timeout(Duration::from_secs(8));
        let _ = child.kill();
        let _ = child.wait();
        normalize(
            os,
            &String::from_utf8_lossy(&result.map_err(|_| "Camera discovery timed out")?),
        )
    };
    if devices.is_empty() {
        Err(
            "No available camera. Check camera permissions and the FFmpeg video input backend."
                .into(),
        )
    } else {
        Ok(devices)
    }
}

fn input(os: &str, device: &Device) -> Result<Command, String> {
    let mut c = command();
    c.args([
        "-loglevel",
        "error",
        "-f",
        match os {
            "linux" => "v4l2",
            "macos" => "avfoundation",
            "windows" => "dshow",
            _ => return Err("Unsupported camera backend".into()),
        },
    ]);
    if os == "macos" {
        c.args(["-framerate", "30"]);
    }
    c.args(["-i",&device.source,"-map","0:v:0","-an","-sn","-dn","-vf",&format!("fps=15,scale={W}:{H}:force_original_aspect_ratio=decrease,pad={W}:{H}:(ow-iw)/2:(oh-ih)/2"),"-pix_fmt","rgba","-f","rawvideo","pipe:1"]);
    c.stdout(Stdio::piped()).stderr(Stdio::null());
    Ok(c)
}

pub(super) struct Frame {
    pub rgba: Vec<u8>,
    pub hit: Option<scan::Hit>,
}
pub(super) struct Preview {
    stop: Arc<AtomicBool>,
    pub frames: mpsc::Receiver<Frame>,
    pub error: mpsc::Receiver<String>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Preview {
    pub fn start(ctx: &egui::Context, device: &Device) -> Result<Self, String> {
        let mut child = input(std::env::consts::OS, device)?
            .spawn()
            .map_err(|_| "Install FFmpeg to preview a camera.")?;
        let stdout = child.stdout.take().ok_or("Camera pipe unavailable")?;
        let mut reader = BufReader::new(stdout);
        let (sender, frames) = mpsc::sync_channel(1);
        let (notify, error) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("silex-camera-stop"), Arc::clone(&stop))
        });
        let cancel = Arc::clone(&stop);
        let context = ctx.clone();
        let deadline = Arc::new(Mutex::new(Instant::now() + Duration::from_secs(15)));
        let last = Arc::clone(&deadline);
        let closed = Arc::clone(&stop);
        let repaint = ctx.clone();
        let reader = thread::spawn(move || {
            let mut next_scan = Instant::now();
            while !closed.load(Ordering::Acquire) {
                let mut rgba = vec![0; W * H * 4];
                if reader.read_exact(&mut rgba).is_err() {
                    break;
                }
                let now = Instant::now();
                if let Ok(mut at) = last.lock() {
                    *at = now + Duration::from_secs(4);
                }
                let hit = if now >= next_scan {
                    next_scan = now + Duration::from_millis(350);
                    scan::detect(&rgba)
                } else {
                    None
                };
                match sender.try_send(Frame { rgba, hit }) {
                    Ok(()) => repaint.request_repaint(),
                    Err(mpsc::TrySendError::Full(_)) => {}
                    Err(mpsc::TrySendError::Disconnected(_)) => break,
                }
            }
        });
        thread::spawn(move || {
            while !cancel.load(Ordering::Acquire)
                && !reader.is_finished()
                && deadline.lock().is_ok_and(|at| *at > Instant::now())
            {
                thread::sleep(Duration::from_millis(40));
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            if !cancel.load(Ordering::Acquire) {
                let _ = notify.send(
                    "Preview stopped. Check camera permissions or select another device.".into(),
                );
                context.request_repaint();
            }
        });
        Ok(Self {
            stop,
            frames,
            error,
        })
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enumerate_only_video_without_launching_a_provider() {
        let mac = normalize(
            "macos",
            "[AVFoundation] [0] Camera\n[AVFoundation] [1] Capture screen 0\n[AVFoundation] AVFoundation audio devices:\n[AVFoundation] [0] Mic",
        );
        assert_eq!(mac.len(), 1);
        assert_eq!(mac[0].source, "Camera:none");
        let win = normalize(
            "windows",
            "[dshow] \"Web Camera\" (video)\n[dshow] \"Mic\" (audio)\n[dshow] \"Bad:audio=input\" (video)",
        );
        assert_eq!(win.len(), 1);
        assert_eq!(win[0].source, "video=Web Camera");
        let linux = normalize("linux", "video0\nvideo-1\nvideo../file\naudio");
        assert_eq!(linux.len(), 1);
        for (os, d) in [
            ("linux", &linux[0]),
            ("macos", &mac[0]),
            ("windows", &win[0]),
        ] {
            let c = input(os, d).unwrap();
            assert_eq!(c.get_args().filter(|v| *v == "-i").count(), 1);
            assert!(c.get_args().any(|v| v == "-an"));
            assert_eq!(c.get_args().last().unwrap(), "pipe:1");
        }
    }
}
