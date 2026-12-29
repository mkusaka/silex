//! A plan can be executed once. Its filesystem identities, installer receipt
//! and process snapshot remain private across both review screens.
use super::{Result, cmd, execute, read};
use serde_json::Value;
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

#[path = "cask.rs"]
mod cask;

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute() && h.parent().is_some())
        .ok_or_else(|| "Home folder unavailable".into())
}
fn removable(path: &Path, home: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        || path.to_string_lossy().chars().any(char::is_control)
        || !name.ends_with(".app")
        || name.len() <= 4
        || name.eq_ignore_ascii_case("Silex.app")
    {
        return false;
    }
    let roots = [PathBuf::from("/Applications"), home.join("Applications")];
    roots.iter().any(|root| {
        path.strip_prefix(root).is_ok_and(|tail| {
            tail.components().count() <= 3
                && tail.parent().is_some_and(|p| {
                    !p.components().any(|c| {
                        c.as_os_str()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .ends_with(".app")
                    })
                })
        })
    })
}
pub fn eligible(path: &str) -> bool {
    cfg!(target_os = "macos") && home().is_ok_and(|h| removable(Path::new(path), &h))
}
fn identifier(id: &str) -> bool {
    (5..=255).contains(&id.len())
        && id.contains('.')
        && id.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && !id.to_ascii_lowercase().starts_with("com.apple.")
        && !id.to_ascii_lowercase().ends_with(".silex")
}

#[derive(PartialEq, Eq, Debug)]
struct Identity {
    modified: SystemTime,
    len: u64,
    #[cfg(unix)]
    inode: (u64, u64, i64, i64),
}
fn identity(path: &Path) -> Result<Identity> {
    let m = path
        .symlink_metadata()
        .map_err(|_| "The reviewed item is missing")?;
    if !(m.is_dir() || m.is_file()) || !path.canonicalize().is_ok_and(|p| p == path) {
        return Err("Cannot verify a link or redirected path.".into());
    }
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Identity {
        modified: m.modified().map_err(|_| "Missing modification time")?,
        len: m.len(),
        #[cfg(unix)]
        inode: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
    })
}

pub struct Item {
    pub kind: &'static str,
    pub selected: bool,
    path: PathBuf,
    identity: Identity,
    bytes: Option<u64>,
}
impl Item {
    fn inspect(
        kind: &'static str,
        path: PathBuf,
        selected: bool,
        deadline: Instant,
    ) -> Result<Self> {
        let identity = identity(&path)?;
        let mut budget = 25_000usize;
        Ok(Self {
            kind,
            selected,
            bytes: size(&path, &mut budget, deadline, 0),
            path,
            identity,
        })
    }
    pub fn display(&self) -> String {
        if let Ok(home) = home()
            && let Ok(relative) = self.path.strip_prefix(home)
        {
            format!("~/{}", relative.display())
        } else {
            self.path.display().to_string()
        }
    }
    pub fn size_label(&self) -> String {
        self.bytes
            .map(|n| {
                if n >= 1_000_000_000 {
                    format!("{:.1} GB", n as f64 / 1e9)
                } else if n >= 1_000_000 {
                    format!("{:.1} MB", n as f64 / 1e6)
                } else if n >= 1000 {
                    format!("{:.1} KB", n as f64 / 1e3)
                } else {
                    format!("{n} B")
                }
            })
            .unwrap_or_else(|| "size unknown".into())
    }
    fn check(&self) -> Result<()> {
        if identity(&self.path)? != self.identity {
            return Err("A reviewed item changed. Scan again.".into());
        }
        Ok(())
    }
}
fn size(path: &Path, budget: &mut usize, end: Instant, depth: u8) -> Option<u64> {
    if depth > 48 || *budget == 0 || Instant::now() >= end {
        return None;
    }
    *budget -= 1;
    let m = path.symlink_metadata().ok()?;
    if m.is_file() {
        return Some(m.len());
    }
    if !m.is_dir() {
        return Some(0);
    }
    let mut bytes = 0u64;
    for entry in fs::read_dir(path).ok()? {
        bytes = bytes.saturating_add(size(&entry.ok()?.path(), budget, end, depth + 1)?);
    }
    Some(bytes)
}
fn plist(path: &Path) -> Result<Value> {
    if identity(path)?.len > 2_097_152 || !path.is_file() {
        return Err("Invalid property list".into());
    }
    let mut command = cmd("/usr/bin/plutil", &["-convert", "json", "-o", "-", "--"]);
    command.arg(path);
    serde_json::from_str(&read(command)?).map_err(|_| "Invalid property list".into())
}
fn library_paths(home: &Path, id: &str) -> Vec<(&'static str, PathBuf)> {
    let base = home.join("Library");
    let mut paths = Vec::new();
    for (kind, suffix) in [
        ("Caches", ""),
        ("Preferences", ".plist"),
        ("Application Support", ""),
        ("Containers", ""),
        ("Saved Application State", ".savedState"),
        ("HTTPStorages", ""),
        ("WebKit", ""),
        ("Logs", ""),
        ("Cookies", ".binarycookies"),
        ("Application Scripts", ""),
    ] {
        paths.push((kind, base.join(kind).join(format!("{id}{suffix}"))));
    }
    paths
}

