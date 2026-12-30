//! Keep monitor samples and the storage trail across visits, never open
//! menus or previous approvals. A link supplies a filter, not a scan target.
use super::Inspector;

impl Inspector {
    fn reset_overlays(&mut self) {
        self.back = false;
        self.processes = false;
        self.actions = false;
        self.monitor_menu = Default::default();
        self.monitor_notice = None;
    }

    pub(crate) fn retain_for_mode(&mut self, mode: &str) {
        if mode != "monitor" {
            self.reset_overlays();
        }
        if mode != "storage" {
            self.navigation_filter = None;
            if std::mem::take(&mut self.storage_visible) {
                self.preview.reset_filter(String::new());
                self.browser = Default::default();
                self.storage_filter.clear();
                self.path.clone_from(&self.scanned);
                self.cleanup.leave();
            }
        }
    }

    pub(crate) fn navigation(&mut self, mode: &str, query: String) {
        self.reset_overlays();
        self.navigation_filter = (mode == "storage").then_some(query);
    }

    pub(super) fn enter_storage(&mut self) {
        self.storage_visible = true;
        if self.cleanup.moving() {
            return;
        }
        let Some(filter) = self.navigation_filter.take() else {
            return;
        };
        self.browser = Default::default();
        self.cleanup.leave();
        if self.demo {
            self.preview.reset_filter(filter);
        } else {
            self.path.clone_from(&self.scanned);
            self.storage_filter = filter;
            self.browser.reveal = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn monitor_handoff_keeps_history_without_reopening_actions_or_redispatching() {
        let ctx = egui::Context::default();
        let mut pane = Inspector::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, "monitor", true, ""));
        });
        let count = pane.history.len();
        assert!(count > 0);
        pane.actions = true;
        pane.processes = true;
        pane.monitor_notice = Some(("old", std::time::Instant::now()));
        pane.retain_for_mode("processes");
        assert!(!pane.actions && !pane.processes && pane.monitor_notice.is_none());
        assert_eq!(pane.history.len(), count);
        pane.actions = true;
        pane.navigation("monitor", String::new());
        assert!(!pane.actions && pane.monitor.pending.is_none());
    }

    #[test]
    fn live_navigation_is_a_filter_even_before_a_report_exists() {
        let ctx = egui::Context::default();
        let mut pane = Inspector {
            path: "unsent".into(),
            ..Default::default()
        };
        pane.browser.actions.toggle();
        pane.navigation("storage", "jpeg".into());
        for _ in 0..2 {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, "storage", false, ""));
            });
            assert_eq!(pane.storage_filter, "jpeg");
            assert!(pane.path.is_empty() && pane.scanned.is_empty());
            assert!(pane.storage.pending.is_none() && !pane.browser.actions.open);
        }
        pane.retain_for_mode("root");
        assert!(pane.storage_filter.is_empty());
        pane.navigation("storage", "cancelled".into());
        pane.retain_for_mode("monitor");
        assert!(pane.navigation_filter.is_none());
    }
}
