//! Two isolated application catalogs for launcher demonstrations and comparisons.
//! These use short logical app IDs so scripts cannot mistake them for host paths.
use super::{Files, Launcher};
use crate::search::Field;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum Catalog {
    Synthetic,
    Linux,
    Mac,
    Windows,
}

impl Catalog {
    fn host(synthetic: bool) -> Self {
        if synthetic {
            Self::Synthetic
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Linux
        }
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Synthetic => &[
                "Notes",
                "Terminal",
                "System Settings",
                "Activity Monitor",
                "Calendar",
                "Calculator",
                "Clock",
                "Preview",
            ],
            Self::Windows => &[
                "OpenCode",
                "Microsoft Edge",
                "Settings",
                "Windows PowerShell",
                "Windows Terminal",
                "Task Manager",
                "Notepad",
                "File Explorer",
                "Calculator",
                "Slack",
                "Microsoft Store",
                "Clock",
            ],
            Self::Linux | Self::Mac => &[
                "OpenCode",
                "Safari",
                "System Settings",
                "Ghostty",
                "Terminal",
                "Activity Monitor",
                "Notes",
                "Calendar",
                "Calculator",
                "Slack",
                "App Store",
                "Clock",
            ],
        }
    }

    fn pins(self) -> [&'static str; 2] {
        match self {
            Self::Synthetic => ["Notes", "Terminal"],
            Self::Windows => ["Microsoft Edge", "Windows Terminal"],
            Self::Linux | Self::Mac => ["Safari", "Ghostty"],
        }
    }

    fn metadata(self, name: &str) -> (&'static str, &'static str) {
        if self == Self::Windows {
            let aliases = match name {
                "Microsoft Edge" => "Edge|Browser",
                "Windows PowerShell" => "PowerShell|Shell",
                "Settings" => "System Settings|Preferences",
                "Windows Terminal" => "Terminal|Console",
                "Task Manager" => "Activity Monitor|Processes",
                "Notepad" => "Notes",
                "File Explorer" => "Explorer|Files",
                "Calculator" => "Calc",
                "Microsoft Store" => "Store",
                "Clock" => "Alarms|Timers",
                _ => "",
            };
            if !aliases.is_empty() {
                return (aliases, "");
            }
        }
        match name {
            "System Settings" => ("System Preferences|Preferences|Settings", "preferences"),
            "Notes" if self == Self::Synthetic => ("", "memo write"),
            "OpenCode" => ("", "editor ai code"),
            "Safari" => ("", "browser web"),
            "Ghostty" => ("", "terminal shell"),
            "Terminal" => ("", "shell console"),
            "Activity Monitor" => ("", "cpu memory"),
            "Calendar" => ("", "schedule events"),
            "Calculator" => ("", "math numbers"),
            "Slack" => ("", "chat team"),
            "Clock" => ("", "timer alarm"),
            "Preview" => ("", "pdf images"),
            _ => ("", ""),
        }
    }

    fn build(self, home: PathBuf) -> Launcher {
        let mut app = Launcher::new(home, true);
        let names = self
            .names()
            .iter()
            .copied()
            .chain((self == Self::Mac).then_some("Finder"));
        let entries = names
            .map(|name| crate::platform::CatalogEntry::new(name, format!("{name}.app"), true))
            .collect();
        let mut files = Files::new(true, entries, true);
        for (row, item) in files.rows.iter().zip(&mut files.items) {
            let (aliases, keywords) = self.metadata(&row.title);
            item.alternatives = aliases.split_terminator('|').map(Field::new).collect();
            item.keywords = keywords.split_whitespace().map(Field::new).collect();
            item.running = self == Self::Synthetic
                && matches!(row.title.as_str(), "Notes" | "Terminal")
                || matches!(
                    row.title.as_str(),
                    "OpenCode"
                        | "Safari"
                        | "Ghostty"
                        | "Slack"
                        | "Finder"
                        | "Microsoft Edge"
                        | "Windows PowerShell"
                );
        }
        // Keep the rest of the in-memory command and quicklink fixture intact.
        let count = app.rows.iter().take_while(|row| row.kind == "app").count();
        app.rows.splice(..count, files.rows);
        app.index.0.splice(..count, files.items);
        // Both reference demo variants include these in-memory targets.
        // They are independent of the user's script directory and snippet store.
        app.add_scripts(Vec::new(), crate::scripts::demo());
        for (keyword, title, template) in crate::productivity::starter_snippets() {
            app.add(
                "snippet",
                &title,
                &keyword,
                crate::Action::Copy(template),
                &keyword,
            );
        }
        app.profile = Default::default();
        for (index, name) in self.pins().iter().enumerate() {
            app.profile.pin(&format!("app:{name}.app"), index);
        }
        if self == Self::Synthetic {
            app.options.insert("_synthetic_catalog".into(), true.into());
        } else {
            let alias = if self == Self::Windows { "wt" } else { "gt" };
            let terminal = format!("app:{}.app", self.pins()[1]);
            app.options
                .insert("_demo_terminal_key".into(), terminal.clone().into());
            for (id, key) in [
                (terminal.as_str(), alias),
                ("command:clipboard", "cb"),
                ("quicklink:gh", "repo"),
                ("snippet:;sig", "bye"),
                ("script:local-ip.js", "myip"),
            ] {
                app.profile.set_alias(id, key).expect("valid demo alias");
            }
        }
        app
    }
}