fn agent(path: &Path, id: &str, app: &Path) -> Option<&'static str> {
    let p = plist(path).ok()?;
    let label = p["Label"].as_str()?;
    if !identifier(label)
        || !(label == id || label.starts_with(&format!("{id}.")))
        || path.file_stem()?.to_str()? != label
    {
        return None;
    }
    let arg = p["ProgramArguments"][0].as_str();
    let exe = p["Program"].as_str().or(arg)?;
    let file = Path::new(exe);
    if arg.is_some_and(|v| v != exe)
        || !file.starts_with(app.join("Contents"))
        || !file.is_file()
        || identity(file).is_err()
    {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if file.metadata().ok()?.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(if p["RunAtLoad"] == true {
        "Login item"
    } else {
        "Background item"
    })
}
fn related(app: &Path, home: &Path, id: &str, items: &mut Vec<Item>, deadline: Instant) {
    let mut paths = library_paths(home, id);
    for folder in ["Preferences/ByHost", "LaunchAgents"] {
        let base = home.join("Library").join(folder);
        if identity(&base).is_err() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&base) else {
            continue;
        };
        for file in entries.flatten().take(10_000) {
            if paths.len() >= 127 {
                break;
            }
            let path = file.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(tail) = name.strip_prefix(id).and_then(|s| s.strip_suffix(".plist")) else {
                continue;
            };
            if folder == "Preferences/ByHost" {
                if let Some(uuid) = tail.strip_prefix('.')
                    && uuid.len() == 36
                    && uuid.bytes().enumerate().all(|(i, c)| {
                        if [8, 13, 18, 23].contains(&i) {
                            c == b'-'
                        } else {
                            c.is_ascii_hexdigit()
                        }
                    })
                {
                    paths.push(("Host preferences", path));
                }
            } else if let Some(kind) = agent(&path, id, app) {
                paths.push((kind, path));
            }
        }
    }
    for (kind, path) in paths {
        if let Ok(item) = Item::inspect(kind, path, false, deadline) {
            items.push(item);
        }
    }
}

