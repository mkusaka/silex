//! One process-wide listener feeds the current registration. Native focus
//! lookup happens on a worker so it cannot stall the window event loop.
use super::{Context, Id, ViewportCommand};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};
#[path = "focus.rs"]
mod focus;

static LISTENER: Mutex<Option<mpsc::Sender<GlobalHotKeyEvent>>> = Mutex::new(None);
const RETRY: Duration = Duration::from_millis(80);
fn grace(mode: &str) -> Duration {
    Duration::from_secs(match mode {
        "ai" | "clipboard" | "emoji" | "gif" | "snippets" | "quicklinks" | "dictionary"
        | "timers" | "tabs" | "windows" | "menus" | "history" | "translate" | "plugin" | "deck" => {
            60
        }
        "storage" | "weather" | "schedule" | "processes" | "widgets" | "camera" | "audio"
        | "bluetooth" | "settings" | "contacts" | "monitor" | "shell" => 15,
        "tour" => 86_400,
        _ => 0,
    })
}

struct Session {
    visible: bool,
    focused: bool,
    hidden: Option<Instant>,
    elapsed: Option<Duration>,
    retry: Option<Instant>,
    previous: Option<focus::Target>,
    generation: u64,
}
impl Session {
    fn new() -> Self {
        Self {
            visible: true,
            focused: false,
            hidden: None,
            elapsed: None,
            retry: None,
            previous: None,
            generation: 0,
        }
    }
    fn record(&mut self, show: bool, summoned: bool, now: Instant) {
        self.generation = self.generation.wrapping_add(1);
        self.visible = show;
        self.retry = show.then_some(now + RETRY);
        self.elapsed = None;
        if show {
            let hidden = self.hidden.take();
            if summoned {
                self.elapsed = Some(
                    hidden
                        .and_then(|t| now.checked_duration_since(t))
                        .unwrap_or(Duration::MAX),
                );
            }
        } else {
            self.focused = false;
            self.hidden = Some(now);
            self.previous = None;
        }
    }
    fn reset(&mut self, mode: &str) -> bool {
        let grace = grace(mode);
        self.elapsed
            .take()
            .is_some_and(|d| grace.is_zero() || d > grace)
    }
}

type Shared = Arc<Mutex<Session>>;
fn id() -> Id {
    Id::new("silex-summon")
}
pub(super) fn sync_visibility(ctx: &Context, show: bool) {
    if let Some(state) = ctx
        .data(|d| d.get_temp::<Weak<Mutex<Session>>>(id()))
        .and_then(|w| w.upgrade())
        && let Ok(mut s) = state.lock()
    {
        s.record(show, false, Instant::now());
    }
}

fn toggle(ctx: &Context, state: &Shared) {
    let (hide, generation) = {
        let Ok(s) = state.lock() else { return };
        (s.visible && s.focused, s.generation)
    };
    if hide {
        dismiss(ctx, state, true);
        return;
    }
    let target = focus::capture();
    {
        let Ok(mut s) = state.lock() else { return };
        if generation != s.generation {
            return;
        }
        s.previous = target;
        s.record(true, true, Instant::now());
    }
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}
fn dismiss(ctx: &Context, state: &Shared, restore: bool) {
    let target = {
        let Ok(mut s) = state.lock() else { return };
        if !s.visible {
            return;
        }
        let target = s.previous.take();
        s.record(false, false, Instant::now());
        target
    };
    if restore && let Some(target) = target {
        focus::restore(target)
    }
    super::stop_preview(ctx);
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    ctx.request_repaint();
}

