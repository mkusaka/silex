//! Upstream ClipIds live for the process, outside the history TSV.
//! Keep only session-keyed fingerprints while the Clipboard view is closed.
use super::{Clip, Deck, Kind, Launcher};
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    path::PathBuf,
};

#[derive(Default)]
pub(super) struct Session {
    profile: PathBuf,
    demo: bool,
    keys: [RandomState; 2],
    order: Vec<[u64; 2]>,
}

fn enabled(app: &Launcher) -> bool {
    app.demo
        || app
            .options
            .get("clipboard.enabled")
            .and_then(|v| v.as_bool())
            != Some(false)
}

impl Session {
    pub(super) fn same_profile(&self, app: &Launcher) -> bool {
        self.profile == app.home && self.demo == app.demo
    }

    fn id(&self, clip: &Clip) -> [u64; 2] {
        // Match History::record's deduplication identity. Recopying or pinning a
        // clip may change its index, timestamp, source and formatting.
        let identity = clip.storage_identity();
        self.keys
            .each_ref()
            .map(|key| key.hash_one((clip.kind == Kind::Image, identity.as_ref())))
    }

    pub(super) fn restore(&mut self, app: &Launcher, items: &[Clip]) -> Vec<usize> {
        if self.order.is_empty()
            || !enabled(app)
            || app.home != self.profile
            || app.demo != self.demo
        {
            self.order.clear();
            return Vec::new();
        }
        let indices: HashMap<_, _> = items
            .iter()
            .enumerate()
            .map(|(i, c)| (self.id(c), i))
            .collect();
        self.order
            .drain(..)
            .filter_map(|id| indices.get(&id).copied())
            .collect()
    }
}

impl Deck {
    /// Release every history entry, preview, OCR task and search string on exit.
    pub(crate) fn leave(&mut self, app: &Launcher) {
        if self.demo.is_none() {
            if !self.session.order.is_empty()
                && (!enabled(app)
                    || self.session.profile != app.home
                    || app.demo != self.session.demo)
            {
                self.session = Session::default();
            }
            return;
        }
        self.awaiting_delivery();
        let mut session = std::mem::take(&mut self.session);
        if enabled(app) && self.demo == Some(app.demo) && session.profile == app.home {
            session.order = self
                .queue
                .iter()
                .map(|&i| session.id(&self.history.items[i]))
                .collect();
        } else {
            session.order.clear();
        }
        *self = Self {
            session,
            ..Default::default()
        };
    }

    pub(super) fn restore_stack(&mut self, app: &Launcher) {
        self.queue = self.session.restore(app, &self.history.items);
        self.session.profile.clone_from(&app.home);
        self.session.demo = app.demo;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_reconciles_reorders_deletions_and_profile_changes() {
        let mut app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.load(&app);
        deck.queue = vec![7, 1, 5];
        deck.leave(&app);
        deck.leave(&app);
        assert!(deck.history.items.is_empty() && deck.queue.is_empty());
        assert_eq!(deck.session.order.len(), 3);
        deck.load(&app);
        assert_eq!(deck.queue, [7, 1, 5]);
        deck.leave(&app);
        deck.history = super::super::samples(123);
        deck.history.items.swap(1, 2);
        deck.history.items[2].pinned = true;
        deck.history.items.remove(5);
        deck.restore_stack(&app);
        assert_eq!(deck.queue, [6, 2]);
        deck.demo = Some(true);
        deck.leave(&app);
        app.home = "other-profile".into();
        deck.load(&app);
        assert!(deck.queue.is_empty());
    }
    #[test]
    fn disable_discards_retained_identifiers() {
        let mut app = Launcher::new(Default::default(), true);
        let mut deck = Deck::default();
        deck.open_queue(&app);
        app.demo = false;
        deck.demo = Some(false);
        deck.session.demo = false;
        deck.leave(&app);
        assert!(!deck.session.order.is_empty());
        app.options.insert("clipboard.enabled".into(), false.into());
        deck.leave(&app);
        assert!(deck.session.order.is_empty());
    }
}
