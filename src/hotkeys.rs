use eframe::egui::{Context, ViewportCommand};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub struct Shortcut {
    manager: GlobalHotKeyManager,
    key: HotKey,
    visible: Arc<AtomicBool>,
}
impl Shortcut {
    pub fn register(ctx: &Context, config: &std::path::Path) -> Result<Self, String> {
        let spec = match std::fs::read_to_string(config.join("hotkey.txt")) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "Ctrl+Alt+Space".to_string(),
            Err(e) => return Err(e.to_string()),
        };
        let key = spec.trim().parse::<HotKey>().map_err(|e| e.to_string())?;
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        manager.register(key).map_err(|e| e.to_string())?;
        let visible = Arc::new(AtomicBool::new(true));
        let state = Arc::clone(&visible);
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.id() != key.id() || event.state() != HotKeyState::Pressed {
                return;
            }
            let show = !state.fetch_xor(true, Ordering::Relaxed);
            ctx.send_viewport_cmd(ViewportCommand::Visible(show));
            if show {
                ctx.send_viewport_cmd(ViewportCommand::Focus)
            }
            ctx.request_repaint();
        }));
        Ok(Self {
            manager,
            key,
            visible,
        })
    }
    pub fn hide(&self, ctx: &Context) {
        self.visible.store(false, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false))
    }
}
impl Drop for Shortcut {
    fn drop(&mut self) {
        let _ = self.manager.unregister(self.key);
    }
}