pub struct Shortcut {
    manager: GlobalHotKeyManager,
    key: HotKey,
    state: Shared,
}
fn configured(config: &Path) -> Result<HotKey, String> {
    let spec = if let Some(value) = silex::settings::registry::hotkey(config) {
        value
    } else {
        match std::fs::read_to_string(config.join("hotkey.txt")) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "Ctrl+Alt+Space".into(),
            Err(e) => return Err(e.to_string()),
        }
    };
    spec.trim().parse::<HotKey>().map_err(|e| e.to_string())
}
impl Shortcut {
    pub fn register(
        ctx: &Context,
        config: &Path,
        override_spec: Option<&str>,
    ) -> Result<Self, String> {
        let key = if let Some(s) = override_spec {
            s.to_ascii_lowercase()
                .replace("opt+", "alt+")
                .replace("cmd+", "super+")
                .parse::<HotKey>()
                .map_err(|e| e.to_string())?
        } else {
            configured(config)?
        };
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
            if let Ok(listener) = LISTENER.lock()
                && let Some(tx) = listener.as_ref()
            {
                let _ = tx.send(e);
            }
        }));
        manager.register(key).map_err(|e| e.to_string())?;
        let state = Arc::new(Mutex::new(Session::new()));
        ctx.data_mut(|d| d.insert_temp(id(), Arc::downgrade(&state)));
        let weak = Arc::downgrade(&state);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        *LISTENER
            .lock()
            .map_err(|_| "Shortcut listener unavailable")? = Some(tx);
        std::thread::spawn(move || {
            let mut down = false;
            for event in rx {
                if event.id() != key.id() {
                    continue;
                }
                let pressed = event.state() == HotKeyState::Pressed;
                if pressed && !down {
                    let Some(state) = weak.upgrade() else { break };
                    toggle(&ctx, &state);
                }
                down = pressed;
            }
        });
        Ok(Self {
            manager,
            key,
            state,
        })
    }

    pub fn observe(&self, ctx: &Context, mode: &str, allow_blur: bool) -> bool {
        let focused = ctx.input(|i| i.focused);
        let now = Instant::now();
        let mut retry = false;
        let mut delay = None;
        let reset;
        let blur;
        {
            let Ok(mut s) = self.state.lock() else {
                return false;
            };
            if !s.visible {
                return false;
            }
            reset = s.reset(mode);
            blur = allow_blur
                && s.focused
                && !focused
                && s.retry.is_none()
                && !matches!(mode, "tour" | "camera" | "storage");
            s.focused = focused;
            if focused {
                s.retry = None
            } else if let Some(at) = s.retry {
                if now >= at {
                    s.retry = None;
                    retry = true;
                } else {
                    delay = Some(at - now);
                }
            }
        }
        if let Some(delay) = delay {
            ctx.request_repaint_after(delay)
        }
        if retry {
            ctx.send_viewport_cmd(ViewportCommand::Focus)
        }
        if blur {
            dismiss(ctx, &self.state, false)
        }
        reset
    }

    pub fn hide(&self, ctx: &Context) {
        dismiss(ctx, &self.state, true)
    }
    pub fn hide_after_launch(&self, ctx: &Context) {
        dismiss(ctx, &self.state, false)
    }
}
impl Drop for Shortcut {
    fn drop(&mut self) {
        if let Ok(mut listener) = LISTENER.lock() {
            *listener = None;
        }
        let _ = self.manager.unregister(self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_grace_boundaries_and_first_frame_only() {
        let now = Instant::now();
        for (mode, secs) in [("clipboard", 60), ("weather", 15), ("tour", 86400)] {
            for (elapsed, reset) in [(secs, false), (secs + 1, true)] {
                let mut session = Session::new();
                session.record(false, false, now);
                session.record(true, true, now + Duration::from_secs(elapsed));
                assert_eq!(session.reset(mode), reset);
                assert!(!session.reset(mode));
            }
        }
        let mut session = Session::new();
        session.record(false, false, now);
        session.record(true, true, now);
        assert!(session.reset("root"));
        session.record(false, false, now + RETRY);
        session.record(true, true, now);
        assert!(session.reset("clipboard"));
    }
    #[test]
    fn tray_and_mcp_visibility_update_shortcut_state() {
        let ctx = Context::default();
        let state = Arc::new(Mutex::new(Session::new()));
        ctx.data_mut(|d| d.insert_temp(id(), Arc::downgrade(&state)));
        super::super::set_visible(&ctx, false);
        assert!(!state.lock().unwrap().visible);
        super::super::set_visible(&ctx, true);
        let mut state = state.lock().unwrap();
        assert!(state.visible && state.retry.is_some());
        assert!(!state.reset("root"));
    }
    #[test]
    fn typed_override_precedes_legacy_shortcut() {
        let home = std::env::temp_dir().join(format!("silex-hotkey-{}", getrandom::u64().unwrap()));
        let config = home.join("config");
        std::fs::create_dir_all(&config).unwrap();
        let default = configured(&config).unwrap();
        std::fs::write(config.join("hotkey.txt"), "Alt+Q\n").unwrap();
        assert_ne!(configured(&config).unwrap(), default);
        silex::settings::registry::command(
            &config,
            false,
            "set",
            &["summon_hotkey".into(), "ctrl+shift+k".into()],
        )
        .unwrap();
        assert_eq!(
            configured(&config).unwrap(),
            "Ctrl+Shift+K".parse::<HotKey>().unwrap()
        );
        std::fs::remove_dir_all(&home).unwrap();
    }
}
