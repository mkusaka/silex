//! One process-wide listener feeds the current registration. Native focus
//! lookup happens on a worker so it cannot stall the window event loop.
use super::{Context, Id, ViewportCommand};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use silex::{Launcher, Row, settings::bindings};
use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};
#[path = "focus.rs"]
mod focus;
mod items;
mod presets;
use items::Routes;

enum Delivery {
    Key(GlobalHotKeyEvent, Arc<Routes>),
    Changed(Arc<Routes>, u32),
}

struct Listener {
    tx: mpsc::Sender<Delivery>,
    active: u32,
    routes: Arc<Routes>,
}
static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

impl Listener {
    fn accepts(&self, snapshot: &Arc<Routes>, key: u32) -> bool {
        Arc::ptr_eq(&self.routes, snapshot)
            && (key == self.active || snapshot.dispatch.contains_key(&key))
    }

    fn publish(&self) -> Result<(), String> {
        self.tx
            .send(Delivery::Changed(self.routes.clone(), self.active))
            .map_err(|_| "Shortcut listener unavailable".into())
    }

    fn change_summon(&mut self, key: u32, routes: &mut Arc<Routes>) -> Result<(), String> {
        // A queued press must not become valid again when A → B → A
        // happens before the worker runs. Give each change its own snapshot.
        self.active = key;
        *routes = Arc::new((**routes).clone());
        self.routes = routes.clone();
        self.publish()
    }
}

fn retain_held(down: &mut HashSet<u32>, routes: &Routes, summon: u32) {
    down.retain(|id| *id == summon || routes.dispatch.contains_key(id));
}

fn current_routes(snapshot: &Arc<Routes>, key: u32) -> bool {
    LISTENER.lock().is_ok_and(|guard| {
        guard
            .as_ref()
            .is_some_and(|listener| listener.accepts(snapshot, key))
    })
}
const RETRY: Duration = Duration::from_millis(80);
fn grace(mode: &str) -> Duration {
    Duration::from_secs(match mode {
        "ai" | "clipboard" | "emoji" | "gif" | "snippets" | "quicklinks" | "dictionary"
        | "timers" | "tabs" | "windows" | "menus" | "history" | "app-icon" | "translate"
        | "plugin" | "deck" => 60,
        "storage" | "weather" | "schedule" | "processes" | "widgets" | "camera" | "audio"
        | "bluetooth" | "settings" | "contacts" | "monitor" | "shell" => 15,
        "tour" => 86_400,
        // Keep the result until Back, but reject the invalid timestamp
        // sentinel (Duration::MAX) used by Session::record.
        "speedtest" => return Duration::from_nanos(u64::MAX),
        _ => 0,
    })
}

#[derive(Debug, PartialEq, Eq)]
enum FocusChange {
    Keep,
    Wait(Duration),
    Retry,
    Dismiss,
}

