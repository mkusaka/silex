//! The OS owns chords, while the current snapshot owns their actions. A
//! transfer changes only the snapshot, so the same key is never grabbed twice.
use super::{HotKey, Launcher, Shortcut, bindings, parse};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(super) struct Routes {
    pub dispatch: HashMap<u32, (String, String)>,
    pub labels: HashMap<String, String>,
}

impl Routes {
    pub(super) fn reconcile(
        &self,
        held: &mut Vec<HotKey>,
        summon: HotKey,
        saved: &bindings::Bindings,
        eligible: impl Fn(&str) -> bool,
        mut register: impl FnMut(HotKey) -> bool,
        mut unregister: impl FnMut(HotKey) -> bool,
    ) -> (Self, usize) {
        let mut next = Self::default();
        // A failed release may have already detached the backend's local
        // handler. Only a routed key is known to be reusable. Retry cleanup
        // first, and never publish an unverified registration as active.
        let mut uncertain = Vec::new();
        held.retain(|key| {
            if self.dispatch.contains_key(&key.id()) {
                return true;
            }
            if !unregister(*key) {
                uncertain.push(*key);
            }
            false
        });
        let mut failures = uncertain.len();
        for (target, label) in saved {
            if !eligible(target) {
                continue;
            }
            let Ok(key) = parse(label) else {
                failures += 1;
                continue;
            };
            if uncertain.contains(&key) {
                continue;
            }
            if key == summon
                || next.dispatch.contains_key(&key.id())
                || (!held.contains(&key) && !register(key))
            {
                failures += 1;
                continue;
            }
            if !held.contains(&key) {
                held.push(key);
            }
            next.labels.insert(target.clone(), label.clone());
            next.dispatch
                .insert(key.id(), (target.clone(), label.clone()));
        }
        // Failed releases are retained for a retry, never routed or labeled.
        // This also covers cleanup left over from a summon-key change.
        held.retain(|key| {
            if next.dispatch.contains_key(&key.id()) {
                true
            } else if unregister(*key) {
                false
            } else {
                failures += 1;
                true
            }
        });
        held.extend(uncertain);
        (next, failures)
    }
}

// The desired map outlives a suspension. Changes committed by Backspace
// while recording replace it before any OS keys are requested again.
pub(super) struct Recorder {
    desired: bindings::Bindings,
    paused: bool,
}

impl Recorder {
    pub(super) fn new(desired: bindings::Bindings) -> Self {
        Self {
            desired,
            paused: false,
        }
    }

    fn edited(&mut self, saved: &bindings::Bindings) -> bool {
        self.desired.clone_from(saved);
        !self.paused
    }

    fn transition(&mut self, listening: bool, wait_release: bool) -> Option<bindings::Bindings> {
        if listening == self.paused || (!listening && wait_release) {
            return None;
        }
        self.paused = listening;
        Some(if listening {
            bindings::Bindings::new()
        } else {
            self.desired.clone()
        })
    }
}

impl Shortcut {
    pub(crate) fn active_id(&self) -> u32 {
        self.key.id()
    }

    pub(crate) fn sync_items(
        &mut self,
        app: &Launcher,
        saved: &bindings::Bindings,
    ) -> Result<(), String> {
        if app.demo {
            return Err("Demo shortcuts stay in memory".into());
        }
        if self.recorder.edited(saved) {
            self.reconcile_items(app, saved)
        } else {
            Ok(())
        }
    }

    pub(crate) fn record_items(
        &mut self,
        app: &Launcher,
        listening: bool,
        wait_release: bool,
    ) -> Result<(), String> {
        if let Some(target) = self.recorder.transition(listening, wait_release) {
            self.reconcile_items(app, &target)?;
        }
        Ok(())
    }

