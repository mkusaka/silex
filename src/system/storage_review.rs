//! macOS-only, user-reviewed Trash moves. Scanning and rendering are read-only.
use std::path::Path;

/// Match the scanner's path against an actual home directory. Refuse aliases,
/// protected top-level folders, app bundles and non-disposable Library trees.
pub fn eligible(home: &str, path: &str) -> bool {
    if !Path::new(home).is_absolute()
        || home.len() < 2
        || path.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{fffd}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return false;
    }
    let Some(relative) = path.strip_prefix(home).and_then(|s| s.strip_prefix('/')) else {
        return false;
    };
    let parts: Vec<_> = relative.split('/').map(str::to_lowercase).collect();
    let first = &parts[0];
    if first.starts_with('.')
        || (parts.len() == 1
            && matches!(
                first.as_str(),
                "desktop"
                    | "documents"
                    | "downloads"
                    | "movies"
                    | "music"
                    | "pictures"
                    | "public"
                    | "applications"
                    | "sites"
            ))
    {
        return false;
    }
    if first == "library"
        && (parts.len() < 3 || !matches!(parts[1].as_str(), "caches" | "logs" | "developer"))
    {
        return false;
    }
    parts
        .iter()
        .all(|s| !matches!(s.as_str(), "" | "." | ".." | ".trash") && !s.ends_with(".app"))
}

#[cfg(target_os = "macos")]
pub(super) fn identity(meta: &std::fs::Metadata) -> Option<String> {
    use std::os::macos::fs::MetadataExt as MacMetadataExt;
    use std::os::unix::fs::MetadataExt;
    if meta.ino() == 0
        || meta.dev() == 0
        || meta.uid() == 0
        || MacMetadataExt::st_flags(meta) & 0xffff0000 != 0
        || (!meta.is_file() && !meta.is_dir())
        || (meta.is_file() && meta.nlink() != 1)
    {
        return None;
    }
    Some(format!(
        "{}:{}:{}:{}:{}:{}:{}",
        meta.dev(),
        meta.ino(),
        meta.uid(),
        meta.is_dir(),
        meta.len(),
        meta.ctime(),
        meta.ctime_nsec()
    ))
}

#[cfg(target_os = "macos")]
pub fn trash_confirmed(path: &str, expected: &str) -> bool {
    use std::{
        fs,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
        process::Command,
    };
    fn checked(path: &str, expected: &str) -> Option<()> {
        let home = std::env::home_dir()?;
        let target = Path::new(path);
        if !eligible(home.to_str()?, path) || target.canonicalize().ok()?.to_str()? != path {
            return None;
        }
        let root = home.symlink_metadata().ok()?;
        // Darwin O_EVTONLY | O_NOFOLLOW_ANY. Pin the reviewed inode while
        // Foundation rechecks it and requests a reversible Trash operation.
        let handle = fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x00008000 | 0x20000000)
            .open(target)
            .ok()?;
        let meta = handle.metadata().ok()?;
        if !root.is_dir()
            || root.uid() != meta.uid()
            || root.dev() != meta.dev()
            || identity(&meta).as_deref() != Some(expected)
        {
            return None;
        }
        let request = serde_json::json!({"home":home,"path":path,"device":meta.dev().to_string(),"inode":meta.ino().to_string(),"folder":meta.is_dir()});
        let mut cmd = Command::new("/usr/bin/osascript");
        cmd.args(["-l", "JavaScript", "-e", include_str!("storage_trash.js")]);
        crate::native::execute_bounded::<1024>(
            cmd,
            Some(request.to_string().as_bytes()),
            false,
            15,
        )
        .ok()?;
        drop(handle);
        (!target.try_exists().ok()?).then_some(())
    }
    checked(path, expected).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_special_folders_aliases_and_ambiguous_names() {
        let home = if cfg!(windows) { "C:/Home" } else { "/Home" };
        for name in [
            "Desktop",
            "Downloads",
            "Library",
            "Library/Developer",
            "Library/Preferences/data",
            "Library/Caches/../Private",
            "Library/./Logs/x",
            ".config/item",
            "Photos.app/Contents",
            "Downloads/.TRASH/file",
            "Public",
            "Applications",
            "x//y",
            "x/",
            "a\tb",
            "a\nb",
            "a\u{fffd}b",
        ] {
            assert!(!eligible(home, &format!("{home}/{name}")), "{name:?}");
        }
        for name in [
            "Documents/file",
            "Library/Caches/temp",
            "library/logs/service",
            "Library/Developer/Data",
            "Projects/日本語",
        ] {
            assert!(eligible(home, &format!("{home}/{name}")));
        }
        assert!(!eligible(home, home));
        assert!(!eligible(home, &format!("{home}2/item")));
        assert!(!eligible("/", "/other/item"));
    }
}
