//! A background scan returns the app/file prefix only. A pending edit or
//! confirmation keeps its exact selection until the user leaves the overlay.
use super::{Panel, egui};
use silex::native::application::Operation;
use std::sync::mpsc::{self, TryRecvError};

#[derive(Debug, PartialEq)]
enum Intent {
    Review(Operation),
    Price,
    Catalog,
    Ignore,
}

fn intent(hide: bool, price: bool, running: bool) -> Intent {
    if !hide && price {
        Intent::Price
    } else if running {
        Intent::Review(if hide {
            Operation::Hide
        } else {
            Operation::Restart
        })
    } else if hide {
        Intent::Ignore
    } else {
        Intent::Catalog
    }
}

impl Panel {
    pub(super) fn root_reload_key(&mut self, ctx: &egui::Context, hide: bool) {
        if self.inspection.is_some()
            || self.quicklink_stage.is_some()
            || self.root_plugins.focused()
        {
            return;
        }
        let running = !self.widget_focused()
            && self
                .rows
                .get(self.selected)
                .is_some_and(|row| self.app.running_app(row));
        match intent(hide, self.price_focused(), running) {
            Intent::Review(op) => self.review_app_action(op),
            Intent::Price => self.price_action(true),
            Intent::Catalog => self.reindex(ctx, false),
            Intent::Ignore => (),
        }
    }

    pub(super) fn reindex(&mut self, ctx: &egui::Context, scripts: bool) {
        if self.rescan.is_some() {
            return;
        }
        let Some(scan) = self.app.scan_job(scripts) else {
            self.refresh_results_after_scan();
            return;
        };
        let ctx = ctx.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = sender.send(scan());
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.rescan = Some(receiver);
            self.notice = if scripts {
                "Reloading scripts…"
            } else {
                "Reindexing apps and files…"
            }
            .into();
        } else {
            self.notice = "Could not start scan".into();
        }
    }

    fn refresh_results_after_scan(&mut self) {
        let selected = self.rows.get(self.selected).map(|row| row.key.clone());
        self.refresh();
        if let Some(key) = selected
            && !key.is_empty()
            && let Some(index) = self.rows.iter().position(|r| r.key == key)
        {
            self.selected = index;
        }
        self.notice = "Catalog rebuilt".into();
    }

    pub(super) fn poll_rescan(&mut self) {
        let Some(receiver) = &self.rescan else { return };
        if !matches!(self.app.mode.as_str(), "root" | "file" | "app")
            || self.actions
            || self.inspection.is_some()
            || self.native.busy()
            || self.layout.is_some()
            || self.layout_job.is_some()
            || self.open_with.is_some()
            || self.arguments.is_some()
            || self.quicklink_stage.is_some()
            || self.script.is_some()
        {
            return;
        }
        let result = receiver.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.rescan = None;
        match result {
            Ok(files) => {
                if self.app.install_scan(files) {
                    self.refresh_results_after_scan();
                } else {
                    self.notice = "Catalog changed during scan. Reindex again.".into();
                }
            }
            Err(_) => self.notice = "Scan interrupted".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_running_apps_require_review_before_any_native_operation() {
        assert_eq!(
            intent(false, false, true),
            Intent::Review(Operation::Restart)
        );
        assert_eq!(intent(true, false, true), Intent::Review(Operation::Hide));
        assert_eq!(intent(true, false, false), Intent::Ignore);
        assert_eq!(intent(false, true, true), Intent::Price);
        assert_eq!(intent(false, false, false), Intent::Catalog);
    }
    #[test]
    fn demo_reindex_preserves_query_catalog_and_profile_without_starting_a_worker() {
        let mut panel = Panel::new(silex::Launcher::with_roots(
            Default::default(),
            true,
            &["fixture".into()],
        ));
        panel.query = "notes".into();
        panel.app.profile.pin("command:settings", 0);
        panel.app.options.insert("accent".into(), "teal".into());
        panel.refresh();
        let before = panel.rows[0].key.clone();
        panel.root_reload_key(&egui::Context::default(), false);
        assert!(panel.rescan.is_none());
        assert_eq!(panel.query, "notes");
        assert_eq!(panel.rows[panel.selected].key, before);
        assert_eq!(panel.app.profile.pins()[0], "command:settings");
        assert_eq!(panel.app.options["accent"], "teal");
    }
}