impl Launcher {
    /// Never load a real application list or saved profile for a demo.
    pub fn demo_catalog(home: PathBuf, synthetic: bool) -> Self {
        Catalog::host(synthetic).build(home)
    }

    pub fn demo_terminal_key(&self) -> &str {
        self.options
            .get("_demo_terminal_key")
            .and_then(|value| value.as_str())
            .unwrap_or("app:Terminal.app")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_targets_are_shared_but_only_platform_demos_seed_aliases() {
        for synthetic in [false, true] {
            let app = Launcher::demo_catalog(Default::default(), synthetic);
            assert_eq!(
                app.rows.iter().filter(|row| row.kind == "script").count(),
                4
            );
            assert_eq!(
                app.rows.iter().filter(|row| row.kind == "snippet").count(),
                6
            );
            for (alias, key, title) in [
                ("bye", "snippet:;sig", "Email Sign-off"),
                ("myip", "script:local-ip.js", "Copy Local IP"),
            ] {
                let row = app.rows.iter().find(|r| r.key == key).unwrap();
                assert_eq!(row.title, title);
                assert_eq!(app.profile.aliases().contains_key(key), !synthetic);
                if !synthetic {
                    assert_eq!(app.search(alias, 1)[0].key, key);
                }
                match &row.action {
                    crate::Action::Script(script) => assert_eq!(script.aliases, "ip address"),
                    crate::Action::Copy(body) => {
                        assert_eq!(body, "Thanks so much,\n\nBest regards")
                    }
                    _ => panic!("wrong demo action for {key}"),
                }
            }
        }
    }

    #[test]
    fn demo_catalogs_use_platform_titles_and_distinct_pins_without_host_paths() {
        for (catalog, count, first, second) in [
            (Catalog::Synthetic, 8, "Notes", "Terminal"),
            (Catalog::Linux, 12, "Safari", "Ghostty"),
            (Catalog::Mac, 13, "Safari", "Ghostty"),
            (Catalog::Windows, 12, "Microsoft Edge", "Windows Terminal"),
        ] {
            let app = catalog.build(Default::default());
            assert!(app.demo);
            let rows = app.search("", 2);
            assert_eq!(
                rows.iter()
                    .map(|row| row.title.as_str())
                    .collect::<Vec<_>>(),
                [first, second]
            );
            assert_eq!(app.rows.len(), app.index.0.len());
            assert_eq!(app.rows.iter().filter(|r| r.kind == "app").count(), count);
            for (row, item) in app.rows.iter().zip(&app.index.0) {
                assert_eq!(row.key, item.id);
                if row.kind == "app" {
                    assert!(!row.detail.contains(['/', '\\']));
                }
            }
            assert_eq!(
                app.rows.iter().any(|row| row.title == "Finder"),
                catalog == Catalog::Mac
            );
            assert_eq!(app.demo_terminal_key(), rows[1].key);
            if catalog == Catalog::Synthetic {
                assert!(app.profile.aliases().is_empty());
                assert_eq!(app.demo_terminal_key(), "app:Terminal.app");
            } else {
                let alias = if catalog == Catalog::Windows {
                    "wt"
                } else {
                    "gt"
                };
                assert_eq!(app.search(alias, 1)[0].title, second);
                assert_eq!(app.search("cb", 1)[0].key, "command:clipboard");
            }
        }
    }
}
