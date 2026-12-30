use super::{Panel, Receiver, egui, mpsc, native};
use native::devices::Snapshot;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Discovery {
    job: Option<Receiver<(bool, Snapshot)>>,
    started: Option<Instant>,
}
impl Panel {
    pub(in crate::desktop) fn discover_devices(&mut self, ctx: &egui::Context) {
        if !cfg!(target_os = "macos")
            || self.app.demo
            || self.app.mode != "root"
            || self.native.busy()
        {
            return;
        }
        let cache = &mut self.native.discovery;
        if let Some(job) = &cache.job {
            let mut changed = false;
            loop {
                match job.try_recv() {
                    Ok((audio, data)) => {
                        self.app.replace_devices(audio, &data);
                        changed = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        cache.job = None;
                        break;
                    }
                }
            }
            if changed {
                let key = self.rows.get(self.selected).map(|r| r.key.clone());
                if !self.actions {
                    self.refresh();
                    if let Some(pos) = self.rows.iter().position(|r| Some(&r.key) == key.as_ref()) {
                        self.selected = pos;
                    }
                }
            }
            return;
        }
        if self.query.trim().is_empty()
            || cache
                .started
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(2);
        cache.started = Some(Instant::now());
        cache.job = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for name in ["audio", "bluetooth"] {
                let snapshot = native::devices::load_for_search(name).unwrap_or_default();
                if tx.send((name == "audio", snapshot)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            drop(tx);
            ctx.request_repaint();
        });
    }
}
impl Panel {
    pub(in crate::desktop) fn open_device_command(
        &mut self,
        ctx: &egui::Context,
        panel: &'static str,
        key: String,
    ) {
        let mut devices = self.native.demo_snapshots.open(panel, ctx, self.app.demo);
        devices.request_command(ctx, key);
        self.native.demo_snapshots.remember(&devices);
        self.native.devices = Some(devices);
        ctx.request_repaint();
    }
}
