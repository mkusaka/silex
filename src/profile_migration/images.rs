//! Optional migration of the reference host's content-addressed PNGs.
use super::{Digest, LIMIT, Path, Result, Sha256, fs};
use crate::clipboard::{History, Kind, PNG_BYTES, PNG_PREFIX};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::Read;

const INVALID_IMAGE: &str =
    "Missing or invalid clipboard image. Restore the original clip-images files or omit --images.";
const TOO_LARGE: &str = "Clipboard history with images exceeds the migration limit.";

// The report may originate on another OS. Never resolve any directory
// from it. Reconstruct the filename below the selected profile only.
fn image_id(text: &str) -> Option<&str> {
    let mut parts = text.rsplit(['/', '\\']);
    let id = parts.next()?.strip_prefix("clip-")?.strip_suffix(".png")?;
    (parts.next() == Some("clip-images")
        && id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(id)
}

fn regular(path: &Path, dir: bool) -> Result<()> {
    let meta = path.symlink_metadata().map_err(|_| INVALID_IMAGE)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(INVALID_IMAGE.into());
        }
    }
    if (dir && !meta.is_dir()) || (!dir && (!meta.is_file() || meta.len() > PNG_BYTES as u64)) {
        return Err(INVALID_IMAGE.into());
    }
    Ok(())
}

fn matches_id(id: &str, bytes: &[u8]) -> bool {
    // Linux and Windows use FNV-1a. macOS names files after the first
    // eight SHA-256 bytes. This is an identity check, not authentication.
    let hash = bytes.iter().fold(14695981039346656037u64, |n, b| {
        (n ^ u64::from(*b)).wrapping_mul(1099511628211)
    });
    format!("{:016x}", hash.max(1)) == id || format!("{:x}", Sha256::digest(bytes)).starts_with(id)
}

pub(super) fn import(share: &Path, raw: &mut String) -> Result<usize> {
    let mut history = History::decode(raw);
    let dir = share.join("clip-images");
    let mut remaining = LIMIT as usize;
    let mut imported = 0;
    for clip in &mut history.items {
        if clip.kind != Kind::Image || clip.png().is_some() {
            continue;
        }
        let id = image_id(&clip.text).ok_or(INVALID_IMAGE)?;
        regular(&dir, true)?;
        let path = dir.join(format!("clip-{id}.png"));
        regular(&path, false)?;
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(PNG_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|_| INVALID_IMAGE)?;
        if bytes.len() > PNG_BYTES
            || bytes.len() < 33
            || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
            || bytes[16..20] != clip.width.to_be_bytes()
            || bytes[20..24] != clip.height.to_be_bytes()
            || clip.bytes != 0 && clip.bytes != bytes.len() as u64
            || !matches_id(id, &bytes)
        {
            return Err(INVALID_IMAGE.into());
        }
        remaining = remaining
            .checked_sub(bytes.len().div_ceil(3) * 4 + PNG_PREFIX.len())
            .ok_or(TOO_LARGE)?;
        clip.bytes = bytes.len() as u64;
        clip.text = PNG_PREFIX.into();
        STANDARD.encode_string(bytes, &mut clip.text);
        imported += 1;
    }
    if imported != 0 {
        let converted = history.encode();
        if converted.len() > LIMIT as usize {
            return Err(TOO_LARGE.into());
        }
        *raw = converted;
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_migration::{cli, tests::fixture};
    const SAMPLE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

    #[test]
    fn import_is_explicit_bounded_and_reversible() {
        let (dir, source, dst) = fixture();
        let share = source.join("share");
        let bytes = STANDARD.decode(SAMPLE).unwrap();
        let id = format!("{:x}", Sha256::digest(&bytes));
        let file = format!("clip-{}.png", &id[..16]);
        let asset = share.join("clip-images").join(&file);
        let raw =
            format!("SWITCHBLADE_CLIP_V2\n1\t100\t4\t1\t1\told/clip-images/{file}\tOCR1:sample\n");
        fs::write(share.join("clipboard.tsv"), &raw).unwrap();
        let mut args = vec![source.to_str().unwrap().to_owned(), "--images".into()];
        assert!(cli(&dst, &args).is_err());
        args[1] = "--history".into();
        assert!(cli(&dst, &args).is_ok());
        args.push("--images".into());
        assert!(cli(&dst, &args).is_err());
        fs::create_dir(share.join("clip-images")).unwrap();
        fs::write(&asset, &bytes).unwrap();
        let report = cli(&dst, &args).unwrap();
        assert_eq!(report["images"], 1);
        assert!(!report.to_string().contains(&file));
        assert!(!dst.join("share/clipboard.tsv").exists());
        args.push("--apply".into());
        cli(&dst, &args).unwrap();
        let migrated = fs::read_to_string(dst.join("share/clipboard.tsv")).unwrap();
        let clip = History::decode(&migrated).items.remove(0);
        assert_eq!(clip.png(), Some(SAMPLE));
        assert_eq!(clip.ocr.as_deref(), Some("sample"));
        assert!(clip.pinned);
        cli(&dst, &["--rollback".into()]).unwrap();
        assert!(!dst.join("share/clipboard.tsv").exists());
        assert_eq!(
            fs::read_to_string(share.join("clipboard.tsv")).unwrap(),
            raw
        );
        let mut changed = bytes.clone();
        changed[30] ^= 1;
        fs::write(&asset, changed).unwrap();
        assert!(cli(&dst, &args).is_err());
        #[cfg(unix)]
        {
            fs::remove_file(&asset).unwrap();
            fs::write(dir.join("other"), bytes).unwrap();
            std::os::unix::fs::symlink(dir.join("other"), &asset).unwrap();
            assert!(cli(&dst, &args).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn accepts_only_expected_snapshot_names() {
        assert_eq!(
            image_id(r"old\clip-images\clip-0123456789abcdef.png"),
            Some("0123456789abcdef")
        );
        for name in [
            "clip-images/../clip-0123456789abcdef.png",
            "clip-0123456789abcdef.png",
            "clip-images/clip-bad.png",
        ] {
            assert!(image_id(name).is_none());
        }
        assert!(matches_id("a430d84680aabd0b", b"hello"));
    }
}