    fn reconcile_items(
        &mut self,
        app: &Launcher,
        saved: &bindings::Bindings,
    ) -> Result<(), String> {
        // Invalidate queued presses before calling the OS. Never hold the
        // listener mutex across registration or native focus capture.
        let listener = |routes: Arc<Routes>, publish: bool| -> Result<(), String> {
            let mut guard = super::LISTENER
                .lock()
                .map_err(|_| "Shortcut listener unavailable")?;
            let listener = guard.as_mut().ok_or("Shortcut listener unavailable")?;
            listener.routes = routes;
            if publish {
                listener
                    .tx
                    .send(super::Delivery::Changed(listener.routes.clone()))
                    .map_err(|_| "Shortcut listener unavailable")?;
            }
            Ok(())
        };
        listener(Arc::default(), false)?;
        if let Ok(mut state) = self.state.lock() {
            state.pending = None;
        }
        let (routes, failures) = self.routes.reconcile(
            &mut self.items,
            self.key,
            saved,
            |id| bindings::dispatch(app, id).is_some(),
            |key| self.manager.register(key).is_ok(),
            |key| self.manager.unregister(key).is_ok(),
        );
        self.routes = Arc::new(routes);
        listener(self.routes.clone(), true)?;
        if failures == 0 {
            Ok(())
        } else {
            Err(format!(
                "Shortcut changes unavailable ({failures}). Check conflicts or restart."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspension_and_resume_call_the_os_once_and_wait_for_key_up() {
        let chord = parse("Ctrl+Shift+V").unwrap();
        let summon = parse("Alt+Space").unwrap();
        let saved = bindings::Bindings::from([("clipboard".into(), "Ctrl+Shift+V".into())]);
        let mut recorder = Recorder::new(saved.clone());
        let mut held = vec![chord];
        let mut added = Vec::new();
        let mut removed = Vec::new();
        for (recording, down, expected) in [
            (false, false, None),
            (true, false, Some(false)),
            (true, true, None),
            (true, false, None),
            (false, true, None),
            (false, true, None),
            (false, false, Some(true)),
            (false, false, None),
        ] {
            let request = recorder.transition(recording, down);
            assert_eq!(request.as_ref().map(|map| !map.is_empty()), expected);
            if let Some(request) = request {
                let (routes, failures) = Routes::default().reconcile(
                    &mut held,
                    summon,
                    &request,
                    |_| true,
                    |key| {
                        added.push(key);
                        true
                    },
                    |key| {
                        removed.push(key);
                        true
                    },
                );
                assert_eq!(failures, 0);
                assert_eq!(routes.dispatch.contains_key(&chord.id()), !recording);
            }
        }
        assert_eq!(added, [chord]);
        assert_eq!(removed, [chord]);
        assert_eq!(recorder.desired, saved);
    }

    #[test]
    fn recording_retains_failed_assignments_but_never_restores_a_removed_key() {
        let summon = parse("Alt+Space").unwrap();
        let saved = bindings::Bindings::from([("clipboard".into(), "Ctrl+Shift+V".into())]);
        let mut recorder = Recorder::new(saved.clone());
        let mut held = Vec::new();
        for available in [false, true] {
            assert!(recorder.transition(true, false).unwrap().is_empty());
            let request = recorder.transition(false, false).unwrap();
            let (routes, failures) = Routes::default().reconcile(
                &mut held,
                summon,
                &request,
                |_| true,
                |_| available,
                |_| panic!("no active bindings"),
            );
            assert_eq!(failures == 0, available);
            assert_eq!(routes.labels.contains_key("clipboard"), available);
            assert_eq!(recorder.desired, saved);
        }
        let pause = recorder.transition(true, false).unwrap();
        Routes::default().reconcile(
            &mut held,
            summon,
            &pause,
            |_| true,
            |_| panic!("unexpected registration"),
            |_| true,
        );
        assert!(!recorder.edited(&Default::default()));
        assert!(recorder.transition(false, false).unwrap().is_empty());
        assert!(held.is_empty());
    }

    #[test]
    fn unchanged_and_transferred_chords_are_not_grabbed_twice() {
        let chord = parse("Ctrl+Shift+V").unwrap();
        let summon = parse("Alt+Space").unwrap();
        let mut held = Vec::new();
        let mut additions = Vec::new();
        let mut removals = Vec::new();
        let mut previous = Routes::default();
        for target in ["clipboard", "clipboard", "emoji"] {
            let saved = bindings::Bindings::from([(target.into(), "Ctrl+Shift+V".into())]);
            let (routes, failures) = previous.reconcile(
                &mut held,
                summon,
                &saved,
                |_| true,
                |k| {
                    additions.push(k);
                    true
                },
                |k| {
                    removals.push(k);
                    true
                },
            );
            assert_eq!(failures, 0);
            assert_eq!(routes.dispatch[&chord.id()].0, target);
            assert_eq!(routes.labels.len(), 1);
            assert_eq!(routes.labels[target], "Ctrl+Shift+V");
            previous = routes;
        }
        assert_eq!(additions, [chord]);
        assert!(removals.is_empty());
        let (routes, failures) = previous.reconcile(
            &mut held,
            summon,
            &Default::default(),
            |_| true,
            |_| panic!("unexpected registration"),
            |k| {
                removals.push(k);
                true
            },
        );
        assert!(routes.dispatch.is_empty() && routes.labels.is_empty() && held.is_empty());
        assert_eq!(failures, 0);
        assert_eq!(removals, [chord]);
    }

    #[test]
    fn cleanup_entries_require_fresh_registration_before_reuse() {
        let stale = parse("Alt+K").unwrap();
        let summon = parse("Alt+Space").unwrap();
        let mut held = vec![stale];
        let desired = bindings::Bindings::from([("emoji".into(), "Alt+K".into())]);
        let (blocked, failures) = Routes::default().reconcile(
            &mut held,
            summon,
            &desired,
            |_| true,
            |_| panic!("cannot reuse a key pending cleanup"),
            |_| false,
        );
        assert_eq!(failures, 1);
        assert!(blocked.labels.is_empty() && blocked.dispatch.is_empty());
        assert_eq!(held, [stale]);
        let registered = std::cell::Cell::new(false);
        let (routes, failures) = blocked.reconcile(
            &mut held,
            summon,
            &desired,
            |_| true,
            |key| {
                assert_eq!(key, stale);
                registered.set(true);
                true
            },
            |key| {
                assert_eq!(key, stale);
                assert!(!registered.get());
                true
            },
        );
        assert!(registered.get());
        assert_eq!(failures, 0);
        assert_eq!(routes.labels["emoji"], "Alt+K");
    }

    #[test]
    fn failed_os_operations_and_hidden_targets_do_not_dispatch() {
        let stale = parse("Ctrl+Shift+V").unwrap();
        let summon = parse("Alt+Space").unwrap();
        let mut held = vec![stale];
        let saved = bindings::Bindings::from([
            ("hidden".into(), "Ctrl+Shift+V".into()),
            ("conflict".into(), "Alt+Space".into()),
            ("occupied".into(), "Alt+K".into()),
            ("free".into(), "F13".into()),
        ]);
        let (routes, failures) = Routes::default().reconcile(
            &mut held,
            summon,
            &saved,
            |id| id != "hidden",
            |key| {
                assert_ne!(key, summon);
                key == parse("F13").unwrap()
            },
            |_| false,
        );
        assert_eq!(failures, 3);
        assert_eq!(routes.dispatch.len(), 1);
        assert_eq!(routes.labels["free"], "F13");
        assert!(held.contains(&stale));
        let (routes, failures) = Routes::default().reconcile(
            &mut held,
            summon,
            &Default::default(),
            |_| true,
            |_| panic!("unexpected registration"),
            |_| true,
        );
        assert!(routes.dispatch.is_empty() && held.is_empty());
        assert_eq!(failures, 0);
    }
}
