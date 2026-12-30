//! Open a file once with a freshly enumerated OS handler. A selection is
//! meaningful only within its own list, never as an executable command.
use std::{cmp::Reverse, path::Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handler {
    pub name: String,
    id: String,
    pub default: bool,
}
impl Handler {
    pub fn location(&self) -> &str {
        &self.id
    }
}
fn display_name(name: &str) -> &str {
    let clean = name.trim();
    if let Some((stem, ext)) = clean.rsplit_once('.')
        && !stem.is_empty()
        && ["app", "exe", "lnk"]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s))
    {
        return stem.trim();
    }
    clean
}
fn parse(raw: &str) -> Vec<Handler> {
    let mut apps: Vec<Handler> = Vec::new();
    for row in raw.lines().take(512) {
        let mut cols = row.split('\t');
        let (Some(flag), Some(name), Some(id)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let default = match flag.trim() {
            "0" => false,
            "1" => true,
            _ => continue,
        };
        let name = display_name(name);
        let id = id.trim_end_matches(['/', '\\']);
        if name.is_empty()
            || id.is_empty()
            || name.len() > 1024
            || id.len() > 4096
            || name.chars().chain(id.chars()).any(char::is_control)
        {
            continue;
        }
        if let Some(app) = apps.iter_mut().find(|app| app.id == id) {
            app.default |= default;
        } else {
            apps.push(Handler {
                name: name.into(),
                id: id.into(),
                default,
            })
        }
    }
    if let Some(i) = apps.iter().position(|a| a.default) {
        apps[..=i].rotate_right(1);
        for app in apps.iter_mut().skip(1) {
            app.default = false
        }
    }
    apps
}

fn boundary(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '.' | '/' | '\\')
}
fn prefix(name: &str, query: &str) -> Option<usize> {
    name.char_indices()
        .filter(|(i, _)| *i == 0 || name[..*i].ends_with(boundary))
        .map(|(i, _)| i)
        .find(|i| name[*i..].starts_with(query))
}
fn score(handler: &Handler, q: &str, terms: &[&str]) -> usize {
    let name = handler.name.to_lowercase();
    let base =
        display_name(handler.id.rsplit(['/', '\\']).next().unwrap_or_default()).to_lowercase();
    let initials: String = name
        .split(boundary)
        .filter_map(|s| s.chars().next())
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let bonus = if handler.default { 40 } else { 0 };
    if name == q {
        return 5000 + bonus;
    }
    if name.starts_with(q) {
        return 4000 + bonus;
    }
    if let Some(i) = prefix(&name, q) {
        return 3000 + bonus - i.min(120);
    }
    if let Some(i) = name.find(q) {
        return 2000 + bonus - i.min(120);
    }
    if terms.len() > 1 {
        if terms.iter().all(|t| prefix(&name, t).is_some()) {
            return 2600 + bonus;
        }
        if terms.iter().all(|t| {
            name.contains(t) || base.contains(t) || (t.len() >= 2 && initials.starts_with(t))
        }) {
            return 1600 + bonus;
        }
    }
    if base.starts_with(q) {
        return 1400 + bonus;
    }
    if let Some(i) = base.find(q) {
        return 1000 + bonus - i.min(120);
    }
    if q.len() >= 2 && initials.starts_with(q) {
        return 1200 + bonus;
    }
    0
}

pub struct Choices {
    file: String,
    demo: bool,
    apps: Vec<Handler>,
}
impl Choices {
    pub fn discover(file: String, demo: bool) -> Result<Self, String> {
        let raw = if demo {
            "1\tPreview.app\tdemo/Preview.app\n0\tImage Studio\tdemo/Image Studio.app\n0\tText Editor\tdemo/Text Editor.app".to_owned()
        } else {
            validate(&file)?;
            bridge(&file, None)?
        };
        Ok(Self {
            file,
            demo,
            apps: parse(&raw),
        })
    }
    pub fn handler(&self, index: usize) -> Option<&Handler> {
        self.apps.get(index)
    }
    pub fn filter(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return (0..self.apps.len()).collect();
        }
        let terms = q.split_whitespace().collect::<Vec<_>>();
        let mut matches = self
            .apps
            .iter()
            .enumerate()
            .filter_map(|(i, app)| {
                let rank = score(app, &q, &terms);
                (rank > 0).then_some((Reverse(rank), app.name.len(), i))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable();
        matches.into_iter().map(|(_, _, i)| i).collect()
    }
    pub fn open(self, index: usize) -> Result<String, String> {
        let handler = self.apps.get(index).ok_or("Unknown handler")?;
        if self.demo {
            return Ok("Demo · no application launched".into());
        }
        validate(&self.file)?;
        if bridge(&self.file, Some(&handler.id))?.trim() != "ok" {
            return Err("Application is no longer available".into());
        }
        Ok(format!("Sent to {}", handler.name))
    }
}

fn validate(file: &str) -> Result<(), String> {
    let path = Path::new(file);
    if file.len() > 4096
        || file.chars().any(char::is_control)
        || !path.is_absolute()
        || path
            .components()
            .any(|p| p == std::path::Component::ParentDir)
        || !path.exists()
    {
        return Err("Expected an existing absolute file or folder path".into());
    }
    Ok(())
}
#[cfg(not(any(windows, target_os = "macos")))]
fn bridge(_file: &str, _handler: Option<&str>) -> Result<String, String> {
    Err("Open In requires macOS or Windows".into())
}
#[cfg(target_os = "macos")]
fn bridge(file: &str, handler: Option<&str>) -> Result<String, String> {
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args(["-l", "JavaScript", "-e", include_str!("open_with/mac.js")]);
    let input = serde_json::json!({"file":file,"handler":handler}).to_string();
    super::execute_bounded::<1048576>(command, Some(input.as_bytes()), true, 10)
}
#[cfg(windows)]
fn bridge(file: &str, handler: Option<&str>) -> Result<String, String> {
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            include_str!("open_with/windows.ps1"),
        ])
        .env("SILEX_OPEN_FILE", file)
        .env("SILEX_OPEN_HANDLER", handler.unwrap_or_default());
    super::execute_bounded::<1048576>(
        command,
        Some(include_bytes!("open_with/windows.cs")),
        true,
        18,
    )
}
#[cfg(test)]
mod tests;
