//! Native app discovery and shell-free activation.
#[cfg(any(target_os = "macos", test))]
pub(crate) mod macos;
#[cfg(any(windows, test))]
mod packages;
mod reveal;
#[cfg(any(windows, test))]
mod shortcuts;
use crate::search::FileIndex;
pub use reveal::reveal;
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn application_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let user = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|s| PathBuf::from(s).join(".local/share")));
        roots.extend(user.map(|p| p.join("applications")));
        let dirs = env::var_os("XDG_DATA_DIRS")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        roots.extend(
            env::split_paths(&dirs)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("applications")),
        );
    }
    #[cfg(target_os = "macos")]
    {
        roots.extend(env::var_os("HOME").map(|s| PathBuf::from(s).join("Applications")));
        roots.extend([
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Library/CoreServices/Applications"),
        ]);
    }
    #[cfg(windows)]
    for name in ["APPDATA", "ProgramData"] {
        roots.extend(
            env::var_os(name)
                .map(|s| PathBuf::from(s).join("Microsoft/Windows/Start Menu/Programs")),
        );
    }
    roots
}

#[cfg(any(target_os = "linux", test))]
fn desktop_entry(text: &str) -> Option<(String, bool)> {
    let mut active = false;
    let mut title = None;
    let mut icon = false;
    let mut app = false;
    let mut launchable = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            active = line == "[Desktop Entry]";
            continue;
        }
        if !active {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match (key.trim(), value.trim()) {
            ("Icon", s) if !s.is_empty() => icon = true,
            ("Type", "Application") => app = true,
            ("NoDisplay" | "Hidden", "true") => return None,
            ("Name", s) if !s.is_empty() => title = Some(s.replace("\\s", " ")),
            ("Exec", s) if !s.is_empty() => launchable = true,
            ("DBusActivatable", "true") => launchable = true,
            _ => (),
        }
    }
    if app && launchable {
        title.map(|title| (title, icon))
    } else {
        None
    }
}

fn apps(roots: Vec<PathBuf>) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    let mut seen = HashSet::new();
    for root in roots {
        if !root.is_absolute() {
            continue;
        }
        let mut stack = vec![(root.clone(), 0)];
        while let Some((dir, level)) = stack.pop() {
            let Ok(children) = dir.read_dir() else {
                continue;
            };
            for item in children.flatten() {
                let path = item.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                let Ok(kind) = item.file_type() else { continue };
                let Some(s) = path.to_str() else { continue };
                #[cfg(target_os = "macos")]
                if name.ends_with(".app") && path.join("Contents/Info.plist").is_file() {
                    out.push((name.trim_end_matches(".app").into(), s.into(), false));
                    continue;
                }
                if kind.is_dir() && level < 8 {
                    stack.push((path, level + 1));
                    continue;
                }
                #[cfg(target_os = "linux")]
                if name.ends_with(".desktop") && path.is_file() {
                    let id = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('/', "-");
                    if seen.insert(id)
                        && path.metadata().is_ok_and(|m| m.len() <= 1024 * 1024)
                        && let Ok(data) = fs::read_to_string(&path)
                        && let Some((title, icon)) = desktop_entry(&data)
                    {
                        out.push((title, s.to_owned(), icon));
                    }
                }
                #[cfg(windows)]
                if kind.is_file()
                    && let Some(title) = shortcuts::title(name)
                {
                    out.push((title.into(), s.into(), false));
                }
            }
        }
    }
    out
}

fn collect(roots: Vec<PathBuf>, files: &str) -> Vec<(String, String, bool)> {
    collect_entries(apps(roots), files)
}

fn collect_entries(
    mut entries: Vec<(String, String, bool)>,
    files: &str,
) -> Vec<(String, String, bool)> {
    let mut paths = HashSet::new();
    entries.retain(|(_, path, _)| paths.insert(path.clone()));
    #[cfg(not(target_os = "linux"))]
    entries.sort_by_cached_key(|(title, path, _)| (title.to_lowercase(), path.clone()));
    // Linux matches the scan-order tie breaker in the reference app rank.
    // Only file-root entries are alphabetized after application discovery.
    let first_file = entries.len();
    let mut seen = HashSet::new();
    let mut remaining = 10000;
    for entry in files
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let path = Path::new(entry);
        if remaining == 0 {
            break;
        }
        if !path.is_absolute() || !seen.insert(path) {
            continue;
        }
        let Ok(index) = FileIndex::scan(path, 6, remaining) else {
            continue;
        };
        for s in index.paths() {
            if let Some(title) = Path::new(s).file_name().and_then(|v| v.to_str()) {
                if paths.insert(s.to_owned()) {
                    entries.push((title.to_owned(), s.to_owned(), false));
                }
                remaining -= 1;
            }
        }
    }
    entries[first_file..]
        .sort_by_cached_key(|(title, path, _)| (title.to_lowercase(), path.clone()));
    entries
}

