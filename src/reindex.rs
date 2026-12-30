//! Keep a background file scan independent of the live profile and command catalog.
mod demo;
mod watch;
use super::{Action, Item, Launcher, Path, Row, extensions, platform, plugin, scripts};
use std::sync::Arc;
pub use watch::CatalogWatch;

type Commands = Vec<(String, String, String)>;
pub struct Update {
    roots: Arc<[String]>,
    data: Data,
}
enum Data {
    Files(Files),
    Scripts {
        plugins: Commands,
        scripts: Vec<scripts::Script>,
        extensions: Commands,
    },
}
struct Files {
    enabled: bool,
    rows: Vec<Row>,
    items: Vec<Item>,
}

impl Files {
    fn new(enabled: bool, entries: Vec<platform::CatalogEntry>, demo: bool) -> Self {
        let mut rows = Vec::with_capacity(entries.len());
        let mut items = Vec::with_capacity(entries.len());
        for platform::CatalogEntry {
            title,
            path,
            icon,
            fields,
        } in entries
        {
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
            if let Some(fields) = fields {
                use crate::search::Field;
                item.alternatives.extend(
                    fields
                        .generic
                        .split('|')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(Field::new),
                );
                item.keywords
                    .extend(fields.keywords.split_whitespace().map(Field::new));
            }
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
            .map(|a| platform::CatalogEntry::new(a, format!("{a}.app"), false))
            .collect()
        } else {
            platform::ranked_catalog(&config, roots)
        };
        let mut files = Files::new(self.files_enabled(), apps, demo);

        self.rows.append(&mut files.rows);
        self.index.0.append(&mut files.items);
    }

    pub(super) fn add_scripts(&mut self, plugins: Commands, scripts: Vec<scripts::Script>) {
        for (id, title, keyword) in plugins {
            self.add("plugin", &title, &id, Action::Plugin(id.clone()), &keyword);
        }
        for script in scripts {
            let script = Arc::new(script);
            self.add(
                "script",
                &script.title,
                &script.file,
                Action::Script(script.clone()),
                script.aliases.trim(),
            );
        }
    }

    pub(super) fn add_extensions(&mut self, extensions: Commands) {
        for (id, title, keyword) in extensions {
            self.add(
                "extension",
                &title,
                &id,
                Action::Plugin(id.clone()),
                &keyword,
            );
        }
    }

