//! Private, content-addressed PNGs. Only a digest travels in clipboard.tsv.
//! Legacy path columns remain inert, even when they name existing files.
use super::{Clip, History, Kind, PNG_BYTES, codec, private_options};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::HashSet,
    fmt,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const PREFIX: &str = "PNG2:";
pub(super) const REFERENCE_SIZE: usize = PREFIX.len() + 64;
const DIR: &str = "clipboard-images";
const ERROR: &str = "Clipboard image unavailable or changed.";

#[derive(Clone, PartialEq, Eq)]
pub struct Asset(PathBuf);

impl fmt::Debug for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClipboardImage")
    }
}

fn key(text: &str) -> Option<&str> {
    text.strip_prefix(PREFIX).filter(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn file(dir: &Path, id: &str) -> PathBuf {
    debug_assert!(key(&format!("{PREFIX}{id}")).is_some());
    dir.join(format!("{id}.png"))
}

// A Windows junction can report directory attributes as well as a
// reparse point. Treat it like a symlink, even if is_dir() is true.
fn direct_entry(path: &Path) -> Option<fs::Metadata> {
    let meta = path.symlink_metadata().ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    Some(meta)
}

fn read(dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    let path = file(dir, id);
    if !direct_entry(dir).is_some_and(|m| m.is_dir())
        || !direct_entry(&path).is_some_and(|m| m.is_file() && m.len() <= PNG_BYTES as u64)
    {
        return Err(ERROR.into());
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(PNG_BYTES as u64 + 1).read_to_end(&mut data))
        .map_err(|_| ERROR)?;
    if data.len() > PNG_BYTES || hash(&data) != id {
        return Err(ERROR.into());
    }
    Ok(data)
}

fn valid(clip: &Clip, data: &[u8]) -> bool {
    data.len() <= PNG_BYTES
        && data.len() as u64 == clip.bytes
        && data.len() >= 33
        && data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        && data[16..20] == clip.width.to_be_bytes()
        && data[20..24] == clip.height.to_be_bytes()
}

fn inline(clip: &Clip) -> Option<Vec<u8>> {
    let encoded = clip.png()?;
    if encoded.len() > PNG_BYTES.div_ceil(3) * 4 {
        return None;
    }
    STANDARD.decode(encoded).ok().filter(|b| valid(clip, b))
}

impl Clip {
    /// A stored image is decoded on demand, never when listing history.
    pub fn has_png(&self) -> bool {
        self.png().is_some()
            || self.kind == Kind::Image && self.asset.is_some() && key(&self.text).is_some()
    }

    pub fn png_data(&self) -> Result<Cow<'_, str>, String> {
        if let Some(encoded) = self.png() {
            return Ok(Cow::Borrowed(encoded));
        }
        if self.kind != Kind::Image {
            return Err(ERROR.into());
        }
        let dir = self.asset.as_ref().ok_or(ERROR)?;
        let id = key(&self.text).ok_or(ERROR)?;
        let data = read(&dir.0, id)?;
        if !valid(self, &data) {
            return Err(ERROR.into());
        }
        Ok(Cow::Owned(STANDARD.encode(data)))
    }

    /// Inline snapshots and their compact replacements identify the same card.
    pub fn storage_identity(&self) -> Cow<'_, str> {
        match inline(self) {
            Some(data) => Cow::Owned(format!("{PREFIX}{}", hash(&data))),
            None => Cow::Borrowed(&self.text),
        }
    }
}

pub(super) fn attach(path: &Path, history: &mut History) {
    for clip in &mut history.items {
        if clip.kind == Kind::Image && key(&clip.text).is_some() {
            clip.asset = Some(Asset(path.with_file_name(DIR)));
        }
    }
}

pub(super) fn owned(history: &History) -> HashSet<String> {
    history
        .items
        .iter()
        .filter(|clip| clip.asset.is_some())
        .filter_map(|clip| key(&clip.text).map(str::to_owned))
        .collect()
}

// Only references removed by this transaction can be reclaimed. Never
// enumerate a directory or remove a file whose digest does not match.
pub(super) fn reclaim(path: &Path, mut previous: HashSet<String>, history: &History) {
    if previous.is_empty() {
        return;
    }
    for clip in &history.items {
        if clip.kind == Kind::Image
            && let Some(id) = key(&clip.storage_identity())
        {
            previous.remove(id);
        }
    }
    let dir = path.with_file_name(DIR);
    for id in previous {
        if read(&dir, &id).is_ok() {
            let _ = fs::remove_file(file(&dir, &id));
        }
    }
}

