//! One tray helper per icon. A bounded pipe writer prevents the UI waiting on
//! the helper. Closing the channel sends EOF after pending data is flushed.
use super::{
    egui,
    tray::{self, Action},
};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

pub(super) struct Menu {
    child: Child,
    closing: Arc<AtomicBool>,
    updates: Option<mpsc::SyncSender<String>>,
    last: String,
    pub(super) events: mpsc::Receiver<Action>,
}
impl Menu {
    pub(super) fn new(ctx: egui::Context) -> Result<Self, String> {
        let (commands, events) = mpsc::channel();
        let (updates, rx) = mpsc::sync_channel::<String>(1);
        let mut helper = Self {
            child: Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-Command",
                    include_str!("tray.ps1"),
                ])
                .env("SILEX_PARENT_PID", std::process::id().to_string())
                .creation_flags(0x08000000)
                .stdout(Stdio::piped())
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?,
            closing: Arc::default(),
            updates: Some(updates),
            events,
            last: String::new(),
        };
        let mut stdin = helper
            .child
            .stdin
            .take()
            .ok_or("Cannot update tray helper.")?;
        let stdout = helper
            .child
            .stdout
            .take()
            .ok_or("Cannot read tray helper.")?;
        std::thread::Builder::new()
            .name("tray-status".into())
            .spawn(move || {
                for line in rx {
                    if stdin.write_all(line.as_bytes()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let closing = helper.closing.clone();
        let (sender, ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("tray-events".into())
            .spawn(move || {
                for event in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if event == "ready" {
                        let _ = sender.send(());
                    } else if let Some(command) = tray::parse(&event) {
                        if commands.send(command).is_err() {
                            break;
                        }
                        super::reveal(&ctx);
                    }
                }
                // An unexpected exit must not strand a hidden launcher. The
                // drop guard marks normal shutdown or icon changes first.
                drop(commands);
                if !closing.load(Ordering::Acquire) {
                    super::reveal(&ctx);
                }
            })
            .map_err(|e| e.to_string())?;
        ready
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Windows could not start the tray icon.")?;
        Ok(helper)
    }
    pub(super) fn status(&mut self, deadline: Option<i64>, meeting: &str) {
        if let Some(tx) = &self.updates {
            tray::update(tx, &mut self.last, deadline, meeting);
        }
    }
}
impl Drop for Menu {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release);
        self.updates.take();
        for _ in 0..12 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