    /// Demo profiles never start a worker or read the host.
    pub fn scan_job(
        &self,
        reload_scripts: bool,
    ) -> Option<impl FnOnce() -> Update + Send + 'static + use<>> {
        if self.demo || self.awaiting_catalog {
            return None;
        }
        let roots = self.catalog_roots.clone();
        let home = self.home.clone();
        let enabled = self.files_enabled();
        Some(move || {
            let config = home.join("config");
            let data = if reload_scripts {
                Data::Scripts {
                    plugins: plugin::installed(&home),
                    scripts: scripts::catalog(&home),
                    extensions: extensions::installed(&config),
                }
            } else {
                let entries = platform::ranked_catalog(&config, &roots);
                Data::Files(Files::new(enabled, entries, false))
            };
            Update { roots, data }
        })
    }

    // Preserve result order and keep the search index aligned. The regular
    // add path rechecks disabled extensions against current preferences.
    fn replace_section(
        &mut self,
        kinds: &[&str],
        before: impl Fn(&Row) -> bool,
        append: impl FnOnce(&mut Self),
    ) {
        let at = self
            .rows
            .iter()
            .position(|r| kinds.contains(&r.kind) || before(r))
            .unwrap_or(self.rows.len());
        let count = self.rows[at..]
            .iter()
            .take_while(|r| kinds.contains(&r.kind))
            .count();
        self.rows.drain(at..at + count);
        self.index.0.drain(at..at + count);
        let previous = self.rows.len();
        append(self);
        let added = self.rows.len() - previous;
        self.rows[at..].rotate_right(added);
        self.index.0[at..].rotate_right(added);
    }

    /// Only swap entries requested by the worker. A recreated launcher
    /// has a distinct root allocation, even for the same root paths.
    pub fn install_scan(&mut self, update: Update) -> bool {
        if self.index.0.len() != self.rows.len() || !Arc::ptr_eq(&self.catalog_roots, &update.roots)
        {
            return false;
        }
        let files = match update.data {
            Data::Files(files) => files,
            Data::Scripts {
                plugins,
                scripts,
                extensions,
            } => {
                self.replace_section(
                    &["plugin", "script"],
                    |r| r.key == "command:confetti",
                    |app| app.add_scripts(plugins, scripts),
                );
                self.replace_section(
                    &["extension"],
                    |r| matches!(r.kind, "snippet" | "quicklink"),
                    |app| app.add_extensions(extensions),
                );
                return true;
            }
        };
        if self.files_enabled() != files.enabled {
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
    #[test]
    fn desktop_metadata_matches_without_changing_the_activation_path() {
        let mut entry = platform::CatalogEntry::new("Fixture", "fixture.desktop", true);
        entry.fields = Some(Box::new(platform::DesktopFields {
            generic: "Image Editor|Illustrator".into(),
            keywords: "vector paint".into(),
        }));
        let files = Files::new(false, vec![entry], true);
        let index = crate::search::Index(files.items);
        for query in ["illustrator", "editor", "vector", "paint"] {
            assert_eq!(index.search(query, &Default::default(), 0, 5), [0]);
        }
        assert!(matches!(&files.rows[0].action,Action::Open(target) if target=="fixture.desktop"));
    }

    fn synthetic(app: &Launcher) -> Update {
        Update {
            roots: app.catalog_roots.clone(),
            data: Data::Files(Files::new(
                true,
                vec![
                    platform::CatalogEntry::new("LocalDocument", "LocalDocument.txt", false),
                    platform::CatalogEntry::new("LocalEditor", "example.app", true),
                ],
                true,
            )),
        }
    }
    #[test]
    fn new_scan_keeps_preferences_pins_and_commands_and_rejects_stale_results() {
        let mut app = Launcher::with_roots(Default::default(), true, &["fixture".into()]);
        assert!(app.scan_job(false).is_none());
        assert!(app.scan_job(true).is_none());
        let mut update = synthetic(&app);
        let Data::Files(files) = &mut update.data else {
            panic!()
        };
        files.items[1].running = true;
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
                .any(|r| r.key == "file:LocalDocument.txt")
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
    #[test]
    fn script_reload_swaps_only_requested_sections_and_does_not_execute() {
        let home =
            std::env::temp_dir().join(format!("silex-refresh-{}", getrandom::u64().unwrap()));
        let folder = home.join("config/scripts");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("fixture.py"),
            "# @raycast.title Synthetic Fixture\nraise RuntimeError('must never execute')\n",
        )
        .unwrap();
        let mut app = Launcher::new(home.clone(), true);
        let before = app.rows.len();
        let scripts = scripts::catalog(&home);
        assert_eq!(scripts.len(), 1);
        let build = |scripts, plugins, extensions| Data::Scripts {
            scripts,
            plugins,
            extensions,
        };
        let first = Update {
            roots: app.catalog_roots.clone(),
            data: build(
                scripts,
                vec![(
                    "ext:fixture/plugin".into(),
                    "Example plugin".into(),
                    "plugin".into(),
                )],
                vec![(
                    "ext:fixture/pack".into(),
                    "Example pack".into(),
                    "pack".into(),
                )],
            ),
        };
        assert!(app.install_scan(first));
        assert_eq!(app.rows.len(), before + 3);
        assert!(app.rows.iter().any(|r| r.key == "script:fixture.py"));
        let empty = Update {
            roots: app.catalog_roots.clone(),
            data: build(vec![], vec![], vec![]),
        };
        assert!(app.install_scan(empty));
        assert_eq!(app.rows.len(), before);
        assert_eq!(app.rows.len(), app.index.0.len());
        assert!(
            app.rows
                .iter()
                .zip(&app.index.0)
                .all(|(r, i)| r.key == i.id)
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}
