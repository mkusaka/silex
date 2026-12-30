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
        held: &mut Vec<HotKey>,
        summon: HotKey,
        saved: &bindings::Bindings,
        eligible: impl Fn(&str) -> bool,
        mut register: impl FnMut(HotKey) -> bool,
        mut unregister: impl FnMut(HotKey) -> bool,
    ) -> (Self, usize) {
        let mut next = Self::default();
        let mut failures = 0;
        for (target, label) in saved {
            if !eligible(target) {
                continue;
            }
            let Ok(key) = parse(label) else {
                failures += 1;
                continue;
            };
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
        (next, failures)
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
        // Invalidate queued presses before calling the OS. Never hold the
        // listener mutex across registration or native focus capture.
        let listener = |routes: Arc<Routes>| -> Result<(), String> {
            let mut guard = super::LISTENER
                .lock()
                .map_err(|_| "Shortcut listener unavailable")?;
            let listener = guard.as_mut().ok_or("Shortcut listener unavailable")?;
            listener.routes = routes;
            Ok(())
        };
        listener(Arc::default())?;
        if let Ok(mut state) = self.state.lock() {
            state.pending = None;
        }
        let (routes, failures) = Routes::reconcile(
            &mut self.items,
            self.key,
            saved,
            |id| bindings::dispatch(app, id).is_some(),
            |key| self.manager.register(key).is_ok(),
            |key| self.manager.unregister(key).is_ok(),
        );
        self.routes = Arc::new(routes);
        listener(self.routes.clone())?;
        if failures == 0 {
            Ok(())
        } else {
            Err(format!(
                "Saved · {failures} shortcut changes unavailable. Check conflicts or restart."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_and_transferred_chords_are_not_grabbed_twice() {
        let chord = parse("Ctrl+Shift+V").unwrap();
        let summon = parse("Alt+Space").unwrap();
        let mut held = Vec::new();
        let mut additions = Vec::new();
        let mut removals = Vec::new();
        for target in ["clipboard", "clipboard", "emoji"] {
            let saved = bindings::Bindings::from([(target.into(), "Ctrl+Shift+V".into())]);
            let (routes, failures) = Routes::reconcile(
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
        }
        assert_eq!(additions, [chord]);
        assert!(removals.is_empty());
        let (routes, failures) = Routes::reconcile(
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
        let (routes, failures) = Routes::reconcile(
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
        let (routes, failures) = Routes::reconcile(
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
