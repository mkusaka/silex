//! Keep a background file scan independent of the live profile and command catalog.
use super::{Action, Item, Launcher, Path, Row, platform};
use std::sync::Arc;

pub struct Files {
    roots: Arc<[String]>,
    enabled: bool,
    rows: Vec<Row>,
    items: Vec<Item>,
}

impl Files {
    fn new(
        roots: Arc<[String]>,
        enabled: bool,
        entries: Vec<(String, String, bool)>,
        demo: bool,
    ) -> Self {
        let mut rows = Vec::with_capacity(entries.len());
        let mut items = Vec::with_capacity(entries.len());
        for (title, path, icon) in entries {
            let kind = if platform::packaged_app(&path)
                || path.ends_with(".app")
                || path.ends_with(".desktop")
                || Path::new(&path)
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("exe"))
            {
                "app"
            } else {
                "file"
            };

            if kind == "file" && !enabled {
                continue;
            }
            let key = format!("{kind}:{path}");
            let mut item = Item::new(&key, &title);
            item.icon = icon;
            items.push(item);
            rows.push(Row {
                title,
                kind,
                key,
                detail: path.clone(),
                action: Action::Open(path),
            });
        }
        #[cfg(target_os = "macos")]
        if !demo {
            platform::macos::enrich(&mut items);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = demo;
        Self {
            roots,
            enabled,
            rows,
            items,
        }
    }
}

impl Launcher {
    fn files_enabled(&self) -> bool {
        self.options.get("search.files").and_then(|v| v.as_bool()) != Some(false)
    }

    pub(super) fn populate_files(&mut self, roots: &[String]) {
        let config = self.home.join("config");
        let demo = self.demo;
        let apps = if demo {
            [
                "Notes",
                "Terminal",
                "System Settings",
                "Activity Monitor",
                "Calendar",
                "Calculator",
                "Clock",
                "Preview",
                "Safari",
                "Mail",
                "Music",
                "Messages",
                "Settings",
                "Maps",
            ]
            .into_iter()
            .map(|a| (a.into(), format!("{a}.app"), false))
            .collect()
        } else {
            platform::ranked_catalog(&config, roots)
        };
        let mut files = Files::new(self.catalog_roots.clone(), self.files_enabled(), apps, demo);

        self.rows.append(&mut files.rows);
        self.index.0.append(&mut files.items);
    }

    /// Demo profiles keep their synthetic catalog and never scan the host.
    pub fn scan_job(&self) -> Option<impl FnOnce() -> Files + Send + 'static + use<>> {
        if self.demo || self.awaiting_catalog {
            return None;
        }
        let roots = self.catalog_roots.clone();
        let config = self.home.join("config");
        let enabled = self.files_enabled();
        Some(move || {
            let entries = platform::ranked_catalog(&config, &roots);
            Files::new(roots, enabled, entries, false)
        })
    }

    /// Only replace the app/file prefix. Reject stale scans if the launcher
    /// was recreated or file visibility changed while the worker was busy.
    pub fn install_scan(&mut self, files: Files) -> bool {
        if self.index.0.len() != self.rows.len()
            || !Arc::ptr_eq(&self.catalog_roots, &files.roots)
            || self.files_enabled() != files.enabled
        {
            return false;
        }
        let count = self
            .rows
            .iter()
            .take_while(|r| matches!(r.kind, "app" | "file"))
            .count();
        self.rows.splice(..count, files.rows);
        self.index.0.splice(..count, files.items);
        true
    }

    pub fn running_app(&self, row: &Row) -> bool {
        row.kind == "app"
            && self
                .index
                .0
                .iter()
                .any(|item| item.running && item.id == row.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn synthetic(app: &Launcher) -> Files {
        Files::new(
            app.catalog_roots.clone(),
            true,
            vec![
                ("LocalDocument".into(), "example.txt".into(), false),
                ("LocalEditor".into(), "example.app".into(), true),
            ],
            true,
        )
    }
    #[test]
    fn new_scan_keeps_preferences_pins_and_commands_and_rejects_stale_results() {
        let mut app = Launcher::with_roots(Default::default(), true, &["fixture".into()]);
        assert!(app.scan_job().is_none());
        let mut update = synthetic(&app);
        update.items[1].running = true;
        let old = synthetic(&app);
        app.options.insert("accent".into(), "copper".into());
        app.profile.pin("command:settings", 0);
        assert!(app.install_scan(update));
        assert_eq!(app.options["accent"], "copper");
        assert_eq!(app.profile.pins()[0], "command:settings");
        assert_eq!(app.catalog_roots[0], "fixture");
        assert!(app.running_app(&app.rows[1]));
        assert!(app.rows.iter().any(|r| r.key == "command:settings"));
        assert!(
            app.search("LocalDocument", 10)
                .iter()
                .any(|r| r.key == "file:example.txt")
        );
        assert!(
            app.rows
                .iter()
                .zip(&app.index.0)
                .all(|(row, item)| row.key == item.id)
        );
        app.options.insert("search.files".into(), false.into());
        assert!(!app.install_scan(old));
        let other = Launcher::new(Default::default(), true);
        assert!(!app.install_scan(synthetic(&other)));
    }
}