pub(super) struct Stage {
    dir: PathBuf,
    created: Vec<String>,
}

impl Stage {
    pub(super) fn new(path: &Path) -> Self {
        Self {
            dir: path.with_file_name(DIR),
            created: Vec::new(),
        }
    }

    fn put(&mut self, id: &str, data: &[u8]) -> Result<(), String> {
        #[cfg(unix)]
        let mut builder = fs::DirBuilder::new();
        #[cfg(not(unix))]
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if let Err(e) = builder.create(&self.dir)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(ERROR.into());
        }
        if !direct_entry(&self.dir).is_some_and(|m| m.is_dir()) {
            return Err(ERROR.into());
        }
        let path = file(&self.dir, id);
        match private_options().create_new(true).open(&path) {
            Ok(mut f) => {
                if f.write_all(data).and_then(|_| f.sync_all()).is_err() {
                    drop(f);
                    let _ = fs::remove_file(path);
                    return Err(ERROR.into());
                }
                self.created.push(id.to_owned());
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && read(&self.dir, id)? == data => {}
            Err(_) => return Err(ERROR.into()),
        }
        Ok(())
    }

    pub(super) fn encode(&mut self, history: &History) -> Result<String, String> {
        let mut out = format!("{}\n", codec::HEADER);
        for clip in &history.items {
            if let Some(data) = inline(clip) {
                let id = hash(&data);
                self.put(&id, &data)?;
                let mut compact = clip.clone();
                compact.text = format!("{PREFIX}{id}");
                codec::encode(&compact, &mut out);
            } else {
                codec::encode(clip, &mut out);
            }
            if out.len() as u64 > super::MAX_FILE {
                return Err("oversized history".into());
            }
        }
        Ok(out)
    }

