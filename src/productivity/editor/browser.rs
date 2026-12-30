//! Quicklink browser choices are snapshots of the launcher's app catalog.
//! A saved preference is a lookup key, never a command or executable path.
use super::{allowed, read_collection, records, same_keyword};
use crate::{Action, Launcher};
use std::{
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone)]
pub struct Choice {
    pub name: String,
    pub target: String,
}

pub(super) fn valid(value: &str) -> bool {
    value.len() <= 4096 && !value.starts_with('-') && !value.chars().any(char::is_control)
}

pub(super) fn from_records(raw: &str, keyword: &str) -> String {
    records(raw, true)
        .into_iter()
        .find(|item| {
            item["keyword"]
                .as_str()
                .is_some_and(|k| same_keyword(k, keyword))
        })
        .and_then(|item| item["app"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub fn saved(config: &Path, keyword: &str) -> Result<String, String> {
    Ok(from_records(
        &read_collection(&config.join("quicklinks.tsv"))?,
        keyword,
    ))
}

// Windows Start Menu entries are shortcuts. Never run a .lnk with a URL.
// Resolve common browser entries to one installed binary or use the system default.
#[cfg(windows)]
fn windows_target(title: &str) -> Option<String> {
    let relative = match title.to_ascii_lowercase().as_str() {
        "google chrome" | "chrome" => "Google/Chrome/Application/chrome.exe",
        "brave" | "brave browser" => "BraveSoftware/Brave-Browser/Application/brave.exe",
        "microsoft edge" => "Microsoft/Edge/Application/msedge.exe",
        "mozilla firefox" | "firefox" => "Mozilla Firefox/firefox.exe",
        "vivaldi" => "Vivaldi/Application/vivaldi.exe",
        _ => return None,
    };
    let mut paths = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|p| Path::new(&p).join(relative))
        .filter(|p| p.is_absolute() && p.is_file());
    let first = paths.next()?;
    paths
        .all(|p| p == first)
        .then(|| first.to_string_lossy().into_owned())
}

fn target(title: &str, path: &str) -> Option<String> {
    if !valid(path) || !valid(title) || !Path::new(path).is_absolute() {
        return None;
    }
    #[cfg(windows)]
    {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".lnk") {
            return windows_target(title);
        }
        if lower.ends_with(".exe") {
            return Some(path.into());
        }
    }
    #[cfg(target_os = "macos")]
    if path.ends_with(".app") {
        return Some(path.into());
    }
    #[cfg(target_os = "linux")]
    if path.ends_with(".desktop") {
        return Some(path.into());
    }
    None
}

pub fn choices(app: &Launcher) -> Vec<Choice> {
    let mut choices = if app.demo {
        [
            "Brave Browser",
            "Firefox",
            "Google Chrome",
            "Microsoft Edge",
            "Safari",
        ]
        .into_iter()
        .map(|name| Choice {
            name: name.into(),
            target: name.into(),
        })
        .collect::<Vec<_>>()
    } else {
        app.preference_rows()
            .iter()
            .filter_map(|row| {
                let Action::Open(path) = &row.action else {
                    return None;
                };
                if row.kind != "app" {
                    return None;
                }
                Some(Choice {
                    name: row.title.clone(),
                    target: target(&row.title, path)?,
                })
            })
            .collect()
    };
    choices.sort_by_cached_key(|c| (c.name.to_lowercase(), c.target.clone()));
    choices.dedup_by(|a, b| a.target == b.target);
    choices.insert(
        0,
        Choice {
            name: "System Default".into(),
            target: String::new(),
        },
    );
    choices
}

/// An exact path wins. Ambiguous names must not silently pick an app.
pub fn resolve(rows: &[Choice], saved: &str) -> Option<usize> {
    if !valid(saved) {
        return None;
    }
    if let Some(i) = rows.iter().position(|row| row.target == saved) {
        return Some(i);
    }
    if saved.is_empty() || saved.contains(['/', '\\']) {
        return None;
    }
    let mut indices = rows.iter().enumerate().filter_map(|(i, row)| {
        let path = Path::new(&row.target);
        let names = [
            Some(row.name.as_str()),
            path.file_name().and_then(|s| s.to_str()),
            path.file_stem().and_then(|s| s.to_str()),
        ];
        names
            .into_iter()
            .flatten()
            .any(|name| name.eq_ignore_ascii_case(saved))
            .then_some(i)
    });
    let selected = indices.next()?;
    indices.next().is_none().then_some(selected)
}

fn launch(target: &str, url: &str) -> Option<Command> {
    if !allowed(url) || !valid(target) || !Path::new(target).is_absolute() {
        return None;
    }
    #[cfg(windows)]
    let mut command = {
        if !target.to_ascii_lowercase().ends_with(".exe") {
            return None;
        }
        Command::new(target)
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        if !target.ends_with(".app") {
            return None;
        }
        let mut c = Command::new("/usr/bin/open");
        c.args(["-a", target]);
        c
    };
    #[cfg(target_os = "linux")]
    let mut command = {
        if !target.ends_with(".desktop") {
            return None;
        }
        let mut c = Command::new("gio");
        c.args(["launch", target]);
        c
    };
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Some(command)
}

pub fn open(app: &Launcher, keyword: &str, url: &str) -> Result<(), String> {
    if app.demo || !allowed(url) {
        return Err("Cannot open Quicklink".into());
    }
    let saved = saved(&app.home.join("config"), keyword)?;
    if !saved.is_empty() {
        let choices = choices(app);
        if let Some(i) = resolve(&choices, &saved)
            && let Some(mut command) = launch(&choices[i].target, url)
            && Path::new(&choices[i].target).exists()
            && let Ok(mut child) = command.spawn()
        {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
    }
    crate::platform::open(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unique_catalog_matches_can_select_a_browser() {
        let choices = ["", "first", "second"].map(|target| Choice {
            name: if target.is_empty() {
                "System Default"
            } else {
                "Orbit"
            }
            .into(),
            target: target.into(),
        });
        assert_eq!(resolve(&choices, ""), Some(0));
        assert_eq!(resolve(&choices, "second"), Some(2));
        for saved in ["Orbit", "/other/app", "-launch", "a\nb"] {
            assert_eq!(resolve(&choices, saved), None);
        }
    }

    #[test]
    fn browser_launch_is_http_only_and_keeps_url_in_one_argument() {
        let target = if cfg!(windows) {
            r"C:\Browser\Orbit.exe"
        } else if cfg!(target_os = "macos") {
            "/Applications/Orbit.app"
        } else {
            "/apps/Orbit.desktop"
        };
        let url = "https://example.test/?a=hello%20world&b=2";
        assert!(launch(target, "file:///ignored").is_none());
        assert!(launch("Orbit", url).is_none());
        let cmd = launch(target, url).unwrap();
        assert_eq!(cmd.get_args().last(), Some(std::ffi::OsStr::new(url)));
    }
}
