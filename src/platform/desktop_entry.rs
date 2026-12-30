//! XDG desktop visibility and launch prerequisites. Never run TryExec.
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
pub(super) struct Session {
    desktops: String,
    dirs: Vec<PathBuf>,
}

#[cfg(target_os = "linux")]
impl Session {
    pub(super) fn capture() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Self {
            desktops: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            dirs: std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .collect(),
        }
    }

    pub(super) fn read(&self, text: &str) -> Option<(String, bool)> {
        use std::os::unix::fs::PermissionsExt;
        parse(text, &self.desktops, |name| {
            available(name, &self.dirs, |path| {
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
    }
}

#[cfg(target_os = "linux")]
fn available(name: &str, dirs: &[PathBuf], executable: impl Fn(&Path) -> bool) -> bool {
    if name.len() > 4096 || name.chars().any(char::is_control) {
        return false;
    }
    let file = Path::new(name);
    if file.is_absolute() {
        return executable(file);
    }
    file.file_name() == Some(file.as_os_str()) && dirs.iter().any(|dir| executable(&dir.join(name)))
}

fn matches_desktop(list: &str, current: &str) -> bool {
    list.split(';')
        .filter(|name| !name.is_empty())
        .any(|name| current.split(':').any(|session| session == name))
}

pub(super) fn parse(
    text: &str,
    current: &str,
    executable: impl FnOnce(&str) -> bool,
) -> Option<(String, bool)> {
    let mut active = false;
    let mut title = None;
    let mut icon = false;
    let mut launchable = false;
    let mut required = None;
    let mut only = None;
    let mut excluded = None;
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
            ("Type", kind) if kind != "Application" => return None,
            ("NoDisplay" | "Hidden", "true") => return None,
            (_, "") => (),
            ("Name", name) if title.is_none() => title = Some(name),
            ("Icon", _) => icon = true,
            ("Exec", _) => launchable = true,
            ("TryExec", name) if required.is_none() => required = Some(name),
            ("OnlyShowIn", names) if only.is_none() => only = Some(names),
            ("NotShowIn", names) if excluded.is_none() => excluded = Some(names),
            _ => (),
        }
    }
    let name = title?;
    if !launchable
        || (!current.is_empty()
            && (only.is_some_and(|list| !matches_desktop(list, current))
                || excluded.is_some_and(|list| matches_desktop(list, current))))
        || required.is_some_and(|file| !executable(file))
    {
        return None;
    }
    Some((name.replace("\\s", " "), icon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_lists_compare_whole_case_sensitive_tokens() {
        let entry = "[Desktop Entry]\nName=Example\nExec=example\nOnlyShowIn=KDE;GNOME;\nNotShowIn=Old;\n[Desktop Action Edit]\nNotShowIn=KDE;\nTryExec=hidden";
        for (current, expected) in [
            ("", true),
            ("KDE", true),
            ("Custom:GNOME", true),
            ("KDE:Old", false),
            ("Custom:KDE2", false),
            ("gnome", false),
            ("Other", false),
        ] {
            assert_eq!(
                parse(entry, current, |_| panic!("action section ignored")).is_some(),
                expected,
                "{current}"
            );
        }
    }

    #[test]
    fn try_exec_is_checked_only_for_visible_apps_and_never_executed() {
        let entry = "[Desktop Entry]\nType=Application\nName=One\nName=Two\nTryExec=fixture helper\nExec=example";
        assert_eq!(
            parse(entry, "", |file| file == "fixture helper"),
            Some(("One".into(), false))
        );
        assert!(parse(entry, "", |_| false).is_none());
        for flag in ["Hidden=true", "NotShowIn=GNOME;", "Type=Link"] {
            assert!(parse(&format!("{entry}\n{flag}"), "GNOME", |_| panic!("filtered")).is_none());
        }
        assert!(
            parse(
                "[Desktop Entry]\nName=No Exec\nDBusActivatable=true",
                "",
                |_| true
            )
            .is_none()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn lookup_accepts_only_absolute_paths_or_literal_path_entries() {
        let dirs = [
            PathBuf::from("/fixture/bin"),
            PathBuf::from("/fixture/tools"),
        ];
        let matches = |path: &Path| path == Path::new("/fixture/tools/my app");
        assert!(available("my app", &dirs, matches));
        assert!(available("/fixture/tools/my app", &[], matches));
        for name in ["../tools/my app", "./my app", "dir/file", "bad\nname"] {
            assert!(!available(name, &dirs, |_| panic!(
                "must not inspect invalid names"
            )));
        }
        assert!(!available("absent", &dirs, matches));
    }
}
