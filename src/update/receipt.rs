//! Read the committed release proofs again before reporting or preparing a handoff.
use super::{
    LIMIT, MANIFEST_NS, Result, State, create, manifest, regular, sync_directory, verify,
    verify_input, verify_signature, verify_slot,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

fn archive(target: &str, url: &str) -> Option<&'static str> {
    let filename = url.rsplit('/').next()?;
    if target.starts_with("linux-") && filename.ends_with(".tar.gz") {
        Some("tar.gz")
    } else if (target.starts_with("windows-") || target.starts_with("macos-"))
        && filename.ends_with(".zip")
    {
        Some("zip")
    } else {
        None
    }
}

impl State {
    pub(super) fn slot(
        &self,
        root: &Path,
        signed: bool,
        backup: bool,
    ) -> Result<Option<manifest::Release>> {
        let (pin, metadata) = if backup {
            (&self.backup, &self.previous)
        } else {
            (&self.staged, &self.current)
        };
        if pin == "-" {
            return Ok(None);
        }
        verify_slot(root, pin, signed)?;
        let Some(hash) = metadata else {
            return Ok(None);
        };
        let (channel, target, sequence) = self.stream.as_ref().ok_or("Missing release stream")?;
        if !signed {
            return Err("Release proof requires signed profile".into());
        }
        let source = root.join(format!("manifest-{hash}"));
        let proof = root.join(format!("manifest-{hash}.sig"));
        let mut text = String::new();
        regular(&source)?
            .take(manifest::MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|_| "Cannot read saved release")?;
        if text.len() > manifest::MAX_BYTES {
            return Err("Oversized saved release".into());
        }
        use sha2::{Digest, Sha256};
        if format!("{:x}", Sha256::digest(text.as_bytes())) != *hash {
            return Err("Saved manifest digest mismatch".into());
        }
        verify_input(root, None, text.as_bytes(), &proof, MANIFEST_NS)?;
        let r = manifest::parse(&text, "silex", channel, target)?;
        let size = regular(&root.join(pin))?
            .metadata()
            .map_err(|_| "Missing artifact")?
            .len();
        if r.sha256 != *pin || r.size != size || r.sequence > *sequence {
            return Err("Saved release does not match its slot".into());
        }
        Ok(Some(r))
    }

    fn describe(
        &self,
        root: &Path,
        pin: &str,
        release: Option<&manifest::Release>,
    ) -> Result<Value> {
        if pin == "-" {
            return Ok(Value::Null);
        }
        let size = regular(&root.join(pin))?
            .metadata()
            .map_err(|_| "Missing artifact")?
            .len();
        let metadata = release
            .zip(self.stream.as_ref())
            .map(|(r, (channel, target, _))| {
                json!({
                    "channel":channel,"target":target,"version":r.version,"sequence":r.sequence,
                    "format":archive(target,&r.url)
                })
            });
        Ok(json!({"sha256":pin,"size":size,"release":metadata}))
    }

    pub(super) fn report(&self, root: &Path, signed: bool, prepare: bool) -> Result<String> {
        let active = self.slot(root, signed, false)?;
        let backup = self.slot(root, signed, true)?;
        let staged = self.describe(root, &self.staged, active.as_ref())?;
        let previous = self.describe(root, &self.backup, backup.as_ref())?;
        let prepared = if prepare {
            let r = active.ok_or("Prepare requires a verified signed release")?;
            let (_, target, _) = self.stream.as_ref().ok_or("Missing release stream")?;
            let format = archive(target, &r.url).ok_or("Expected a signed desktop archive")?;
            Some(handoff(root, &r, format)?)
        } else {
            None
        };
        Ok(json!({
            "schema":"silex.update.v1",
            "policy":if signed {"signed"} else {"digest"},
            "staged":staged,"backup":previous,
            "high_water":self.stream.as_ref().map(|(_,_,n)|*n),
            "prepared":prepared,
        })
        .to_string())
    }
}

// Never derive a filesystem name from a URL or release version. The copy
// remains private and inert. The installer must review the archive contents.
fn handoff(root: &Path, r: &manifest::Release, format: &str) -> Result<String> {
    let name = format!(
        "prepared-{:016x}",
        getrandom::u64().map_err(|_| "Cannot name archive handoff")?
    );
    let dir = root.join(&name);
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    builder
        .create(&dir)
        .map_err(|_| "Cannot create private archive directory")?;
    let file = format!("silex.{format}");
    let destination = dir.join(&file);
    let temp = dir.join("archive.new");
    let result = (|| {
        let input = regular(&root.join(&r.sha256))?;
        let mut output = create(&temp)?;
        let copied = io::copy(&mut input.take(LIMIT + 1), &mut output)
            .map_err(|_| "Cannot copy staged archive")?;
        if copied != r.size {
            return Err("Archive size mismatch".into());
        }
        output.sync_all().map_err(|_| "Cannot sync archive")?;
        drop(output);
        verify(&temp, &r.sha256)?;
        verify_signature(root, &temp, &root.join(format!("{}.sig", r.sha256)))?;
        let mut magic = [0u8; 4];
        regular(&temp)?
            .read_exact(&mut magic)
            .map_err(|_| "Truncated archive")?;
        if !matches!(
            (format, magic),
            ("zip", [b'P', b'K', 3, 4]) | ("tar.gz", [31, 139, 8, _])
        ) {
            return Err("Unexpected archive signature bytes".into());
        }
        fs::rename(&temp, &destination).map_err(|_| "Cannot publish handoff")?;
        sync_directory(&dir)?;
        sync_directory(root)?;
        Ok(format!("{name}/{file}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        let _ = fs::remove_file(&destination);
        let _ = fs::remove_dir(&dir);
    }
    result
}
