//! Offline rehearsal only. A manifest selects inert files inside a disposable profile.
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, String>;
const PREFIX: &str = "silex-update-";
const LIMIT: u64 = 512 * 1024 * 1024;
const MARKER: &str = "silex-staging-v1";
const STATE: &str = "state";

fn create(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "Cannot create exclusive staging file".into())
}

fn regular(path: &Path) -> Result<File> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("Expected a regular file without a symlink".into());
    }
    let file = File::open(path).map_err(|_| "Cannot read staging file")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
    {
        return Err("Expected a regular file up to 512 MiB".into());
    }
    Ok(file)
}

fn small(file: &File) -> Result<String> {
    let mut value = String::new();
    file.take(256)
        .read_to_string(&mut value)
        .map_err(|_| "Cannot read profile metadata")?;
    if value.len() >= 256 {
        return Err("Oversized profile metadata".into());
    }
    Ok(value)
}

fn temp_root() -> Result<PathBuf> {
    env::temp_dir()
        .canonicalize()
        .map_err(|_| "Temporary directory unavailable".into())
}

fn init() -> Result<String> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "Cannot name staging profile")?;
    let random = u128::from_le_bytes(nonce);
    let name = format!("{PREFIX}{random:032x}");
    let path = temp_root()?.join(&name);
    let display = path.to_str().ok_or("Temporary directory must be UTF-8")?;
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.recursive(false)
        .create(&path)
        .map_err(|_| "Cannot create new temporary profile")?;
    create(&path.join(MARKER))?
        .write_all(name.as_bytes())
        .map_err(|_| "Cannot initialize profile")?;
    create(&path.join(STATE))?
        .write_all(b"- -")
        .map_err(|_| "Cannot initialize state")?;
    Ok(display.into())
}

// Close alone may leave a flock alive during a concurrent subprocess spawn.
// Release it explicitly, including early returns from verification.
struct ProfileLock(File);
impl Drop for ProfileLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn lock(root: &Path) -> Result<ProfileLock> {
    let name = root
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Invalid profile")?;
    if !name
        .strip_prefix(PREFIX)
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        || root != temp_root()?.join(name)
        || !root.symlink_metadata().is_ok_and(|m| m.is_dir())
    {
        return Err("Use a fresh profile from update init".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if root
            .metadata()
            .map_err(|_| "Cannot inspect profile")?
            .permissions()
            .mode()
            & 0o077
            != 0
        {
            return Err("Expected a private staging directory".into());
        }
    }
    let lock = regular(&root.join(MARKER))?;
    lock.try_lock().map_err(|_| "Staging profile busy")?;
    let lock = ProfileLock(lock);
    if small(&lock.0)? != name {
        return Err("Profile marker mismatch".into());
    }
    Ok(lock)
}

fn digest(value: &str) -> Result<String> {
    if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected a pinned SHA-256 digest of 64 hex digits".into());
    }
    Ok(value.to_ascii_lowercase())
}

fn verify(path: &Path, pin: &str) -> Result<()> {
    let file = regular(path)?;
    if file
        .metadata()
        .map_err(|_| "Cannot inspect artifact")?
        .len()
        == 0
    {
        return Err("Empty artifact".into());
    }
    let mut command = match env::consts::OS {
        "linux" => Command::new("/usr/bin/sha256sum"),
        "macos" => {
            let mut cmd = Command::new("/usr/bin/shasum");
            cmd.args(["-a", "256"]);
            cmd
        }
        "windows" => {
            let system = env::var_os("SystemRoot").ok_or("Missing system directory")?;
            let mut cmd = Command::new(
                Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe"),
            );
            cmd.args(["-NoProfile","-NonInteractive","-Command",
                "$ErrorActionPreference='Stop'; (Get-FileHash -Algorithm SHA256 -InputStream ([Console]::OpenStandardInput())).Hash"]);
            cmd
        }
        _ => return Err("No supported SHA-256 utility".into()),
    };
    #[cfg(unix)]
    command.env_clear();
    let result = command
        .stdin(file)
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "Cannot run system SHA-256 utility")?;
    let hex = std::str::from_utf8(&result.stdout)
        .ok()
        .and_then(|s| s.split_whitespace().next());
    if !result.status.success() || !hex.is_some_and(|s| s.eq_ignore_ascii_case(pin)) {
        return Err("Artifact verification failed".into());
    }
    Ok(())
}

