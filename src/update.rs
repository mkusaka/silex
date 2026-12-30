//! Offline rehearsal only. A manifest selects inert files inside a disposable profile.
pub mod manifest;
pub mod policy;
mod receipt;
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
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

fn small(file: &File, limit: u64) -> Result<String> {
    let mut value = String::new();
    file.take(limit)
        .read_to_string(&mut value)
        .map_err(|_| "Cannot read profile metadata")?;
    if value.len() >= limit as usize {
        return Err("Oversized profile metadata".into());
    }
    Ok(value)
}

fn temp_root() -> Result<PathBuf> {
    env::temp_dir()
        .canonicalize()
        .map_err(|_| "Temporary directory unavailable".into())
}

const MANIFEST_NS: &str = "silex-release-manifest-v1";
const NAMESPACE: &str = "silex-update-v1";
const PRINCIPAL: &str = "silex-release";
const POLICY: &str = "allowed_signers";

fn public_policy(path: &Path) -> Result<String> {
    let mut text = String::new();
    regular(path)?
        .take(8193)
        .read_to_string(&mut text)
        .map_err(|_| "Unreadable signing public key")?;
    if text.len() > 8192 || text.lines().count() != 1 {
        return Err("Expected one OpenSSH public key".into());
    }
    let mut words = text.split_ascii_whitespace();
    if words.next() != Some("ssh-ed25519") {
        return Err("Expected an OpenSSH Ed25519 public key".into());
    }
    let key = words
        .next()
        .filter(|v| {
            v.len() == 68
                && v.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/'))
        })
        .ok_or("Invalid Ed25519 public key")?;
    Ok(format!("{PRINCIPAL} ssh-ed25519 {key}\n"))
}

fn write_sync(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = create(path)?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Cannot initialize staging metadata".to_owned())
}

fn sync_directory(root: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(|_| "Cannot synchronize staging directory")?;
    #[cfg(not(unix))]
    let _ = root;
    Ok(())
}

fn verify_signature(root: &Path, artifact: &Path, signature: &Path) -> Result<()> {
    verify_in(root, artifact, signature, NAMESPACE)
}

fn verify_in(root: &Path, artifact: &Path, signature: &Path, namespace: &str) -> Result<()> {
    verify_input(root, Some(regular(artifact)?), &[], signature, namespace)
}

fn verify_input(
    root: &Path,
    file: Option<File>,
    bytes: &[u8],
    signature: &Path,
    namespace: &str,
) -> Result<()> {
    use std::process::{Command, Stdio};
    let size = regular(signature)?
        .metadata()
        .map_err(|_| "Unreadable signature")?
        .len();
    if !(1..=16384).contains(&size) {
        return Err("Invalid signature length".into());
    }
    let input = file.map(Stdio::from).unwrap_or_else(Stdio::piped);
    let verifier = if cfg!(windows) {
        PathBuf::from(env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?)
            .join("System32/OpenSSH/ssh-keygen.exe")
    } else {
        PathBuf::from("/usr/bin/ssh-keygen")
    };
    let mut child = Command::new(verifier)
        .args(["-Y", "verify", "-q", "-I", PRINCIPAL, "-n", namespace, "-f"])
        .arg(root.join(POLICY))
        .arg("-s")
        .arg(signature)
        .stdin(input)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "System OpenSSH verifier unavailable")?;
    // Pipe the exact saved manifest bytes checked by the parser. Always reap
    // OpenSSH even when it rejects a signature before reading the whole input.
    let sent = child
        .stdin
        .take()
        .is_none_or(|mut pipe| pipe.write_all(bytes).is_ok());
    let status = child
        .wait()
        .map_err(|_| "Cannot wait for OpenSSH verifier")?;
    if !sent || !status.success() {
        return Err("Update signature verification failed".into());
    }
    Ok(())
}