fn paths(entries: Vec<(String, String, bool)>) -> Vec<(String, String)> {
    entries
        .into_iter()
        .map(|(title, path, _)| (title, path))
        .collect()
}

fn system_entries(files: &str, refresh: bool) -> Vec<(String, String, bool)> {
    let entries = apps(application_roots());
    #[cfg(target_os = "macos")]
    let entries = {
        // Finder lives beside CoreServices/Applications, outside the normal roots.
        let finder = (
            "Finder".into(),
            "/System/Library/CoreServices/Finder.app".into(),
            false,
        );
        let mut seen = HashSet::new();
        std::iter::once(finder)
            .chain(entries)
            .filter(|(_, path, _)| {
                macos::bundle(Path::new(path)).is_some_and(|canonical| seen.insert(canonical))
            })
            .collect()
    };
    #[cfg(windows)]
    let entries = entries
        .into_iter()
        .chain(packages::catalog(refresh))
        .collect();
    #[cfg(not(windows))]
    let _ = refresh;
    collect_entries(entries, files)
}

pub fn packaged_app(target: &str) -> bool {
    #[cfg(windows)]
    {
        packages::valid(target)
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
}

pub(crate) fn ranked_catalog(config: &Path, roots: &[String]) -> Vec<(String, String, bool)> {
    let files = if roots.is_empty() {
        fs::read_to_string(config.join("roots.txt")).unwrap_or_default()
    } else {
        roots.join("\n")
    };
    system_entries(&files, true)
}

/// Discover applications under explicitly supplied directories in platform order.
/// Duplicate desktop identifiers are resolved by root priority.
pub fn applications_in(roots: Vec<PathBuf>) -> Vec<(String, String)> {
    paths(collect(roots, ""))
}

/// Only application roots, excluding the user's general file search paths.
pub fn application_catalog() -> Vec<(String, String)> {
    paths(system_entries("", false))
}

pub fn explicit_catalog(roots: &[String]) -> Vec<(String, String)> {
    paths(system_entries(&roots.join("\n"), true))
}

pub fn catalog(config: &Path) -> Vec<(String, String)> {
    paths(ranked_catalog(config, &[]))
}

fn launch_command(target: &str) -> Result<Command, String> {
    if target.chars().any(char::is_control) {
        return Err("Invalid launch target".into());
    }
    let web = target.starts_with("https://") || target.starts_with("http://");
    if web {
        if !url::Url::parse(target).is_ok_and(|u| u.has_host()) {
            return Err("Invalid web address".into());
        }
    } else if packaged_app(target) {
        #[cfg(windows)]
        if !packages::known(target) {
            return Err("Application unavailable. Reload Applications and try again.".into());
        }
    } else {
        let path = Path::new(target);
        if !path.is_absolute() || !path.exists() {
            return Err("Local target must exist and be absolute".into());
        }
    }
    #[cfg(target_os = "linux")]
    let mut cmd = if !web && target.ends_with(".desktop") {
        let mut c = Command::new("gio");
        c.arg("launch");
        c
    } else {
        Command::new("xdg-open")
    };
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/open");
    #[cfg(windows)]
    let mut cmd = Command::new("explorer.exe");
    cmd.arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

pub fn open(target: &str) -> Result<(), String> {
    let mut child = launch_command(target)?.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_sections_and_visibility() {
        let raw = "[Desktop Entry]\nType=Application\nName=Foo\\sBar\nExec=fake %U\n[Desktop Action Test]\nName=Wrong";
        assert_eq!(desktop_entry(raw), Some(("Foo Bar".into(), false)));
        assert_eq!(
            desktop_entry(&raw.replace("Exec=", "Icon=example\nExec=")),
            Some(("Foo Bar".into(), true))
        );
        assert_eq!(
            desktop_entry(&format!("{raw}\nIcon=ignored")),
            Some(("Foo Bar".into(), false))
        );
        for hidden in ["Hidden", "NoDisplay"] {
            assert!(
                desktop_entry(&raw.replace("Exec=", &format!("{hidden}=true\nExec="))).is_none()
            )
        }
    }
    #[test]
    fn no_shell_or_relative_paths() {
        for bad in [
            "",
            "--help",
            "./app",
            "javascript:alert(1)",
            "https://",
            "https://example.org\nmore",
        ] {
            assert!(launch_command(bad).is_err(), "{bad}");
        }
        let target = "https://example.org/?a=one&b=$(echo+test)";
        let cmd = launch_command(target).unwrap();
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), [target]);
    }
    #[test]
    fn opt_in_roots_skip_build_caches() {
        let base = env::temp_dir().join(format!("silex-platform-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        for name in ["project", "target", "worktrees", ".private"] {
            fs::create_dir(base.join(name)).unwrap();
            fs::write(base.join(name).join("notes.md"), "").unwrap();
        }
        let rows = collect(vec![], base.to_str().unwrap());
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "notes.md");
        assert_eq!(rows[1].0, "project");
    }
}