struct State {
    staged: String,
    backup: String,
}
impl State {
    fn read(root: &Path) -> Result<Self> {
        let line = small(&regular(&root.join(STATE))?)?;
        let (staged, backup) = line.split_once(' ').ok_or("Invalid staging state")?;
        let field = |s: &str| {
            if s == "-" {
                Ok("-".to_owned())
            } else {
                digest(s)
            }
        };
        Ok(Self {
            staged: field(staged)?,
            backup: field(backup)?,
        })
    }
    fn save(&self, root: &Path) -> Result<()> {
        let tmp = root.join("state.new");
        let mut file = create(&tmp)?;
        let result = write!(file, "{} {}", self.staged, self.backup).and_then(|_| file.sync_all());
        drop(file);
        if result
            .and_then(|_| fs::rename(&tmp, root.join(STATE)))
            .is_err()
        {
            let _ = fs::remove_file(tmp);
            return Err("Cannot commit staging state".into());
        }
        Ok(())
    }
    fn check(&self, root: &Path) -> Result<()> {
        if self.staged != "-" {
            verify(&root.join(&self.staged), &self.staged)?;
        }
        if self.backup != "-" {
            verify(&root.join(&self.backup), &self.backup)?;
        }
        Ok(())
    }
    fn stage(&mut self, root: &Path, source: &Path, pin: &str) -> Result<()> {
        let pin = digest(pin)?;
        if self.staged == pin {
            return Err("Artifact already staged".into());
        }
        self.check(root)?;
        let path = source
            .canonicalize()
            .map_err(|_| "Cannot locate candidate")?;
        if path.starts_with(root)
            || path
                == env::current_exe()
                    .and_then(fs::canonicalize)
                    .map_err(|_| "Cannot identify running executable")?
        {
            return Err("Supply a separate release file".into());
        }
        let input = regular(source)?;
        let tmp = root.join("candidate.new");
        let mut file = create(&tmp)?;
        let result = (|| {
            let n = io::copy(&mut input.take(LIMIT + 1), &mut file)
                .map_err(|_| "Cannot copy release")?;
            if n == 0 || n > LIMIT {
                return Err("Expected 1 byte to 512 MiB".into());
            }
            file.sync_all().map_err(|_| "Cannot sync candidate")?;
            drop(file);
            verify(&tmp, &pin)?;
            let blob = root.join(&pin);
            // Publish without overwriting a pre-existing object.
            match fs::hard_link(&tmp, &blob) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => verify(&blob, &pin)?,
                Err(_) => return Err("Cannot store verified artifact".into()),
            }
            self.backup = std::mem::replace(&mut self.staged, pin);
            self.save(root)
        })();
        let _ = fs::remove_file(tmp);
        result
    }
}