fn publish_signature(
    root: &Path,
    candidate: &Path,
    pin: &str,
    source: &Path,
    namespace: &str,
) -> Result<()> {
    let mut detached = Vec::new();
    regular(source)?
        .take(16385)
        .read_to_end(&mut detached)
        .map_err(|_| "Cannot read detached signature")?;
    if detached.is_empty() || detached.len() > 16384 {
        return Err("Invalid signature length".into());
    }
    let tmp = root.join("signature.new");
    let mut f = create(&tmp)?;
    let result = (|| {
        f.write_all(&detached)
            .and_then(|_| f.sync_all())
            .map_err(|_| "Cannot save detached signature")?;
        drop(f);
        verify_in(root, candidate, &tmp, namespace)?;
        let dest = root.join(format!("{pin}.sig"));
        match fs::hard_link(&tmp, &dest) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                verify_in(root, candidate, &dest, namespace)
            }
            Err(_) => Err("Cannot publish detached signature".into()),
        }
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn verify_slot(root: &Path, pin: &str, signed: bool) -> Result<()> {
    let artifact = root.join(pin);
    verify(&artifact, pin)?;
    if signed {
        verify_signature(root, &artifact, &root.join(format!("{pin}.sig")))?;
    }
    Ok(())
}

// A renamed state file is the only commit point. Preserve abandoned scratch
// files for inspection without promoting them or overwriting existing files.
fn recover(root: &Path, state: &mut State, signed: bool) -> Result<()> {
    let failed_candidate = state.staged != "-" && state.slot(root, signed, false).is_err();
    if state.backup != "-" {
        state.slot(root, signed, true)?;
    } else if failed_candidate {
        return Err("No verified candidate or backup".into());
    }
    archive_scratch(root)?;
    if failed_candidate {
        state.staged = std::mem::replace(&mut state.backup, "-".into());
        state.current = state.previous.take();
        state.save(root)?;
    }
    Ok(())
}
fn archive_scratch(root: &Path) -> Result<()> {
    let mut scratch = Vec::new();
    for name in [
        "candidate.new",
        "signature.new",
        "manifest.new",
        "state.new",
    ] {
        match root.join(name).symlink_metadata() {
            Ok(meta) if meta.is_file() => scratch.push(name),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err("Unexpected scratch file type".into()),
        }
    }
    if scratch.is_empty() {
        return Ok(());
    }
    let quarantine = root.join(format!(
        "interrupted-{:016x}",
        getrandom::u64().map_err(|_| "Cannot name recovery directory")?
    ));
    fs::create_dir(&quarantine).map_err(|_| "Cannot create recovery directory")?;
    for name in scratch {
        fs::rename(root.join(name), quarantine.join(name))
            .map_err(|_| "Cannot archive interrupted staging files")?;
    }
    sync_directory(&quarantine)?;
    sync_directory(root)
}

fn init(key: Option<&Path>) -> Result<String> {
    let policy = key.map(public_policy).transpose()?;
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
    let marker = if let Some(policy) = policy {
        use sha2::{Digest, Sha256};
        write_sync(&path.join(POLICY), policy.as_bytes())?;
        format!("{name} {:x}", Sha256::digest(policy.as_bytes()))
    } else {
        name
    };
    write_sync(&path.join(MARKER), marker.as_bytes())?;
    write_sync(&path.join(STATE), b"- -")?;
    sync_directory(&path)?;
    Ok(display.into())
}

// Close alone may leave a flock alive during a concurrent subprocess spawn.
// Release it explicitly, including early returns from verification.
struct ProfileLock(File, bool);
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
    let mut lock = ProfileLock(lock, false);
    let marker = small(&lock.0, 256)?;
    if marker != name {
        let (expected, hash) = marker.split_once(' ').ok_or("Profile marker mismatch")?;
        if expected != name {
            return Err("Profile marker mismatch".into());
        }
        verify(&root.join(POLICY), &digest(hash)?)?;
        lock.1 = true;
    } else if root.join(POLICY).symlink_metadata().is_ok() {
        return Err("Unexpected signing policy".into());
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
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let length =
        io::copy(&mut file.take(LIMIT + 1), &mut hasher).map_err(|_| "Cannot read candidate")?;
    let actual = format!("{:x}", hasher.finalize());
    if length == 0 || length > LIMIT || !actual.eq_ignore_ascii_case(pin) {
        return Err("Artifact verification failed".into());
    }
    Ok(())
}

struct State {
    staged: String,
    backup: String,
    stream: Option<(String, String, u64)>,
    current: Option<String>,
    previous: Option<String>,
}
impl State {
    fn read(root: &Path) -> Result<Self> {
        let line = small(&regular(&root.join(STATE))?, 512)?;
        let fields: Vec<_> = line.split(' ').collect();
        let (fields, current, previous) = match fields.as_slice() {
            [a, b, _, _, _, current, previous] => {
                let receipt = |pin: &str, s: &str| -> Result<Option<String>> {
                    if s == "-" {
                        return Ok(None);
                    }
                    if pin == "-" {
                        return Err("Proof without artifact".into());
                    }
                    Ok(Some(digest(s)?))
                };
                (&fields[..5], receipt(a, current)?, receipt(b, previous)?)
            }
            old => (old, None, None),
        };
        let (staged, backup, stream) = match fields {
            [a, b] => (*a, *b, None),
            [a, b, channel, target, seq]
                if matches!(*channel, "dev" | "stable") && manifest::target_name(target) =>
            {
                let sequence = seq
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=manifest::MAX_SAFE).contains(n))
                    .ok_or("Invalid sequence")?;
                (
                    *a,
                    *b,
                    Some((channel.to_string(), target.to_string(), sequence)),
                )
            }
            _ => return Err("Invalid staging state".into()),
        };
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
            stream,
            current,
            previous,
        })
    }
    fn save(&self, root: &Path) -> Result<()> {
        let tmp = root.join("state.new");
        let mut file = create(&tmp)?;
        let result = (|| {
            write!(file, "{} {}", self.staged, self.backup)?;
            if let Some((channel, target, seq)) = &self.stream {
                write!(
                    file,
                    " {channel} {target} {seq} {} {}",
                    self.current.as_deref().unwrap_or("-"),
                    self.previous.as_deref().unwrap_or("-")
                )?;
            }
            file.sync_all()
        })();
        drop(file);
        if result
            .and_then(|_| fs::rename(&tmp, root.join(STATE)))
            .is_err()
        {
            let _ = fs::remove_file(tmp);
            return Err("Cannot commit staging state".into());
        }
        sync_directory(root)
    }
    fn check(&self, root: &Path, signed: bool) -> Result<()> {
        if self.staged != "-" {
            self.slot(root, signed, false)?;
        }
        if self.backup != "-" {
            self.slot(root, signed, true)?;
        }
        Ok(())
    }
    fn stage(
        &mut self,
        root: &Path,
        source: &Path,
        pin: &str,
        signature: Option<&Path>,
        release: Option<(u64, String)>,
    ) -> Result<()> {
        let pin = digest(pin)?;
        if self.staged == pin {
            return Err("Artifact already staged".into());
        }
        self.check(root, signature.is_some())?;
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
            if release.as_ref().is_some_and(|(size, _)| *size != n) {
                return Err("Release size mismatch".into());
            }
            file.sync_all().map_err(|_| "Cannot sync candidate")?;
            drop(file);
            verify(&tmp, &pin)?;
            if let Some(signature) = signature {
                publish_signature(root, &tmp, &pin, signature, NAMESPACE)?;
            }
            let blob = root.join(&pin);
            // Publish without overwriting a pre-existing object.
            match fs::hard_link(&tmp, &blob) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => verify(&blob, &pin)?,
                Err(_) => return Err("Cannot store verified artifact".into()),
            }
            sync_directory(root)?;
            self.backup = std::mem::replace(&mut self.staged, pin);
            self.previous = std::mem::replace(&mut self.current, release.map(|(_, proof)| proof));
            self.save(root)
        })();
        let _ = fs::remove_file(tmp);
        result
    }
}