struct Session {
    visible: bool,
    focused: bool,
    blur_deferred: bool,
    storage_awaiting_focus: bool,
    shown: Instant,
    hidden: Option<Instant>,
    hide_sent: bool,
    elapsed: Option<Duration>,
    retry: Option<Instant>,
    previous: Option<focus::Target>,
    generation: u64,
    #[cfg(any(windows, target_os = "macos", test))]
    summoned: bool,
    pending: Option<(String, String)>,
}
impl Session {
    fn new() -> Self {
        Self {
            visible: true,
            focused: false,
            blur_deferred: false,
            storage_awaiting_focus: false,
            shown: Instant::now(),
            hidden: None,
            hide_sent: false,
            elapsed: None,
            retry: None,
            previous: None,
            generation: 0,
            #[cfg(any(windows, target_os = "macos", test))]
            summoned: false,
            pending: None,
        }
    }
    fn record(&mut self, show: bool, summoned: bool, now: Instant) {
        self.generation = self.generation.wrapping_add(1);
        self.visible = show;
        self.blur_deferred = false;
        self.storage_awaiting_focus = false;
        #[cfg(any(windows, target_os = "macos", test))]
        {
            self.summoned = show && summoned;
        }
        self.hide_sent = false;
        self.pending = None;
        self.retry = show.then_some(now + RETRY);
        self.elapsed = None;
        if show {
            self.shown = now;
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
    fn protected(&mut self, mode: &str, focused: bool, storage_busy: bool) -> bool {
        // A native privacy sheet can outlive the final storage read. Never
        // reclaim focus from it, even if the request finishes immediately.
        self.storage_awaiting_focus =
            mode == "storage" && !focused && (storage_busy || self.storage_awaiting_focus);
        if self.storage_awaiting_focus {
            self.retry = None
        }
        matches!(mode, "tour" | "camera")
            || self.storage_awaiting_focus
            || (mode == "storage" && storage_busy)
    }
    fn focus_change(
        &mut self,
        now: Instant,
        focused: bool,
        allow_blur: bool,
        native: Option<focus::Foreground>,
    ) -> FocusChange {
        let was_focused = self.focused;
        self.focused = focused;
        #[cfg(any(windows, target_os = "macos", test))]
        if was_focused && !focused {
            self.summoned = false;
        }
        if focused {
            self.blur_deferred = false;
            self.retry = None;
            return FocusChange::Keep;
        }
        self.blur_deferred |= was_focused;
        if let Some(at) = self.retry {
            if now < at {
                return FocusChange::Wait(at - now);
            }
            self.retry = None;
            // A delayed event loop must not reclaim a new foreground app.
            if native.is_some_and(|fg| {
                fg.retry && now.duration_since(self.shown) < Duration::from_secs(2)
            }) {
                return FocusChange::Retry;
            }
        }
        if !allow_blur {
            return FocusChange::Keep;
        }
        if let Some(fg) = native {
            // Recheck even if egui emits no further blur while the IME or
            // a native child window is handling input.
            let end = self.shown + Duration::from_millis(180);
            if now < end {
                return FocusChange::Wait(end - now);
            }
            if fg.hold {
                return FocusChange::Wait(RETRY);
            }
        } else if !self.blur_deferred {
            return FocusChange::Keep;
        }
        self.blur_deferred = false;
        FocusChange::Dismiss
    }

    // A new summon or tray show advances the generation even when the
    // visible flag never changed. Focus may also change within one show.
    fn same_focus(&self, generation: u64, focused: bool) -> bool {
        self.visible && self.generation == generation && self.focused == focused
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

fn toggle(ctx: &Context, state: &Shared, routes: &Arc<Routes>, id: u32) {
    let item = routes.dispatch.get(&id);
    let (hide, generation) = {
        let Ok(s) = state.lock() else { return };
        (s.visible && s.focused, s.generation)
    };
    if hide && item.is_none() {
        dismiss_if(ctx, state, true, |s| {
            s.same_focus(generation, true) && current_routes(routes, id)
        });
        return;
    }
    let target = if hide { None } else { focus::capture() };
    {
        let Ok(mut s) = state.lock() else { return };
        if generation != s.generation || !current_routes(routes, id) {
            return;
        }
        if !hide {
            s.previous = target;
        }
        s.record(true, item.is_none(), Instant::now());
        s.pending = item.cloned();
    }
    super::remember_visibility(ctx, true);
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}
fn dismiss_if(ctx: &Context, state: &Shared, restore: bool, valid: impl FnOnce(&Session) -> bool) {
    let (target, generation) = {
        let Ok(mut s) = state.lock() else { return };
        // Validate and consume the decision in one critical section. A stale
        // event must leave the new target, pending action and preview intact.
        if !s.visible || !valid(&s) {
            return;
        }
        let target = s.previous.take();
        let now = Instant::now();
        s.record(false, false, now);
        if cfg!(target_os = "linux") && restore && target.is_some() {
            // The UI must still unmap if the window manager stops replying.
            s.retry = Some(now + RETRY);
        }
        (target, s.generation)
    };
    super::stop_preview(ctx);
    if restore && let Some(target) = target {
        #[cfg(target_os = "linux")]
        {
            // Query the WM before unmapping Silex, otherwise the active-window
            // check sees whichever window the WM picked after the unmap.
            ctx.request_repaint_after(RETRY);
            let state = Arc::downgrade(state);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let Some(state) = state.upgrade() else { return };
                focus::restore(target, || {
                    state.lock().is_ok_and(|s| {
                        s.generation == generation
                            && !s.visible
                            && s.retry.is_some_and(|deadline| Instant::now() < deadline)
                    })
                });
                finish_hide(&ctx, &state, generation);
            });
            return;
        }
        #[cfg(not(target_os = "linux"))]
        focus::restore(target);
    }
    finish_hide(ctx, state, generation);
}

fn claim_hide(state: &Shared, generation: u64) -> bool {
    let Ok(mut s) = state.lock() else {
        return false;
    };
    if s.visible || s.hide_sent || s.generation != generation {
        return false;
    }
    s.retry = None;
    s.hide_sent = true;
    true
}
fn finish_hide(ctx: &Context, state: &Shared, generation: u64) {
    if !claim_hide(state, generation) {
        return;
    }
    super::remember_visibility(ctx, false);
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    ctx.request_repaint();
}

fn pressed_once(down: &mut HashSet<u32>, id: u32, pressed: bool) -> bool {
    if pressed {
        down.insert(id)
    } else {
        down.remove(&id);
        false
    }
}

#[test]
fn held_chords_debounce_independently_and_pending_items_expire() {
    let mut down = HashSet::new();
    assert!(pressed_once(&mut down, 1, true));
    assert!(pressed_once(&mut down, 2, true));
    assert!(!pressed_once(&mut down, 1, true));
    assert!(!pressed_once(&mut down, 2, false));
    assert!(!pressed_once(&mut down, 1, true));
    assert!(pressed_once(&mut down, 2, true));
    let mut session = Session::new();
    session.pending = Some(("command:clipboard".into(), "Ctrl+Shift+V".into()));
    session.record(false, false, Instant::now());
    assert!(session.pending.is_none());
}

pub struct Shortcut {
    manager: GlobalHotKeyManager,
    key: HotKey,
    items: Vec<HotKey>,
    routes: Arc<Routes>,
    recorder: items::Recorder,
    state: Shared,
}
fn configured(config: &Path) -> Result<Option<HotKey>, String> {
    let spec = if let Some(value) = silex::settings::registry::hotkey(config) {
        value
    } else {
        match std::fs::read_to_string(config.join("hotkey.txt")) {
            Ok(s) if s.trim().is_empty() => return Ok(None),
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
    };
    parse(spec.trim()).map(Some)
}

fn parse(raw: &str) -> Result<HotKey, String> {
    raw.to_ascii_lowercase()
        .replace("opt+", "alt+")
        .parse::<HotKey>()
        .map_err(|e| e.to_string())
}

// Windows CLI names describe physical keys. The portable Command bit means
// Ctrl, while the portable Control bit means Win. Configured chords have
// already been translated by the settings registry and must bypass this.
fn cli_override(raw: &str, windows: bool) -> Result<Option<HotKey>, String> {
    if windows {
        return silex::settings::summon_input(raw, true)?
            .as_deref()
            .map(parse)
            .transpose();
    }
    if raw.trim().eq_ignore_ascii_case("auto") {
        Ok(None)
    } else {
        parse(raw).map(Some)
    }
}

/// Keep explicit preferences intact when another program owns a chord.
/// On macOS only a one-off CLI override attempts Command+Space while
/// Spotlight is active. Never change the system binding during startup.
fn candidates(
    os: &str,
    default: &str,
    requested: Option<HotKey>,
    cli: bool,
) -> Result<Vec<HotKey>, String> {
    let auto = parse(default)?;
    let alt = parse("Alt+Space")?;
    let cmd = parse("Super+Space")?;
    let ctrl = parse("Ctrl+Space")?;
    let first = match (os, requested) {
        ("macos", Some(key)) if key == cmd && !cli => auto,
        (_, Some(key)) => key,
        (_, None) => auto,
    };
    let mut keys = vec![first];
    let mut add = |key| {
        if !keys.contains(&key) {
            keys.push(key)
        }
    };
    match os {
        "windows" if requested != Some(alt) => {
            add(alt);
            add(ctrl);
        }
        "macos" if first != alt => {
            add(auto);
            add(alt);
        }
        _ => {}
    }
    Ok(keys)
}
impl Shortcut {
    pub fn register(
        ctx: &Context,
        app: &Launcher,
        override_spec: Option<&str>,
    ) -> Result<Self, String> {
        if app.demo {
            return Err("Shortcuts disabled in demo mode".into());
        }
        let config = &app.home.join("config");
        let cli = override_spec
            .map(|raw| cli_override(raw, cfg!(windows)))
            .transpose()?
            .flatten();
        let requested = match cli {
            Some(key) => Some(key),
            None => configured(config)?,
        };
        let keys = candidates(
            std::env::consts::OS,
            silex::settings::default_shortcut(),
            requested,
            cli.is_some(),
        )?;
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
            if let Ok(listener) = LISTENER.lock()
                && let Some(active) = listener.as_ref()
                && (e.state() != HotKeyState::Pressed || active.accepts(&active.routes, e.id()))
            {
                let _ = active.tx.send(Delivery::Key(e, active.routes.clone()));
            }
        }));
        let key = keys
            .into_iter()
            .find(|key| manager.register(*key).is_ok())
            .ok_or("No available launcher shortcut")?;
        let mut items = Vec::new();
        let saved = bindings::load(config).unwrap_or_default();
        let (routes, _) = Routes::default().reconcile(
            &mut items,
            key,
            &saved,
            |id| bindings::dispatch(app, id).is_some(),
            |binding| manager.register(binding).is_ok(),
            |binding| manager.unregister(binding).is_ok(),
        );
        let routes = Arc::new(routes);
        let state = Arc::new(Mutex::new(Session::new()));
        ctx.data_mut(|d| d.insert_temp(id(), Arc::downgrade(&state)));
        let weak = Arc::downgrade(&state);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        *LISTENER
            .lock()
            .map_err(|_| "Shortcut listener unavailable")? = Some(Listener {
            tx,
            active: key.id(),
            routes: routes.clone(),
        });
        std::thread::spawn(move || {
            let mut down = HashSet::new();
            for delivery in rx {
                let (event, snapshot) = match delivery {
                    Delivery::Key(event, snapshot) => (event, snapshot),
                    Delivery::Changed(routes, summon) => {
                        // An unregistered key may never deliver a release.
                        // Keep held state for transfers and the summon key.
                        retain_held(&mut down, &routes, summon);
                        continue;
                    }
                };
                let id = event.id();
                if event.state() != HotKeyState::Pressed {
                    down.remove(&id);
                    continue;
                }
                if !current_routes(&snapshot, id) {
                    continue;
                }
                if !pressed_once(&mut down, id, true) {
                    continue;
                }
                let Some(state) = weak.upgrade() else { break };
                toggle(&ctx, &state, &snapshot, id);
            }
        });
        Ok(Self {
            manager,
            key,
            items,
            routes,
            recorder: items::Recorder::new(saved),
            state,
        })
    }