    pub(super) fn commit(&mut self) {
        self.created.clear();
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        for id in &self.created {
            if read(&self.dir, id).is_ok() {
                let _ = fs::remove_file(file(&self.dir, id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{PNG_PREFIX, edit_selected, load, save, snapshot};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir =
                std::env::temp_dir().join(format!("silex-assets-{}", getrandom::u64().unwrap()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn history(&self) -> PathBuf {
            self.0.join("clipboard.tsv")
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> Clip {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
        Clip {
            kind: Kind::Image,
            width: 1,
            height: 1,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64,
            bytes: STANDARD.decode(png).unwrap().len() as u64,
            text: format!("{PNG_PREFIX}{png}"),
            ocr: Some("sample".into()),
            ..Default::default()
        }
    }

    #[test]
    fn legacy_inline_png_migrates_only_on_commit_and_keeps_ocr_and_identity() {
        let f = Fixture::new();
        let clip = sample();
        let mut h = History::default();
        h.items.push(clip.clone());
        fs::write(f.history(), h.encode()).unwrap();
        let before = snapshot(&f.0).unwrap();
        assert_eq!(before.items[0].png(), clip.png());
        assert!(!f.0.join(DIR).exists());
        edit_selected(&f.0, 0, &before.items[0], false).unwrap();
        let compact = fs::read_to_string(f.history()).unwrap();
        assert!(!compact.contains(PNG_PREFIX) && compact.contains(PREFIX));
        let after = snapshot(&f.0).unwrap().items.remove(0);
        assert!(after.pinned && after.has_png() && after.png().is_none());
        assert_eq!(after.ocr, clip.ocr);
        assert_eq!(after.storage_identity(), clip.storage_identity());
        assert_eq!(after.png_data().unwrap(), clip.png().unwrap());
        assert_eq!(clip.cost(), after.cost());
        let asset = file(&f.0.join(DIR), key(&after.text).unwrap());
        assert!(asset.is_file());
        assert!(edit_selected(&f.0, 0, &before.items[0], true).is_err());
        assert!(asset.is_file());
        edit_selected(&f.0, 0, &after, true).unwrap();
        assert!(!asset.exists());
        assert!(load(&f.history()).unwrap().items.is_empty());
    }

    #[test]
    fn failed_commit_removes_only_new_images_and_rejects_changed_content() {
        let f = Fixture::new();
        let mut h = History::default();
        h.items.push(sample());
        let path = f.history();
        fs::write(&path, h.encode()).unwrap();
        let stage = path.with_extension(format!("{}.new", std::process::id()));
        fs::write(&stage, "busy").unwrap();
        assert!(save(&path, &h).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), h.encode());
        assert_eq!(fs::read_dir(f.0.join(DIR)).unwrap().count(), 0);
        fs::remove_file(stage).unwrap();
        save(&path, &h).unwrap();
        let clip = load(&path).unwrap().items.remove(0);
        let payload = file(&f.0.join(DIR), key(&clip.text).unwrap());
        fs::write(&payload, b"not the same image").unwrap();
        assert!(clip.png_data().is_err());
        assert!(save(&path, &h).is_err());
        edit_selected(&f.0, 0, &clip, true).unwrap();
        assert_eq!(fs::read(&payload).unwrap(), b"not the same image");
    }

    #[test]
    fn imported_paths_and_malformed_markers_are_inert() {
        for marker in ["PNG2:../fake.png", "PNG2:1234", "/untrusted/legacy.png"] {
            let mut h = History::default();
            let mut clip = sample();
            clip.text = marker.into();
            h.items.push(clip);
            attach(Path::new("clipboard.tsv"), &mut h);
            assert!(!h.items[0].has_png());
            assert!(h.items[0].png_data().is_err());
        }
        let mut detached = sample();
        detached.text = detached.storage_identity().into_owned();
        assert!(!detached.has_png());
        assert!(detached.png_data().is_err());
    }

    #[test]
    fn expired_images_are_removed_after_publication_and_recopy_does_not_orphan_cards() {
        use crate::clipboard::{add_content, apply_saved_limits};
        let f = Fixture::new();
        let mut clip = sample();
        clip.at = 1;
        let mut h = History::default();
        h.items.push(clip.clone());
        save(&f.history(), &h).unwrap();
        let id = clip.storage_identity();
        let payload = file(&f.0.join(DIR), key(&id).unwrap());
        assert!(payload.is_file());
        assert!(snapshot(&f.0).unwrap().items.is_empty());
        assert!(payload.is_file());
        // A fresh copy replaces the expired row with the same digest.
        add_content(&f.0, clip.clone(), "Editor".into(), false).unwrap();
        let stored = snapshot(&f.0).unwrap().items.remove(0);
        assert_eq!(stored.png_data().unwrap(), clip.png().unwrap());
        assert!(payload.is_file());
        clip.pinned = true;
        h.items[0] = clip;
        save(&f.history(), &h).unwrap();
        apply_saved_limits(&f.0).unwrap();
        assert!(payload.is_file());
        h.items[0].pinned = false;
        save(&f.history(), &h).unwrap();
        apply_saved_limits(&f.0).unwrap();
        assert!(!payload.exists());
        assert!(load(&f.history()).unwrap().items.is_empty());
    }

    #[test]
    fn missing_or_inconsistent_images_cannot_supply_pixels_or_disclose_payloads() {
        let f = Fixture::new();
        let mut h = History::default();
        h.items.push(sample());
        save(&f.history(), &h).unwrap();
        let mut stored = load(&f.history()).unwrap().items.remove(0);
        let id = key(&stored.text).unwrap().to_owned();
        let listing = crate::clipboard::cli(&["list".into()], &f.0).unwrap();
        assert!(!listing.contains(&id) && listing.contains("PNG 1x1"));
        assert!(!format!("{:?}", stored.asset).contains(f.0.to_string_lossy().as_ref()));
        stored.width = 2;
        assert!(stored.png_data().is_err());
        stored.width = 1;
        stored.bytes += 1;
        assert!(stored.png_data().is_err());
        stored.bytes -= 1;
        fs::remove_file(file(&f.0.join(DIR), &id)).unwrap();
        assert!(stored.png_data().is_err());
        assert_eq!(stored.ocr.as_deref(), Some("sample"));
    }

    #[cfg(unix)]
    #[test]
    fn redirected_asset_directory_is_rejected_even_for_matching_data() {
        use std::os::unix::fs::symlink;
        let f = Fixture::new();
        let other = Fixture::new();
        symlink(&other.0, f.0.join(DIR)).unwrap();
        let mut h = History::default();
        h.items.push(sample());
        assert!(save(&f.history(), &h).is_err());
        assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
        let data = inline(&h.items[0]).unwrap();
        fs::write(file(&other.0, &hash(&data)), &data).unwrap();
        assert!(read(&f.0.join(DIR), &hash(&data)).is_err());
    }
}