fn release(
    root: &Path,
    channel: &str,
    target: &str,
    source: &str,
    signature: &str,
) -> Result<(manifest::Release, String)> {
    if !matches!(channel, "stable" | "dev") {
        return Err("Invalid release channel".into());
    }
    let mut bytes = Vec::new();
    regular(Path::new(source))?
        .take(manifest::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read manifest")?;
    if bytes.len() > manifest::MAX_BYTES {
        return Err("Manifest exceeds 1 MiB".into());
    }
    let tmp = root.join("manifest.new");
    let mut file = create(&tmp)?;
    let result = (|| {
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| "Cannot save manifest")?;
        drop(file);
        use sha2::{Digest, Sha256};
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let blob = format!("manifest-{hash}");
        publish_signature(root, &tmp, &blob, Path::new(signature), MANIFEST_NS)?;
        let release = manifest::parse(
            std::str::from_utf8(&bytes).map_err(|_| "Manifest must be UTF-8")?,
            "silex",
            channel,
            target,
        )?;
        let dest = root.join(blob);
        match fs::hard_link(&tmp, &dest) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => verify(&dest, &hash)?,
            Err(_) => return Err("Cannot store verified release metadata".into()),
        }
        sync_directory(root)?;
        Ok((release, hash))
    })();
    let _ = fs::remove_file(tmp);
    result
}