    pub fn label(&self, id: &str) -> Option<&str> {
        self.routes.labels.get(id).map(String::as_str)
    }
    pub fn matches(&self, spec: &str) -> bool {
        parse(spec).is_ok_and(|key| key == self.key)
    }

    /// Resolve at dispatch time. A removal, hide or reassignment disables the old target.
    pub fn take_item(&self, app: &Launcher) -> Option<Row> {
        let (id, chord) = self.state.lock().ok()?.pending.take()?;
        if app.demo
            || self.label(&id) != Some(chord.as_str())
            || bindings::load(&app.home.join("config")).ok()?.get(&id) != Some(&chord)
        {
            return None;
        }
        bindings::dispatch(app, &id)
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub(crate) fn exempt_origin(&self) -> Option<(u64, u32)> {
        let s = self.state.lock().ok()?;
        if !s.visible || !s.focused || !s.summoned {
            return None;
        }
        #[cfg(target_os = "macos")]
        let pid = s.previous.as_ref()?.dialog_owner()?.0;
        #[cfg(windows)]
        let pid = s.previous.as_ref()?.active_pid()?;
        Some((s.generation, pid))
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn dialog_origin(&self) -> Option<silex::native::open_dialog::Origin> {
        let s = self.state.lock().ok()?;
        if !s.visible || !s.focused || !s.summoned {
            return None;
        }
        let (pid, bundle) = s.previous.as_ref()?.dialog_owner()?;
        Some(silex::native::open_dialog::Origin {
            pid,
            bundle,
            generation: s.generation,
        })
    }

    pub fn observe(&self, ctx: &Context, mode: &str, allow_blur: bool, storage_busy: bool) -> bool {
        let focused = ctx.input(|i| i.focused);
        let now = Instant::now();
        let reset;
        let change;
        let generation;
        {
            let Ok(mut s) = self.state.lock() else {
                return false;
            };
            if !s.visible {
                if let Some(deadline) = s.retry {
                    let generation = s.generation;
                    drop(s);
                    if now >= deadline {
                        finish_hide(ctx, &self.state, generation);
                    } else {
                        ctx.request_repaint_after(deadline - now);
                    }
                }
                return false;
            }
            generation = s.generation;
            reset = s.reset(mode);
            let protected = s.protected(mode, focused, storage_busy);
            let allow_blur = allow_blur && !protected;
            let native = if !focused && (allow_blur || s.retry.is_some()) {
                focus::foreground(s.previous.as_ref())
            } else {
                None
            };
            change = s.focus_change(now, focused, allow_blur, native);
            if protected {
                // Exempt modes discard a blur instead of deferring it.
                s.blur_deferred = false;
            }
        }
        match change {
            FocusChange::Wait(delay) => ctx.request_repaint_after(delay),
            FocusChange::Retry => {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                ctx.request_repaint_after(RETRY);
            }
            FocusChange::Dismiss => {
                dismiss_if(ctx, &self.state, false, |s| s.same_focus(generation, false))
            }
            FocusChange::Keep => {}
        }
        reset
    }

    pub fn hide(&self, ctx: &Context) {
        dismiss_if(ctx, &self.state, true, |_| true)
    }
    pub fn hide_after_launch(&self, ctx: &Context) {
        dismiss_if(ctx, &self.state, false, |_| true)
    }
}
impl Drop for Shortcut {
    fn drop(&mut self) {
        if let Ok(mut listener) = LISTENER.lock() {
            *listener = None;
        }
        for item in self.items.drain(..) {
            let _ = self.manager.unregister(item);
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
        for (mode, secs) in [
            ("clipboard", 60),
            ("app-icon", 60),
            ("weather", 15),
            ("camera", 15),
            ("audio", 15),
            ("bluetooth", 15),
            ("tour", 86400),
        ] {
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
    fn speedtest_survives_extended_hiding_but_not_a_backwards_timestamp() {
        let now = Instant::now();
        let mut session = Session::new();
        session.record(false, false, now);
        session.record(true, true, now + Duration::from_secs(86_401));
        assert!(!session.reset("speedtest"));
        session.record(false, false, now + RETRY);
        session.record(true, true, now);
        assert!(session.reset("speedtest"));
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
    fn an_old_blur_cannot_close_a_new_show_or_a_refocused_panel() {
        let ctx = Context::default();
        let state = Arc::new(Mutex::new(Session::new()));
        let now = Instant::now();
        let mut s = state.lock().unwrap();
        s.record(true, true, now);
        s.focus_change(now, true, true, None);
        assert_eq!(s.focus_change(now, false, true, None), FocusChange::Dismiss);
        let blurred = s.generation;
        s.record(true, false, now);
        let shown = s.generation;
        s.pending = Some(("command:clipboard".into(), "Ctrl+Shift+V".into()));
        drop(s);
        dismiss_if(&ctx, &state, false, |s| s.same_focus(blurred, false));
        let mut s = state.lock().unwrap();
        assert!(s.same_focus(shown, false) && s.pending.is_some());
        s.focus_change(now, true, true, None);
        drop(s);
        dismiss_if(&ctx, &state, false, |s| s.same_focus(shown, false));
        let s = state.lock().unwrap();
        assert!(s.same_focus(shown, true) && s.pending.is_some());
    }

    #[test]
    fn stale_toggle_or_replaced_route_does_not_hide_a_focused_launcher() {
        let ctx = Context::default();
        let state = Arc::new(Mutex::new(Session::new()));
        let now = Instant::now();
        let mut s = state.lock().unwrap();
        s.record(true, true, now);
        s.focus_change(now, true, true, None);
        let old = s.generation;
        s.record(true, true, now);
        let new = s.generation;
        drop(s);
        dismiss_if(&ctx, &state, true, |s| s.same_focus(old, true));
        assert!(state.lock().unwrap().same_focus(new, true));
        // This fresh allocation cannot be the published listener snapshot.
        toggle(&ctx, &state, &Arc::new(Routes::default()), 42);
        assert!(state.lock().unwrap().same_focus(new, true));
    }

    #[test]
    fn focus_loss_revokes_foreground_identity_until_another_summon() {
        let mut session = Session::new();
        let now = Instant::now();
        session.record(true, true, now);
        let first = session.generation;
        session.focus_change(now, true, false, None);
        assert!(session.summoned);
        session.focus_change(now, false, false, None);
        session.focus_change(now, true, false, None);
        assert!(!session.summoned);
        session.record(true, false, now);
        assert!(!session.summoned);
        session.record(true, true, now);
        assert!(session.summoned);
        assert_ne!(session.generation, first);
        session.record(false, false, now);
        assert!(!session.summoned);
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
            Some(
                (if cfg!(windows) {
                    "Super+Shift+K"
                } else {
                    "Ctrl+Shift+K"
                })
                .parse::<HotKey>()
                .unwrap()
            )
        );
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn rapid_summon_round_trip_rearms_the_key_even_without_a_release() {
        let first = parse("Alt+Space").unwrap().id();
        let other = parse("Ctrl+Space").unwrap().id();
        let item = parse("Ctrl+Shift+V").unwrap().id();
        let mut routes = Routes::default();
        routes
            .dispatch
            .insert(item, ("clipboard".into(), "Ctrl+Shift+V".into()));
        let mut routes = Arc::new(routes);
        let stale = routes.clone();
        let (tx, rx) = mpsc::channel();
        let mut listener = Listener {
            tx,
            active: first,
            routes: routes.clone(),
        };
        let mut down = HashSet::from([first, item]);
        listener.change_summon(other, &mut routes).unwrap();
        listener.change_summon(first, &mut routes).unwrap();
        assert!(!listener.accepts(&stale, first));
        assert!(listener.accepts(&routes, first));
        for expected in [other, first] {
            let Delivery::Changed(snapshot, summon) = rx.try_recv().unwrap() else {
                panic!("expected a route change");
            };
            assert_eq!(summon, expected);
            retain_held(&mut down, &snapshot, summon);
        }
        assert!(pressed_once(&mut down, first, true));
        assert!(!pressed_once(&mut down, first, true));
        assert!(!pressed_once(&mut down, item, true));
    }

    #[test]
    fn queued_presses_cannot_cross_transfers_or_removals() {
        let summon = parse("Alt+Space").unwrap().id();
        let item = parse("Ctrl+Shift+V").unwrap().id();
        let binding = |target: &str| {
            let mut routes = Routes::default();
            routes
                .dispatch
                .insert(item, (target.into(), "Ctrl+Shift+V".into()));
            Arc::new(routes)
        };
        let old = binding("command:clipboard");
        let (tx, _rx) = mpsc::channel();
        let mut listener = Listener {
            tx,
            active: summon,
            routes: old.clone(),
        };
        assert!(listener.accepts(&old, item));
        let transferred = binding("command:emoji");
        listener.routes = transferred.clone();
        assert!(!listener.accepts(&old, item));
        assert!(listener.accepts(&transferred, item));
        listener.routes = Arc::default();
        assert!(!listener.accepts(&transferred, item));
        assert!(!listener.accepts(&listener.routes, item));
        assert!(listener.accepts(&listener.routes, summon));
        let next = parse("Ctrl+Space").unwrap().id();
        assert!(!listener.accepts(&listener.routes, next));
        listener.active = next;
        assert!(!listener.accepts(&listener.routes, summon));
        assert!(listener.accepts(&listener.routes, next));
    }

    #[test]
    fn windows_cli_and_native_candidates_preserve_distinct_physical_keys() {
        let ctrl = parse("Ctrl+Space").unwrap();
        let win = parse("Super+Space").unwrap();
        let alt = parse("Alt+Space").unwrap();
        for raw in ["cmd+space", "Ctrl+Space", "command+space"] {
            assert_eq!(cli_override(raw, true).unwrap(), Some(ctrl));
        }
        for raw in ["win+space", "Super+Space", "meta+space"] {
            assert_eq!(cli_override(raw, true).unwrap(), Some(win));
        }
        for cli in [true, false] {
            assert_eq!(
                candidates("windows", "Alt+Space", Some(win), cli).unwrap(),
                [win, alt, ctrl]
            );
        }
        assert_eq!(
            cli_override("cmd+shift+k", true).unwrap(),
            Some(parse("Ctrl+Shift+K").unwrap())
        );
        assert_eq!(
            cli_override("cmd+shift+k", false).unwrap(),
            Some(parse("Super+Shift+K").unwrap())
        );
        assert_eq!(cli_override(" Auto ", true).unwrap(), None);
        for invalid in ["ctrl+cmd+space", "ctrl+c", "shift+space", "space"] {
            assert!(cli_override(invalid, true).is_err());
        }
    }

    #[test]
    fn startup_uses_platform_fallback_order_without_stealing_spotlight() {
        let cmd = parse("Cmd+Space").unwrap();
        let alt = parse("Opt+Space").unwrap();
        let ctrl = parse("Ctrl+Space").unwrap();
        let custom = parse("Shift+F5").unwrap();
        for (os, auto, want, cli, expected) in [
            ("windows", "Alt+Space", None, false, vec![alt, ctrl]),
            ("windows", "Alt+Space", Some(ctrl), false, vec![ctrl, alt]),
            ("windows", "Alt+Space", Some(alt), true, vec![alt]),
            (
                "windows",
                "Alt+Space",
                Some(custom),
                false,
                vec![custom, alt, ctrl],
            ),
            ("macos", "Alt+Space", None, false, vec![alt]),
            ("macos", "Alt+Space", Some(cmd), false, vec![alt]),
            ("macos", "Alt+Space", Some(cmd), true, vec![cmd, alt]),
            ("macos", "Super+Space", None, false, vec![cmd, alt]),
            (
                "macos",
                "Super+Space",
                Some(custom),
                false,
                vec![custom, cmd, alt],
            ),
            ("macos", "Super+Space", Some(alt), true, vec![alt]),
            ("linux", "Ctrl+Alt+Space", Some(custom), false, vec![custom]),
        ] {
            assert_eq!(candidates(os, auto, want, cli).unwrap(), expected);
        }
    }

    #[test]
    fn a_later_summon_invalidates_delayed_focus_and_hide() {
        let state = Arc::new(Mutex::new(Session::new()));
        let now = Instant::now();
        state.lock().unwrap().record(false, false, now);
        let before = state.lock().unwrap().generation;

        state.lock().unwrap().record(true, true, now);
        assert!(!claim_hide(&state, before));
        state.lock().unwrap().record(false, false, now);
        assert!(!claim_hide(&state, before));
        let now = state.lock().unwrap().generation;
        assert!(claim_hide(&state, now));
        assert!(!claim_hide(&state, now));
    }

    #[test]
    fn privacy_sheet_outliving_scan_does_not_trigger_retry_or_deferred_dismiss() {
        let mut s = Session::new();
        let now = Instant::now();
        s.record(true, true, now);
        assert!(s.protected("storage", false, true));
        assert_eq!(s.focus_change(now, false, false, None), FocusChange::Keep);
        assert!(s.retry.is_none());
        assert!(s.protected("storage", false, false));
        assert!(s.protected("storage", false, false));
        assert!(!s.protected("storage", true, false));
        assert_eq!(s.focus_change(now, true, true, None), FocusChange::Keep);
        assert!(!s.protected("storage", false, false));
        assert_eq!(s.focus_change(now, false, true, None), FocusChange::Dismiss);
        assert!(s.protected("storage", false, true));
        assert!(!s.protected("root", false, false));
        assert!(s.protected("tour", false, false));
        assert!(s.protected("camera", false, false));
    }

    #[test]
    fn deferred_blur_rechecks_without_a_second_event_and_cancels_on_refocus() {
        let mut s = Session::new();
        let now = Instant::now();
        s.record(true, true, now);
        assert_eq!(
            s.focus_change(now + RETRY, false, true, None),
            FocusChange::Keep
        );
        for regain in [true, false] {
            assert_eq!(s.focus_change(now, true, true, None), FocusChange::Keep);
            assert_eq!(s.focus_change(now, false, false, None), FocusChange::Keep);
            assert_eq!(s.focus_change(now, false, false, None), FocusChange::Keep);
            assert_eq!(
                s.focus_change(now, regain, true, None),
                if regain {
                    FocusChange::Keep
                } else {
                    FocusChange::Dismiss
                }
            );
            assert!(!s.blur_deferred);
        }
        s.focus_change(now, true, true, None);
        s.focus_change(now, false, false, None);
        s.record(false, false, now);
        s.record(true, true, now);
        assert!(!s.blur_deferred);
    }

    #[test]
    fn native_focus_retries_once_and_rechecks_deferred_blur() {
        let t = Instant::now();
        let prior = Some(focus::Foreground {
            retry: true,
            hold: false,
        });
        let other = Some(focus::Foreground {
            retry: false,
            hold: false,
        });
        let candidate = Some(focus::Foreground {
            retry: false,
            hold: true,
        });
        let mut s = Session::new();
        s.record(true, true, t);
        assert_eq!(
            s.focus_change(t, false, true, prior),
            FocusChange::Wait(RETRY)
        );
        assert_eq!(
            s.focus_change(t + RETRY, false, true, prior),
            FocusChange::Retry
        );
        assert_eq!(
            s.focus_change(t + RETRY, false, true, prior),
            FocusChange::Wait(Duration::from_millis(100))
        );
        let end = t + Duration::from_millis(180);
        assert_eq!(
            s.focus_change(end, false, true, candidate),
            FocusChange::Wait(RETRY)
        );
        assert_eq!(s.focus_change(end, true, true, None), FocusChange::Keep);
        assert_eq!(
            s.focus_change(end, false, true, other),
            FocusChange::Dismiss
        );
        s.record(true, true, t);
        assert_eq!(
            s.focus_change(t + RETRY, false, true, other),
            FocusChange::Wait(Duration::from_millis(100))
        );
        assert_eq!(s.focus_change(end, false, false, other), FocusChange::Keep);
        assert_eq!(
            s.focus_change(end, false, true, other),
            FocusChange::Dismiss
        );
        s.record(true, true, t);
        assert_eq!(
            s.focus_change(t + Duration::from_secs(2), false, true, prior),
            FocusChange::Dismiss
        );
    }
}
