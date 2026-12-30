//! Snapshot diagnostics only for installed, manually launched plugin sessions.
//! Free-form guest messages stay in the session. Saved diagnostics and imported
//! logs pass through the same allowlist before they can reach a terminal.
use std::{collections::VecDeque, fmt::Write, path::Path};

pub const USAGE: &str = "usage: silex ext logs <slug>";
pub(super) const LIMIT: usize = 128;

fn slug_ok(slug: &str) -> bool {
    slug.len() <= 64 && super::id(slug)
}

fn level(value: &str) -> Option<&'static str> {
    match value {
        "debug" | "DEBUG" => Some("DEBUG"),
        "info" | "INFO" => Some("INFO"),
        "warn" | "WARN" => Some("WARN"),
        "error" | "ERROR" => Some("ERROR"),
        _ => None,
    }
}

fn diagnostic(value: &str) -> &'static str {
    const PHRASES: &[&str] = &[
        "Silex SDK smoke completed",
        "started",
        "ready",
        "completed",
        "stopped",
        "cancelled",
        "request started",
        "request completed",
        "request failed",
        "network timeout",
        "connection failed",
        "permission denied",
        "invalid response",
        "storage unavailable",
        "out of memory",
    ];
    PHRASES
        .iter()
        .copied()
        .find(|phrase| *phrase == value)
        .unwrap_or("[redacted]")
}

pub(super) struct Entry {
    pub(super) display: String,
    when: u64,
    severity: &'static str,
    summary: &'static str,
}

impl Entry {
    pub(super) fn new(tag: &str, message: &str) -> Self {
        let text = super::sanitized(message)
            .chars()
            .take(128)
            .collect::<String>();
        Self {
            display: format!("[{tag}] {text}"),
            when: super::wall_clock(),
            severity: level(tag).unwrap_or("INFO"),
            summary: diagnostic(message),
        }
    }
}

pub(super) fn flush(home: &Path, slug: &str, entries: &VecDeque<Entry>) {
    if entries.is_empty() || !slug_ok(slug) || home.as_os_str().is_empty() {
        return;
    }
    let dir = home.join("share");
    if crate::private_dir(&dir).is_err() || !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return;
    }
    let path = dir.join(format!("plugin-{slug}.log"));
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return;
    }
    let mut text = String::new();
    for entry in entries.iter().skip(entries.len().saturating_sub(LIMIT)) {
        writeln!(
            &mut text,
            "{} [{}] {}",
            entry.when, entry.severity, entry.summary
        )
        .unwrap();
    }
    let _ = crate::save(&path, &text);
}

fn read(home: &Path, slug: &str) -> Option<String> {
    let dir = home.join("share");
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let bytes = super::bounded_read(&dir.join(format!("plugin-{slug}.log")), 1024 * 1024).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let mut rows = VecDeque::new();
    for line in text.lines() {
        let Some((when, rest)) = line.split_once(" [") else {
            continue;
        };
        let Some((tag, message)) = rest.split_once("] ") else {
            continue;
        };
        let (Ok(when), Some(level)) = (when.parse::<u64>(), level(tag)) else {
            continue;
        };
        if when > 9_999_999_999_999 {
            continue;
        }
        if rows.len() >= LIMIT {
            rows.pop_front();
        }
        rows.push_back(format!("{when} [{level}] {}\n", diagnostic(message)));
    }
    (!rows.is_empty()).then(|| rows.into_iter().collect())
}

pub fn cli(home: &Path, args: &[String], demo: bool) -> Option<Result<String, String>> {
    let [op, verb, tail @ ..] = args else {
        return None;
    };
    if !matches!(op.as_str(), "ext" | "extensions") || verb != "logs" {
        return None;
    }
    let [arg] = tail else {
        return Some(Err(USAGE.into()));
    };
    let slug = arg.trim();
    if !slug_ok(slug) {
        return Some(Err(USAGE.into()));
    }
    let text = if demo { None } else { read(home, slug) };
    Some(Ok(text.unwrap_or_else(|| format!("No logs for {slug}\n"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_text_never_reaches_snapshot_and_only_latest_batch_is_kept() {
        let home = std::env::temp_dir().join(format!("silex-events-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&home).unwrap();
        let path = home.join("share/plugin-demo.log");
        let mut entries = VecDeque::from([Entry::new("info", "started")]);
        flush(&home, "demo", &entries);
        assert!(read(&home, "demo").unwrap().ends_with(" [INFO] started\n"));
        for _ in 0..LIMIT {
            entries.push_back(Entry::new("warn", "synthetic private content"));
        }
        flush(&home, "demo", &entries);
        let stored = std::fs::read_to_string(&path).unwrap();
        assert_eq!(stored.lines().count(), LIMIT);
        assert!(stored.lines().all(|s| s.ends_with(" [WARN] [redacted]")));
        assert_eq!(read(&home, "demo").unwrap(), stored);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        std::fs::remove_dir_all(&home).unwrap();
    }
}
