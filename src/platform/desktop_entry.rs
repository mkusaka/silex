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

    pub(super) fn read(&self, text: &str, path: &str) -> Option<super::CatalogEntry> {
        use std::os::unix::fs::PermissionsExt;
        let mut entry = parse(text, &self.desktops, |name| {
            available(name, &self.dirs, |path| {
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })?;
        entry.path = path.into();
        Some(entry)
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
) -> Option<super::CatalogEntry> {
    let mut active = false;
    let mut title = None;
    let mut icon = false;
    let mut generic = "";
    let mut keywords = "";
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
            ("GenericName", value) if generic.is_empty() => generic = value,
            ("Keywords", value) if keywords.is_empty() => keywords = value,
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
    let mut entry = super::CatalogEntry::new(name.replace("\\s", " "), "", icon);
    if !generic.is_empty() || !keywords.is_empty() {
        entry.fields = Some(Box::new(super::DesktopFields {
            generic: generic[..generic.floor_char_boundary(255)].replace(char::is_control, " "),
            keywords: keywords[..keywords.floor_char_boundary(1023)]
                .replace(|c: char| c == ';' || c.is_control(), " "),
        }));
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_metadata_uses_the_first_unlocalized_application_fields() {
        let raw = "[Desktop Entry]\nName=Example\nGenericName[fr]=Localized\nGenericName=Design Tool\nKeywords=draw;line art;\nExec=fixture\n[Desktop Action Extra]\nKeywords=ignored";
        let row = parse(raw, "", |_| true).unwrap();
        let fields = row.fields.unwrap();
        assert_eq!(fields.generic, "Design Tool");
        assert_eq!(fields.keywords, "draw line art ");
        let long = raw
            .replace("Design Tool", &"絵".repeat(300))
            .replace("draw;line art;", &"é".repeat(600));
        let fields = parse(&long, "", |_| true).unwrap().fields.unwrap();
        assert_eq!(fields.generic.len(), 255);
        assert_eq!(fields.keywords.len(), 1022);
    }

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
            parse(entry, "", |file| file == "fixture helper").map(|row| (row.title, row.icon)),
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
