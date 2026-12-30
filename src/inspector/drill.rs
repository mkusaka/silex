//! Read-only live scans keep bounded parent snapshots. Child selection is always
//! resolved from the displayed report, never from the editable path field.
use super::{Inspector, Job, Value, chart::Target, egui};
use std::path::{Component, Path};

const LEVEL_LIMIT: usize = 12;

pub(super) fn child_path(parent: &str, name: &str) -> Option<String> {
    if name.contains(char::REPLACEMENT_CHARACTER) || name.chars().any(char::is_control) {
        return None;
    }
    let path = Path::new(name);
    let mut parts = path.components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(basename)), None) if basename == path.as_os_str() => {
            Path::new(parent)
                .join(basename)
                .into_os_string()
                .into_string()
                .ok()
        }
        _ => None,
    }
}

impl Target {
    pub(super) fn path(self, root: &str, rows: &[Value]) -> Option<String> {
        let parent = rows.get(self.row)?;
        let path = child_path(root, parent["name"].as_str()?)?;
        if self.child.is_some() {
            return child_path(&path, self.item(rows)?["name"].as_str()?);
        }
        Some(path)
    }
}

pub(super) struct Parent {
    path: String,
    filter: String,
    cursor: usize,
    report: Value,
}

impl Inspector {
    pub(super) fn enter_directory(&mut self, ctx: &egui::Context, target: Target) {
        if self.demo || self.storage.pending.is_some() {
            return;
        }
        if self.parents.len() >= LEVEL_LIMIT {
            self.storage.error = Some("Open the directory as a new scan to go deeper.".into());
            return;
        }
        let Some(report) = self.storage.data.as_ref() else {
            return;
        };
        let Some(rows) = report["rows"].as_array() else {
            return;
        };
        if !target.item(rows).is_some_and(|v| v["folder"] == true) {
            return;
        }
        let Some(path) = target.path(&self.scanned, rows) else {
            self.storage.error = Some("Directory name cannot be represented.".into());
            return;
        };
        let Some(report) = self.storage.data.take() else {
            return;
        };
        self.parents.push(Parent {
            path: std::mem::replace(&mut self.scanned, path.clone()),
            filter: std::mem::take(&mut self.storage_filter),
            cursor: std::mem::take(&mut self.browser.cursor),
            report,
        });
        self.path = path.clone();
        self.scan_started = None;
        self.storage.launch(ctx, vec!["storage".into(), path]);
        ctx.request_repaint();
    }

    pub(super) fn restore_directory(&mut self) -> bool {
        let Some(parent) = self.parents.pop() else {
            return false;
        };
        self.path = parent.path.clone();
        self.scanned = parent.path;
        self.storage_filter = parent.filter;
        self.browser.cursor = parent.cursor;
        self.browser.reveal = true;
        self.storage = Job {
            data: Some(parent.report),
            ..Default::default()
        };
        self.scan_started = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_components_are_unambiguous() {
        for name in [
            "",
            "..",
            ".",
            "../new",
            "old/new",
            "new/",
            "bad\u{fffd}",
            "x\0y",
        ] {
            assert!(child_path("base", name).is_none());
        }
        assert_eq!(
            child_path("base", "日本語").unwrap(),
            Path::new("base").join("日本語").to_str().unwrap()
        );
    }
    #[test]
    fn drill_and_restore_a_live_snapshot() {
        use std::{
            fs,
            time::{Duration, Instant},
        };
        let base = std::env::temp_dir().join(format!("silex-drill-test-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        fs::create_dir(base.join("branch")).unwrap();
        fs::write(base.join("branch").join("leaf"), b"read only").unwrap();
        let path = base.to_str().unwrap().to_owned();
        let original = silex::system::snapshot(&["storage".into(), path.clone()]).unwrap();
        let mut panel = Inspector {
            scanned: path.clone(),
            path: "unsubmitted changes".into(),
            storage: Job {
                data: Some(original.clone()),
                ..Default::default()
            },
            storage_filter: "b".into(),
            ..Default::default()
        };
        panel.enter_directory(&egui::Context::default(), Target::top(0));
        let since = Instant::now();
        while !panel.storage.poll() {
            assert!(panel.storage.error.is_none() && since.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            panel.storage.data.as_ref().unwrap()["rows"][0]["name"],
            "leaf"
        );
        assert!(panel.storage_back());
        assert_eq!(panel.scanned, path);
        assert_eq!(panel.storage.data.as_ref(), Some(&original));
        assert_eq!(panel.storage_filter, "b");
        assert!(panel.storage_back());
        assert!(!panel.storage_back());
        assert_eq!(
            fs::read(base.join("branch").join("leaf")).unwrap(),
            b"read only"
        );
        fs::remove_dir_all(base).unwrap();
    }
}
