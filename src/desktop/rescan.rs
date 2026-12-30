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
        self.start_scan(ctx, scripts, false);
    }

    fn start_scan(&mut self, ctx: &egui::Context, scripts: bool, quiet: bool) {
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
            self.quiet_rescan = quiet;
            if quiet {
                return;
            }
            self.notice = if scripts {
                "Reloading scripts…"
            } else {
                "Reindexing apps and files…"
            }
            .into();
        } else if !quiet {
            self.notice = "Could not start scan".into();
        }
    }

    fn refresh_results_after_scan(&mut self) {
        let previous = self.selected;
        let selected = self.rows.get(previous).map(|row| row.key.clone());
        self.refresh();
        // On Root, row zero follows the new top hit. A deliberate selection
        // elsewhere follows its identity, or its old position after removal.
        if previous != 0 || self.app.mode != "root" {
            self.selected = selected
                .filter(|key| !key.is_empty())
                .and_then(|key| self.rows.iter().position(|row| row.key == key))
                .unwrap_or_else(|| previous.min(self.rows.len().saturating_sub(1)));
        }
        if !self.quiet_rescan {
            self.notice = "Catalog rebuilt".into();
        }
    }

    pub(super) fn poll_rescan(&mut self, ctx: &egui::Context) {
        if let Some(watch) = &mut self.catalog_watch {
            let ctx = ctx.clone();
            watch.sync(&self.app, move || ctx.request_repaint());
        } else if self.rescan.is_none() {
            return;
        }
        if !matches!(self.app.mode.as_str(), "root" | "file" | "app")
            || self.actions
            || self.alias_editor.is_some()
            || self.binding_open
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
        let Some(receiver) = &self.rescan else {
            if self
                .catalog_watch
                .as_ref()
                .is_some_and(|watch| watch.take_change())
            {
                self.start_scan(ctx, false, true);
            }
            return;
        };
        let result = receiver.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.rescan = None;
        match result {
            Ok(files) => {
                if self.app.install_scan(files) {
                    if let Some(watch) = &self.catalog_watch {
                        watch.update_parents(&self.app);
                    }
                    self.refresh_results_after_scan();
                } else if !self.quiet_rescan {
                    self.notice = "Catalog changed during scan. Reindex again.".into();
                }
            }
            Err(_) if !self.quiet_rescan => self.notice = "Scan interrupted".into(),
            Err(_) => {}
        }
        self.quiet_rescan = false;
        if self.catalog_watch.is_some() {
            ctx.request_repaint();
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
    fn refreshed_root_tracks_a_new_top_hit_and_clamps_removed_selections() {
        let mut panel = Panel::new(silex::Launcher::demo_catalog(Default::default(), true));
        panel.refresh();
        assert!(panel.rows.len() >= 3);
        assert!(panel.catalog_watch.is_none());
        panel.quiet_rescan = true;
        panel.notice = "Existing notice".into();
        let newest = panel.rows[0].key.clone();
        let moved = panel.rows[2].key.clone();
        assert!(!moved.is_empty());

        // Before refresh, the new winner had not been installed yet.
        panel.rows.remove(0);
        panel.selected = 0;
        panel.refresh_results_after_scan();
        assert_eq!(panel.selected, 0);
        assert_eq!(panel.rows[0].key, newest);
        assert_eq!(panel.notice, "Existing notice");

        // A lower result can move and change title without changing identity.
        panel.rows.remove(0);
        panel.rows[1].title = "Earlier title".into();
        panel.selected = 1;
        panel.refresh_results_after_scan();
        assert_eq!(panel.selected, 2);
        assert_eq!(panel.rows[panel.selected].key, moved);

        panel.rows[1].key = "removed".into();
        panel.selected = 1;
        panel.refresh_results_after_scan();
        assert_eq!(panel.selected, 1);

        panel.selected = panel.rows.len();
        panel.refresh_results_after_scan();
        assert_eq!(panel.selected, panel.rows.len() - 1);
    }

    #[test]
    fn scan_completion_waits_for_shortcut_recording_to_end() {
        let mut panel = Panel::new(silex::Launcher::demo_catalog(Default::default(), true));
        let (sender, receiver) = mpsc::sync_channel(1);
        panel.rescan = Some(receiver);
        drop(sender);
        panel.binding_open = true;
        panel.poll_rescan(&egui::Context::default());
        assert!(panel.rescan.is_some());
        panel.binding_open = false;
        panel.poll_rescan(&egui::Context::default());
        assert!(panel.rescan.is_none());
        assert_eq!(panel.notice, "Scan interrupted");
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