pub fn cli(args: &[String]) -> Result<String> {
    if args == ["init"] {
        return init(None);
    }
    if let [op, key] = args
        && op == "init-signed"
    {
        return init(Some(Path::new(key)));
    }
    let [cmd, profile, rest @ ..] = args else {
        return Err(
            "Expected init, init-signed, stage, stage-signed, stage-release, status, status-json, prepare, recover or rollback".into(),
        );
    };
    let root = Path::new(profile);
    let guard = lock(root)?;
    let signed = guard.1;
    let mut state = State::read(root)?;
    if state.stream.is_some() && !signed {
        return Err("Release stream requires signed profile".into());
    }
    match (cmd.as_str(), rest) {
        ("stage-release", [channel, target, metadata, proof, source, signature]) if signed => {
            use sha2::{Digest, Sha256};
            let (r, hash) = release(root, channel, target, metadata, proof)?;
            let sequence = match &state.stream {
                Some((c, t, n)) if c == channel && t == target => *n,
                None => 0,
                _ => return Err("Release channel or target changed".into()),
            };
            let id = root
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid profile")?;
            let cohort =
                (u32::from_be_bytes(Sha256::digest(id.as_bytes())[..4].try_into().unwrap()) % 100)
                    as u8;
            let mut check = policy::Policy::new(0, channel, true, false, sequence, cohort);
            check.tick(0, true, policy::Activity::default());
            check.manifest(0, r.clone(), "");
            if check.phase() != policy::Phase::Available {
                return Err("Release is not newer or outside this rollout".into());
            }
            if !(1..=LIMIT).contains(&r.size) {
                return Err("Invalid release size".into());
            }
            state.stream = Some((channel.clone(), target.clone(), r.sequence));
            state.stage(
                root,
                Path::new(source),
                &r.sha256,
                Some(Path::new(signature)),
                Some((r.size, hash)),
            )?;
        }
        ("stage-release", _) => {
            return Err(concat!(
                "Expected stage-release SIGNED_PROFILE CHANNEL TARGET ",
                "MANIFEST MANIFEST_SIG FILE FILE_SIG"
            )
            .into());
        }
        ("stage", [source, pin]) if !signed => {
            state.stage(root, Path::new(source), pin, None, None)?
        }
        ("stage-signed", [source, pin, sig]) if signed => {
            state.stage(root, Path::new(source), pin, Some(Path::new(sig)), None)?
        }
        ("stage", _) if signed => {
            return Err("This profile requires stage-signed PROFILE FILE SHA256 SIGNATURE".into());
        }
        ("stage-signed", _) if !signed => {
            return Err("Create a signed profile with init-signed PUBLIC_KEY".into());
        }
        ("status-json", []) => return state.report(root, signed, false),
        ("prepare", []) => return state.report(root, signed, true),
        ("status", []) => state.check(root, signed)?,
        ("recover", []) => recover(root, &mut state, signed)?,

        ("rollback", []) if state.backup != "-" => {
            state.slot(root, signed, true)?;
            state.staged = std::mem::replace(&mut state.backup, "-".into());
            state.current = state.previous.take();
            state.save(root)?;
        }
        ("rollback", []) => return Err("No verified backup".into()),
        _ => {
            return Err(
                "Expected stage PROFILE FILE SHA256, stage-signed PROFILE FILE SHA256 SIGNATURE, status PROFILE, recover PROFILE or rollback PROFILE".into(),
            );
        }
    }
    Ok(format!(
        "staged {}\nbackup {}{}",
        state.staged,
        state.backup,
        if signed { "\npolicy signed" } else { "" }
    ))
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
    fn recover_archives_uncommitted_state_only() {
        let source = Temp::new();
        let profile = Temp::new();
        let file = source.path().join("fixture");
        fs::write(&file, b"fixture one").unwrap();
        let first = profile.stage(&file, ONE).unwrap();
        for (name, data) in [
            ("state.new", format!("{TWO} {ONE}")),
            ("signature.new", "unverified".into()),
            ("candidate.new", "fixture two".into()),
        ] {
            fs::write(profile.path().join(name), data).unwrap();
        }
        assert_eq!(profile.run("recover").unwrap(), first);
        assert_eq!(profile.run("recover").unwrap(), first);
        let archived = profile
            .path()
            .read_dir()
            .unwrap()
            .flatten()
            .find(|p| p.file_name().to_string_lossy().starts_with("interrupted-"))
            .unwrap()
            .path();
        assert_eq!(
            fs::read(archived.join("candidate.new")).unwrap(),
            b"fixture two"
        );
        fs::write(&file, b"fixture two").unwrap();
        profile.stage(&file, TWO).unwrap();
        fs::write(profile.path().join(TWO), b"corrupt").unwrap();
        fs::write(profile.path().join("state.new"), b"reserved").unwrap();
        assert_eq!(profile.run("recover").unwrap(), first);
        assert_eq!(profile.run("status").unwrap(), first);
        fs::write(profile.path().join(ONE), b"corrupt").unwrap();
        fs::write(profile.path().join("state.new"), b"reserved").unwrap();
        assert!(profile.run("recover").is_err());
        assert!(profile.path().join("state.new").is_file());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn signed_profile_rechecks_artifact_and_backup() {
        use std::process::{Command, Stdio};
        let fixture = Temp::new();
        let key = fixture.path().join("ephemeral");
        let ssh = || {
            let mut c = Command::new("/usr/bin/ssh-keygen");
            c.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            c
        };
        assert!(
            ssh()
                .args(["-q", "-t", "ed25519", "-C", "fixture", "-N", "", "-f"])
                .arg(&key)
                .status()
                .unwrap()
                .success()
        );
        assert!(public_policy(&key).is_err());
        let profile = Temp(
            cli(&[
                "init-signed".into(),
                key.with_extension("pub").to_str().unwrap().into(),
            ])
            .unwrap(),
        );
        let sign = |file: &Path, namespace: &str| {
            assert!(
                ssh()
                    .args(["-Y", "sign", "-q", "-f"])
                    .arg(&key)
                    .args(["-n", namespace])
                    .arg(file)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        let stage = |path: &Path, pin: &str, sig: &Path| {
            cli(&[
                "stage-signed".into(),
                profile.0.clone(),
                path.to_str().unwrap().into(),
                pin.into(),
                sig.to_str().unwrap().into(),
            ])
        };
        let one = fixture.path().join("one");
        let two = fixture.path().join("two");
        fs::write(&one, b"fixture one").unwrap();
        fs::write(&two, b"fixture two").unwrap();
        sign(&one, "different-namespace");
        let sig = one.with_extension("sig");
        assert!(stage(&one, ONE, &sig).is_err());
        fs::remove_file(&sig).unwrap();
        sign(&one, NAMESPACE);
        sign(&two, NAMESPACE);
        assert!(profile.stage(&one, ONE).is_err());
        assert!(stage(&one, ONE, &two.with_extension("sig")).is_err());
        assert!(stage(&one, TWO, &sig).is_err());
        let metadata = fixture.path().join("release.json");
        let mut doc = serde_json::json!({
            "schema":1,"app":"silex","artifact":"desktop","channel":"stable","sequence":1,
            "published_at":"2026-12-20T00:00:00Z",
            "release":{
                "version":"1.2.3","rollout_percent":100,
                "targets":{"linux-x64":{"url":format!("/release/silex/files/{ONE}/candidate"),"size":10,"sha256":ONE}},
                "distributions":[{"kind":"direct"}]
            }
        });
        fs::write(&metadata, doc.to_string()).unwrap();
        sign(&metadata, MANIFEST_NS);
        let proof = fixture.path().join("release.json.sig");
        let stage_release = |channel: &str, proof: &Path, artifact: &Path| {
            cli(&[
                "stage-release".into(),
                profile.0.clone(),
                channel.into(),
                "linux-x64".into(),
                metadata.to_str().unwrap().into(),
                proof.to_str().unwrap().into(),
                artifact.to_str().unwrap().into(),
                artifact.with_extension("sig").to_str().unwrap().into(),
            ])
        };
        assert!(stage_release("stable", &sig, &one).is_err());
        assert!(stage_release("dev", &proof, &one).is_err());
        assert!(
            stage_release("stable", &proof, &one)
                .unwrap_err()
                .contains("size mismatch")
        );
        doc["release"]["targets"]["linux-x64"]["size"] = serde_json::json!(11);
        fs::write(&metadata, doc.to_string()).unwrap();
        assert!(stage_release("stable", &proof, &one).is_err());
        fs::remove_file(&proof).unwrap();
        sign(&metadata, MANIFEST_NS);
        assert!(stage_release("stable", &proof, &two).is_err());
        let first = stage_release("stable", &proof, &one).unwrap();
        assert!(first.ends_with("policy signed"));
        let report = || {
            serde_json::from_str::<serde_json::Value>(&profile.run("status-json").unwrap()).unwrap()
        };
        let selected = report();
        assert_eq!(selected["staged"]["release"]["sequence"], 1);
        assert!(selected["backup"].is_null());
        assert!(profile.run("prepare").is_err());
        let second = stage(&two, TWO, &two.with_extension("sig")).unwrap();
        assert_eq!(profile.run("status").unwrap(), second);
        let rotated = report();
        assert!(rotated["staged"]["release"].is_null());
        assert_eq!(rotated["backup"], selected["staged"]);
        assert_eq!(rotated["high_water"], 1);
        assert!(profile.run("prepare").is_err());
        assert!(
            stage_release("stable", &proof, &one)
                .unwrap_err()
                .contains("not newer")
        );
        fs::write(profile.path().join(format!("{TWO}.sig")), b"damaged").unwrap();
        assert!(profile.run("status").is_err());
        assert_eq!(profile.run("rollback").unwrap(), first);
        assert_eq!(report(), selected);
        // Simulate a second signed release followed by metadata corruption.
        use sha2::{Digest, Sha256};
        let archive = fixture.path().join("archive");
        let bytes = [
            31u8, 139, 8, 0, 0, 0, 0, 0, 2, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let hash = format!("{:x}", Sha256::digest(bytes));
        fs::write(&archive, bytes).unwrap();
        sign(&archive, NAMESPACE);
        doc["sequence"] = 2.into();
        doc["release"]["targets"]["linux-x64"] = serde_json::json!({
            "url":format!("/release/silex/files/{hash}/ignored-name.tar.gz"),
            "size":bytes.len(),"sha256":hash
        });
        fs::write(&metadata, doc.to_string()).unwrap();
        fs::remove_file(&proof).unwrap();
        sign(&metadata, MANIFEST_NS);
        stage_release("stable", &proof, &archive).unwrap();
        let prepared: serde_json::Value =
            serde_json::from_str(&profile.run("prepare").unwrap()).unwrap();
        let relative = prepared["prepared"].as_str().unwrap();
        let (dir, file) = relative.split_once('/').unwrap();
        let id = dir.strip_prefix("prepared-").unwrap();
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(file, "silex.tar.gz");
        assert_eq!(fs::read(profile.path().join(relative)).unwrap(), bytes);
        assert!(report()["prepared"].is_null());
        let hash = State::read(profile.path()).unwrap().current.unwrap();
        fs::write(profile.path().join(format!("manifest-{hash}")), b"changed").unwrap();
        assert!(profile.run("status-json").is_err());
        assert!(profile.run("prepare").is_err());
        assert_eq!(profile.run("recover").unwrap(), first);
        assert_eq!(report()["staged"], selected["staged"]);
        assert_eq!(report()["high_water"], 2);
        assert!(report()["backup"].is_null());
        fs::write(profile.path().join(POLICY), b"altered").unwrap();
        assert!(profile.run("status").is_err());
    }
    #[test]
    fn old_states_do_not_claim_metadata_and_partial_receipts_fail() {
        let profile = Temp::new();
        let state = profile.path().join(STATE);
        for old in [format!("{ONE} -"), format!("{ONE} - stable linux-x64 3")] {
            fs::write(&state, old).unwrap();
            let s = State::read(profile.path()).unwrap();
            assert!(s.current.is_none() && s.previous.is_none());
        }
        for claims in [ONE, "invalid -", "../other -", &format!("- {ONE}")] {
            fs::write(&state, format!("{ONE} - stable linux-x64 3 {claims}")).unwrap();
            assert!(State::read(profile.path()).is_err());
        }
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
        assert!(root.run("prepare").is_err());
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
        symlink(&file, root.path().join("candidate.new")).unwrap();
        assert!(root.run("recover").is_err());
        fs::remove_file(root.path().join("candidate.new")).unwrap();
        symlink(&file, root.path().join(ONE)).unwrap();
        assert!(root.stage(&file, ONE).is_err());
        assert_eq!(fs::read(file).unwrap(), b"fixture one");
    }
}