const STATE: &str = r#"ObjC.import('AppKit')
function run(args) {
    const app = args[0], id = args[1]
    const urls = $.NSWorkspace.sharedWorkspace.URLsForApplicationsWithBundleIdentifier(id)
    let shared = false
    for(let i = 0; i < urls.count; i++) {
        const path = ObjC.unwrap(urls.objectAtIndex(i).path)
        if(path !== app && $.NSFileManager.defaultManager.fileExistsAtPath(path)) shared = true
    }
    const live = $.NSRunningApplication.runningApplicationsWithBundleIdentifier(id)
    let process = ''
    if(live.count > 0) {
        const instance = live.firstObject
        if(live.count !== 1 || ObjC.unwrap(instance.bundleURL.path) !== app) throw Error('Multiple running copies')
        process = instance.processIdentifier + '/' + instance.launchDate.timeIntervalSince1970
        if(args.length === 3) {
            if(args[2] !== process || !instance.terminate) throw Error('Quit cancelled')
            for(let i=0; i<75 && !instance.terminated; ++i) $.NSThread.sleepForTimeInterval(0.1)
            if(!instance.terminated) throw Error('Quit timed out')
            process = ''
        }
    }
    return JSON.stringify({shared: shared, process: process})
}"#;
fn state(app: &Path, id: &str, quit: Option<&str>) -> Result<(bool, String)> {
    let mut c = cmd(
        "/usr/bin/osascript",
        &["-l", "JavaScript", "-e", STATE, "--"],
    );
    c.arg(app).arg(id);
    if let Some(process) = quit {
        c.arg(process);
    }
    let out = execute(c, None, true, 12).map_err(
        |_| "Could not verify running copies or quit the app. Save work, quit the app and rescan.",
    )?;
    let json: Value = serde_json::from_str(&out).map_err(|_| "Invalid process response")?;
    Ok((
        json["shared"].as_bool().ok_or("Missing ownership")?,
        json["process"].as_str().ok_or("Missing process")?.into(),
    ))
}
fn trash(path: &Path) -> Result<()> {
    let mut c = cmd(
        "/usr/bin/osascript",
        &[
            "-l",
            "JavaScript",
            "-e",
            r#"ObjC.import('Foundation')
function run(args){
    const url=$.NSURL.fileURLWithPath(args[0])
    if(!$.NSFileManager.defaultManager.trashItemAtURLResultingItemURLError(url, null, null)) throw Error('Trash failed')
}"#,
            "--",
        ],
    );
    c.arg(path);
    execute(c, None, false, 20)?;
    if path.try_exists().unwrap_or(true) {
        return Err("Could not verify the move to Trash.".into());
    }
    Ok(())
}