pub fn cli(args: &[String]) -> Result<String> {
    if args == ["init"] {
        return init();
    }
    let [cmd, profile, rest @ ..] = args else {
        return Err("Expected init, stage, status or rollback".into());
    };
    let root = Path::new(profile);
    let _lock = lock(root)?;
    let mut state = State::read(root)?;
    match (cmd.as_str(), rest) {
        ("stage", [source, pin]) => state.stage(root, Path::new(source), pin)?,
        ("status", []) => state.check(root)?,
        ("rollback", []) if state.backup != "-" => {
            verify(&root.join(&state.backup), &state.backup)?;
            state.staged = std::mem::replace(&mut state.backup, "-".into());
            state.save(root)?;
        }
        ("rollback", []) => return Err("No verified backup".into()),
        _ => {
            return Err(
                "Expected stage PROFILE FILE SHA256, status PROFILE or rollback PROFILE".into(),
            );
        }
    }
    Ok(format!("staged {}\nbackup {}", state.staged, state.backup))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ONE: &str = "a7e5c4c5aa4af6159fdcc60e35997114dfc58be39d555aecc109f788ad3e1a99";
    const TWO: &str = "40d24bd45bada3f6af49677d8f3a7c1a6a95bb652aa5c84ab2df7452bed6392f";

    struct Temp(String);
    impl Temp {
        fn new() -> Self {
            Self(cli(&["init".into()]).unwrap())
        }
        fn path(&self) -> &Path {
            Path::new(&self.0)
        }
        fn run(&self, cmd: &str) -> Result<String> {
            cli(&[cmd.into(), self.0.clone()])
        }
        fn stage(&self, file: &Path, pin: &str) -> Result<String> {
            cli(&[
                "stage".into(),
                self.0.clone(),
                file.to_str().unwrap().into(),
                pin.into(),
            ])
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.path());
        }
    }
    #[cfg(unix)]
    #[test]
    fn release_with_a_duplicated_descriptor() {
        let root = Temp::new();
        let guard = lock(root.path()).unwrap();
        let duplicate = guard.0.try_clone().unwrap();
        drop(guard);
        assert!(lock(root.path()).is_ok());
        drop(duplicate);
    }
    #[test]
    fn stage_verify_recover() {
        let root = Temp::new();
        let source = Temp::new();
        let file = source.path().join("test release");
        fs::write(&file, b"fixture one").unwrap();
        assert_eq!(root.run("status").unwrap(), "staged -\nbackup -");
        assert!(root.run("rollback").is_err());
        assert!(root.stage(&file, "invalid").is_err());
        assert!(root.stage(&file, TWO).is_err());
        assert!(!root.path().join("candidate.new").exists());
        let first = root.stage(&file, &ONE.to_uppercase()).unwrap();
        assert_eq!(first, format!("staged {ONE}\nbackup -"));
        assert!(root.stage(&file, ONE).is_err());
        fs::write(&file, b"fixture two").unwrap();
        let second = root.stage(&file, TWO).unwrap();
        assert_eq!(second, format!("staged {TWO}\nbackup {ONE}"));
        assert_eq!(root.run("status").unwrap(), second);
        fs::write(root.path().join(TWO), b"changed").unwrap();
        assert!(root.run("status").is_err());
        assert_eq!(root.run("rollback").unwrap(), first);
        assert_eq!(fs::read(root.path().join(ONE)).unwrap(), b"fixture one");
        assert_eq!(fs::read(file).unwrap(), b"fixture two");
        assert!(root.run("rollback").is_err());
    }
    #[test]
    fn exclusive_and_confined() {
        let root = Temp::new();
        let source = Temp::new();
        let file = source.path().join("fixture");
        fs::write(&file, b"fixture one").unwrap();
        assert!(source.stage(&file, ONE).is_err());
        assert!(root.stage(&env::current_exe().unwrap(), ONE).is_err());
        let guard = lock(root.path()).unwrap();
        assert!(root.stage(&file, ONE).is_err());
        drop(guard);
        for name in ["candidate.new", "state.new"] {
            let tmp = root.path().join(name);
            fs::write(&tmp, b"reserved").unwrap();
            assert!(root.stage(&file, ONE).is_err());
            assert_eq!(fs::read(&tmp).unwrap(), b"reserved");
            fs::remove_file(tmp).unwrap();
            assert_eq!(root.run("status").unwrap(), "staged -\nbackup -");
        }
        root.stage(&file, ONE).unwrap();
        fs::write(&file, b"fixture two").unwrap();
        root.stage(&file, TWO).unwrap();
        fs::write(root.path().join(ONE), b"changed").unwrap();
        assert!(root.run("rollback").is_err());
        assert_eq!(State::read(root.path()).unwrap().staged, TWO);
        fs::write(root.path().join(MARKER), b"wrong").unwrap();
        assert!(root.run("status").is_err());
    }
    #[cfg(unix)]
    #[test]
    fn no_symlink_inputs_or_staging_targets() {
        use std::os::unix::fs::symlink;
        let root = Temp::new();
        let source = Temp::new();
        let file = source.path().join("fixture");
        let link = source.path().join("alias");
        fs::write(&file, b"fixture one").unwrap();
        symlink(&file, &link).unwrap();
        assert!(root.stage(&link, ONE).is_err());
        symlink(&file, root.path().join(ONE)).unwrap();
        assert!(root.stage(&file, ONE).is_err());
        assert_eq!(fs::read(file).unwrap(), b"fixture one");
    }
}