pub struct Plan {
    id: String,
    info: Identity,
    process: String,
    shared: bool,
    installer: Option<cask::Cask>,
    zap: bool,
    items: Vec<Item>,
}
pub struct Report {
    pub message: String,
    pub app_removed: bool,
}
impl Plan {
    pub fn scan(raw: &str) -> Result<Self> {
        if !eligible(raw) {
            return Err("Protected application or unsupported platform".into());
        }
        let app = Path::new(raw);
        if env::current_exe().map_or(true, |exe| exe.starts_with(app)) {
            return Err("Cannot uninstall Silex".into());
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut items = vec![Item::inspect("Application", app.into(), true, deadline)?];
        let path = app.join("Contents/Info.plist");
        let info = identity(&path)?;
        let data = plist(&path)?;
        let id = data["CFBundleIdentifier"]
            .as_str()
            .filter(|id| identifier(id))
            .ok_or("Protected or invalid bundle identifier")?
            .to_owned();
        let (shared, process) = state(app, &id, None)?;
        let installer = cask::detect(app, &home()?)?;
        if !shared {
            related(app, &home()?, &id, &mut items, deadline);
        }
        Ok(Self {
            id,
            info,
            process,
            shared,
            installer,
            zap: false,
            items,
        })
    }
    pub fn identifier(&self) -> &str {
        &self.id
    }
    pub fn running(&self) -> bool {
        !self.process.is_empty()
    }
    pub fn shared(&self) -> bool {
        self.shared
    }
    pub fn cask(&self) -> Option<&str> {
        self.installer.as_ref().map(|c| c.token.as_str())
    }
    pub fn can_zap(&self) -> bool {
        !self.shared && self.installer.as_ref().is_some_and(|c| c.zap)
    }
    pub fn items(&self) -> &[Item] {
        &self.items
    }
    pub fn select(&mut self, index: usize, value: bool) {
        if let Some(item) = self.items.get_mut(index) {
            item.selected = value;
        }
    }
    pub fn set_zap(&mut self, enabled: bool) {
        self.zap = enabled && self.can_zap();
        if self.zap {
            for (i, item) in self.items.iter_mut().enumerate() {
                item.selected = i == 0;
            }
        }
    }
    pub fn zap(&self) -> bool {
        self.zap
    }
    pub fn valid_selection(&self) -> bool {
        let count = self.items.iter().filter(|i| i.selected).count();
        count > 0 && (!self.zap || (self.can_zap() && self.items[0].selected && count == 1))
    }
    fn preflight(&self) -> Result<()> {
        if !self.valid_selection() {
            return Err("Invalid uninstall selection".into());
        }
        let app = &self.items[0].path;
        let plist_path = app.join("Contents/Info.plist");
        if identity(&plist_path)? != self.info
            || plist(&plist_path)?["CFBundleIdentifier"] != self.id
            || cask::detect(app, &home()?)? != self.installer
        {
            return Err("Installation changed. Scan again.".into());
        }
        for (i, item) in self.items.iter().enumerate() {
            if i == 0 || item.selected {
                item.check()?
            }
        }
        let (shared, process) = state(app, &self.id, None)?;
        if shared != self.shared || (!process.is_empty() && process != self.process) {
            return Err("Running or registered copies changed. Scan again.".into());
        }
        if !process.is_empty() {
            state(app, &self.id, Some(&process))?;
            if state(app, &self.id, None)? != (shared, String::new()) {
                return Err("The application is still running.".into());
            }
        }
        Ok(())
    }
    pub fn execute_confirmed(self) -> Report {
        let mut removed = false;
        let mut moved = 0;
        let result = (|| -> Result<()> {
            self.preflight()?;
            for (i, item) in self.items.iter().enumerate() {
                if !item.selected {
                    continue;
                }
                item.check()?;
                if i == 0
                    && let Some(cask) = &self.installer
                {
                    cask.uninstall(self.zap)?;
                    if item.path.try_exists().unwrap_or(true) {
                        return Err("Homebrew completed but the app remains.".into());
                    }
                } else {
                    trash(&item.path)?;
                    moved += 1;
                }
                if i == 0 {
                    removed = true;
                }
            }
            Ok(())
        })();
        let summary = if removed && self.installer.is_some() {
            "Homebrew uninstalled the application. "
        } else {
            ""
        };
        let message = format!(
            "{summary}{moved} moved to Trash. {}",
            result.err().unwrap_or_default()
        );
        Report {
            message,
            app_removed: removed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_system_identifiers_and_name_prefixes() {
        for id in [
            "a",
            "com.apple.Safari",
            "com.example.silex",
            "app/../../Library",
            "com..bad",
            "dev.test*",
        ] {
            assert!(!identifier(id), "{id}");
        }
        assert!(identifier("dev.Example.test-2"));
        let paths = library_paths(Path::new("home"), "dev.example");
        assert!(
            paths
                .iter()
                .any(|(_, p)| p.ends_with("Preferences/dev.example.plist"))
        );
        assert!(
            !paths
                .iter()
                .any(|(_, p)| p.ends_with("Preferences/dev.example.helper.plist")
                    || p.to_string_lossy().contains("Group Containers"))
        );
    }
    #[cfg(unix)]
    #[test]
    fn only_applications_in_known_roots() {
        let h = Path::new("/home/test");
        for path in [
            "/System/Applications/Notes.app",
            "/Applications/Silex.app",
            "/Applications/../Other.app",
            "/Applications/A.app/Helper.app",
            "Relative.app",
            "/usr/local/tool.app",
            "/Applications/Trash",
        ] {
            assert!(!removable(Path::new(path), h), "{path}");
        }
        for path in [
            "/Applications/Test.app",
            "/home/test/Applications/Group/Sample.app",
        ] {
            assert!(removable(Path::new(path), h));
        }
    }
    #[cfg(unix)]
    #[test]
    fn reviewed_identity_rejects_redirects_and_replacements() {
        let root = env::temp_dir().canonicalize().unwrap().join(format!(
            "silex-review-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let file = root.join("sample");
        fs::write(&file, "A").unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        let item = Item::inspect("Caches", file.clone(), false, deadline).unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(identity(&link).is_err());
        assert_eq!(size(&root, &mut 20, deadline, 0), Some(1));
        assert_eq!(size(&root, &mut 0, deadline, 0), None);
        assert!(item.check().is_ok());
        fs::rename(&file, root.join("old")).unwrap();
        fs::write(&file, "B").unwrap();
        assert!(item.check().is_err());
        let mut plan = Plan {
            id: "dev.sample".into(),
            info: identity(&file).unwrap(),
            process: String::new(),
            shared: false,
            installer: None,
            zap: false,
            items: vec![item],
        };
        assert!(!plan.valid_selection());
        plan.select(0, true);
        plan.set_zap(true);
        assert!(plan.valid_selection() && !plan.zap());
        fs::remove_dir_all(root).unwrap();
    }
}
