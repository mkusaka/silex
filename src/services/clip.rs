//! Media conversion. Never interpolate captions or file paths into a filter.
mod remote;
use super::*;

#[derive(Default, Clone)]
pub struct Clip {
    pub source: String,
    pub range: String,
    pub caption: String,
    pub name: String,
}

fn milliseconds(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if raw.len() > 12 {
        return None;
    }
    let (whole, frac) = raw
        .split_once('.')
        .map_or((raw, None), |(n, f)| (n, Some(f)));
    let mut total = 0u64;
    for part in whole.split(':') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    let mut result = total.checked_mul(1000)?;
    if let Some(frac) = frac {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        result += frac
            .bytes()
            .zip([100, 10, 1])
            .map(|(n, f)| u64::from(n - b'0') * f)
            .sum::<u64>();
    }
    Some(result)
}
fn range(raw: &str) -> Option<(u64, u64)> {
    if raw.trim().is_empty() {
        return Some((0, 30000));
    }
    let (a, b) = raw.trim().split_once('-')?;
    let start = milliseconds(a)?;
    let duration = if b.trim().is_empty() {
        30000
    } else {
        milliseconds(b)?.checked_sub(start)?
    };
    (duration > 0 && duration <= 30000).then_some((start, duration))
}

struct Work(PathBuf);
impl Work {
    fn new() -> Res<Self> {
        let path = std::env::temp_dir().join(format!(
            "silex-gif-{:016x}",
            getrandom::u64().map_err(|_| "Cannot prepare GIF.")?
        ));
        let dir = fs::DirBuilder::new();
        #[cfg(unix)]
        let dir = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = dir;
            builder.mode(0o700);
            builder
        };
        dir.create(&path)
            .map_err(|_| "Cannot create a private workspace.")?;
        Ok(Self(path))
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("caption.txt"));
        let _ = fs::remove_dir(&self.0);
    }
}
fn output(root: &Path, name: &str, data: &[u8]) -> Res<()> {
    crate::private_dir(root).map_err(|_| "Cannot create GIF library.")?;
    if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Choose a real GIF folder.".into());
    }
    let path = root.join(format!("{name}.gif"));
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Name already used or library unavailable.")?;
    if file.write_all(data).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err("Cannot save GIF.".into());
    }
    Ok(())
}
fn import(
    root: &Path,
    name: &str,
    data: &[u8],
    caption: &str,
    source: &str,
) -> Res<(String, PathBuf)> {
    crate::private_dir(root).map_err(|_| "Cannot create GIF library.")?;
    if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Choose a real GIF folder.".into());
    }
    let nested = root.join("gifs");
    let index = root.join("gifs.tsv");
    let mut raw = read(&index, MAX_JSON)?;
    let repository = nested.symlink_metadata().is_ok_and(|m| m.is_dir()) || !raw.is_empty();
    let dir = if repository { nested.as_path() } else { root };
    crate::private_dir(dir).map_err(|_| "Cannot create GIF folder.")?;
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Choose a real GIF folder.".into());
    }
    let mut taken = std::collections::BTreeSet::new();
    for entry in fs::read_dir(dir)
        .map_err(|_| "Cannot list GIF library.")?
        .take(10001)
    {
        if taken.len() >= 10000 {
            return Err("Library is full.".into());
        }
        taken.insert(
            entry
                .map_err(|_| "Cannot list GIF library.")?
                .file_name()
                .to_string_lossy()
                .to_lowercase(),
        );
    }
    let unique = (1..=10001)
        .map(|i| {
            if i == 1 {
                name.to_string()
            } else {
                format!("{name}-{i}")
            }
        })
        .find(|n| !taken.contains(&format!("{}.gif", n.to_lowercase())))
        .ok_or("Library is full.")?;
    output(dir, &unique, data)?;
    let mut message = format!("Saved {unique}.gif · {} KiB", data.len().div_ceil(1024));
    if repository {
        if raw.is_empty() {
            raw.push_str("file\ttags\tsource\n");
        }
        if !raw.ends_with('\n') {
            raw.push('\n');
        }
        let tags = caption
            .trim()
            .to_lowercase()
            .replace(['\n', '\r', '\t'], " ");
        let link = match remote::parse(source) {
            Some(remote::Source::File(url, _)) => url.to_string(),
            Some(remote::Source::Post(api, index)) => {
                let path = api.trim_start_matches("https://api.fxtwitter.com/");
                format!("https://x.com/{path}/video/{}", index + 1)
            }
            None => String::new(),
        };
        raw.push_str(&format!("gifs/{unique}.gif\t{tags}\t{link}\n"));
        if raw.len() > MAX_JSON || raw.lines().count() > 10000 || crate::save(&index, &raw).is_err()
        {
            message.push_str(" · Could not update tags");
        }
    }
    Ok((message, dir.join(format!("{unique}.gif"))))
}
/// Convert a user-selected local file. Return its exact import path, including
/// the suffix chosen by the library when a name is already taken.
pub fn gif_cli(home: &Path, args: &[String]) -> Res<String> {
    let mut positionals = Vec::new();
    let mut limit = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--max-kb" {
            let n = iter
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| (64..=16384).contains(n))
                .ok_or("Expected --max-kb between 64 and 16384.")?;
            limit = Some(n * 1024);
        } else {
            positionals.push(arg.as_str());
        }
    }
    let source = positionals
        .first()
        .ok_or("Expected a local GIF or video file, optional range and caption.")?;
    let mut clip = if source.contains("://") {
        Clip::parse(source).ok_or("Use a supported HTTPS media URL or post.")?
    } else {
        let source = std::path::absolute(source).map_err(|_| "Cannot resolve this file.")?;
        Clip::from_path(&source)
    };
    let rest = &positionals[1..];
    if let Some(span) = rest
        .first()
        .filter(|s| s.contains('-') && s.as_bytes().first().is_some_and(u8::is_ascii_digit))
    {
        clip.range = span.to_string();
        clip.caption = rest[1..].join(" ");
    } else {
        clip.caption = rest.join(" ");
    }
    let (_, path) = clip.convert_to(home, &Cancel::default(), limit)?;
    Ok(path.to_string_lossy().into_owned())
}
impl Clip {
    pub fn parse(query: &str) -> Option<Self> {
        let query = query.trim();
        let (head, tail) = if let Some(rest) = query.strip_prefix('"') {
            rest.split_once('"')?
        } else if Path::new(query).is_absolute() && remote::extension(Path::new(query)).is_some() {
            (query, "")
        } else {
            query.split_once(char::is_whitespace).unwrap_or((query, ""))
        };
        let mut clip = if let Some(remote) = remote::parse(head) {
            let mut clip = match remote {
                remote::Source::File(url, _) => Self::from_path(Path::new(url.path())),
                remote::Source::Post(url, _) => Self::from_path(Path::new(&url)),
            };
            clip.source = head.into();
            clip
        } else {
            let p = Path::new(head);
            if !p.is_absolute() {
                return None;
            }
            remote::extension(p)?;
            Self::from_path(p)
        };
        let text = tail.trim();
        let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let caption = if !first.is_empty() && range(first).is_some() {
            clip.range = first.to_owned();
            rest.trim()
        } else {
            text
        };
        clip.caption = caption.trim_matches('"').to_owned();
        Some(clip)
    }
    pub fn from_path(path: &Path) -> Self {
        let mut name = String::new();
        for c in path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
        {
            if name.len() + c.len_utf8() > 96 {
                break;
            }
            name.push(if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '-'
            });
        }
        if name.trim().is_empty() {
            name = "clip".into();
        }
        Self {
            source: path.to_string_lossy().into_owned(),
            name,
            ..Default::default()
        }
    }
    pub fn convert(&self, home: &Path, stop: &Cancel) -> Res<String> {
        self.convert_to(home, stop, None)
            .map(|(message, _)| message)
    }
    fn convert_to(
        &self,
        home: &Path,
        stop: &Cancel,
        override_bytes: Option<usize>,
    ) -> Res<(String, PathBuf)> {
        if stop.load(Ordering::Relaxed) {
            return Err(STOP.into());
        }
        let (root, limit) = gif_settings(home)?;
        let limit = override_bytes.unwrap_or(limit);
        let (start, duration) = range(&self.range)
            .ok_or("Use a positive range up to 30 seconds, such as 0:02-0:08.")?;
        let name = self.name.trim();
        if name.is_empty()
            || name.len() > 100
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        {
            return Err("Give the new GIF a short name without an extension.".into());
        }
        if self.caption.len() > 120 || self.caption.contains('\0') {
            return Err("Use a caption up to 120 UTF-8 bytes.".into());
        }
        let download = self
            .source
            .contains("://")
            .then(|| remote::Download::load(&self.source, stop))
            .transpose()?;
        let source = download
            .as_ref()
            .map_or_else(|| Path::new(&self.source), remote::Download::path);
        if !source.is_absolute()
            || !source
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024 * 1024)
        {
            return Err("Select an absolute local file up to 64 MiB.".into());
        }
        let kind = match source
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "gif" => "gif",
            "mov" | "mp4" | "m4v" => "mov",
            "webm" | "mkv" => "matroska",
            _ => return Err("Choose GIF, MP4, MOV or WebM.".into()),
        };
        if kind == "gif" && self.caption.is_empty() && self.range.trim().is_empty() {
            let mut bytes = Vec::new();
            fs::File::open(source)
                .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
                .map_err(|_| "Cannot read GIF.")?;
            if bytes.len() <= limit
                && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"))
            {
                if stop.load(Ordering::Relaxed) {
                    return Err(STOP.into());
                }
                return import(&root, name, &bytes, "", &self.source);
            }
        }
        let source = source
            .canonicalize()
            .map_err(|_| "Cannot locate local file.")?;
        let work = Work::new()?;
        let overlay = if self.caption.is_empty() {
            ""
        } else {
            crate::save(&work.0.join("caption.txt"), &self.caption)
                .map_err(|_| "Cannot stage caption.")?;
            ",drawtext=textfile=caption.txt:expansion=none:fontcolor=white:fontsize=h/12:bordercolor=black:borderw=2:x=(w-tw)/2:y=h-th-h/12"
        };
        for (width, fps) in [(480, 15), (360, 12), (240, 10), (160, 8)] {
            let filter = format!(
                "fps={fps},scale='min({width},iw)':-2:flags=lanczos{overlay},split[a][b];[a]palettegen=max_colors=192[p];[b][p]paletteuse=dither=bayer"
            );
            let mut cmd = Command::new(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            });
            cmd.current_dir(&work.0)
                .args([
                    "-v",
                    "error",
                    "-nostdin",
                    "-threads",
                    "1",
                    "-filter_complex_threads",
                    "1",
                    "-protocol_whitelist",
                    "file",
                    "-max_pixels",
                    "16777216",
                    "-ss",
                    &format!("{}.{:03}", start / 1000, start % 1000),
                    "-t",
                    &format!("{}.{:03}", duration / 1000, duration % 1000),
                    "-f",
                    kind,
                    "-i",
                ])
                .arg(&source)
                .args([
                    "-an",
                    "-sn",
                    "-dn",
                    "-filter_complex",
                    &filter,
                    "-loop",
                    "0",
                    "-f",
                    "gif",
                    "pipe:1",
                ]);
            let data = checked(&mut cmd, None, 16 * 1024 * 1024, stop, 30)?;
            if stop.load(Ordering::Relaxed) {
                return Err(STOP.into());
            }
            if data.len() <= limit && data.starts_with(b"GIF89a") {
                return import(&root, name, &data, &self.caption, &self.source);
            }
        }
        Err("No GIF met the size target. Try a shorter clip.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_library_index_and_unchanged_import() {
        let temp = super::super::tests::Temp::new();
        let root = temp.0.join("config/gifs");
        fs::create_dir_all(root.join("gifs")).unwrap();
        fs::write(root.join("gifs/Demo.GIF"), "old").unwrap();
        let data = b"GIF89a synthetic";
        import(&root, "demo", data, "Hello\tworld", "").unwrap();
        let clip = Clip {
            source: root.join("gifs/demo-2.gif").to_string_lossy().into_owned(),
            name: "demo".into(),
            ..Default::default()
        };
        clip.convert(&temp.0, &Cancel::default()).unwrap();
        assert_eq!(fs::read(root.join("gifs/demo-3.gif")).unwrap(), data);
        assert_eq!(
            fs::read_to_string(root.join("gifs.tsv")).unwrap(),
            "file\ttags\tsource\ngifs/demo-2.gif\thello world\t\ngifs/demo-3.gif\t\t\n"
        );
        assert_eq!(fs::read(root.join("gifs/Demo.GIF")).unwrap(), b"old");
    }
    #[test]
    fn post_provenance_drops_query_and_fragment() {
        let temp = super::super::tests::Temp::new();
        let root = temp.0.join("config/gifs");
        fs::create_dir_all(root.join("gifs")).unwrap();
        import(
            &root,
            "sample",
            b"GIF89a synthetic",
            "A Caption",
            "https://twitter.com/example/status/42/video/2?share=test#ignored",
        )
        .unwrap();
        let row = fs::read_to_string(root.join("gifs.tsv")).unwrap();
        assert!(row.ends_with("https://x.com/example/status/42/video/2\n"));
        assert!(!row.contains("share"));
    }
    #[test]
    fn cli_generated_name_and_limits() {
        let temp = super::super::tests::Temp::new();
        let input = temp.0.join("A test.clip.gif");
        fs::write(&input, b"GIF89a synthetic").unwrap();
        let mut args = vec![
            input.to_string_lossy().to_string(),
            "--max-kb".into(),
            "65".into(),
        ];
        let first = gif_cli(&temp.0, &args).unwrap();
        let second = gif_cli(&temp.0, &args).unwrap();
        assert!(first.ends_with("A test-clip.gif"));
        assert!(second.ends_with("A test-clip-2.gif"));
        assert_eq!(fs::read(second).unwrap(), b"GIF89a synthetic");
        args[2] = "63".into();
        assert!(gif_cli(&temp.0, &args).is_err());
        assert!(gif_cli(&temp.0, &["https://example.test/movie".into()]).is_err());
    }
    #[test]
    fn pasted_media_grammar() {
        let source = std::env::temp_dir().join("sample clip.mov");
        let q = format!("\"{}\" 0:02-0:04 Demo caption", source.display());
        let c = Clip::parse(&q).unwrap();
        assert_eq!(c.name, "sample clip");
        assert_eq!(c.range, "0:02-0:04");
        assert_eq!(c.caption, "Demo caption");
        let post = Clip::parse("https://x.com/test/status/42 3- Hello").unwrap();
        assert_eq!(post.name, "42");
        assert_eq!(post.caption, "Hello");
    }
    #[test]
    fn ranges_and_non_overwrite() {
        assert_eq!(range("1:03.5-1:06"), Some((63500, 2500)));
        assert_eq!(range("3-"), Some((3000, 30000)));
        for bad in ["3-2", "-5", "0-31", "3.-4", "2-2"] {
            assert_eq!(range(bad), None)
        }
        let temp = super::super::tests::Temp::new();
        output(&temp.0, "test", b"old").unwrap();
        assert!(output(&temp.0, "test", b"new").is_err());
        assert_eq!(fs::read(temp.0.join("test.gif")).unwrap(), b"old");
    }
    #[test]
    #[ignore = "requires FFmpeg with drawtext"]
    fn synthetic_clip() {
        let temp = super::super::tests::Temp::new();
        let source = temp.0.join("input.gif");
        let data = checked(
            Command::new("ffmpeg").args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=96x64:d=1",
                "-filter_threads",
                "1",
                "-f",
                "gif",
                "pipe:1",
            ]),
            None,
            65536,
            &Cancel::default(),
            10,
        )
        .unwrap();
        fs::write(&source, data).unwrap();
        let clip = Clip {
            source: source.to_string_lossy().into_owned(),
            name: "synthetic".into(),
            range: "0-0.5".into(),
            caption: "A: 100%".into(),
        };
        clip.convert(&temp.0, &Cancel::default()).unwrap();
        let library = gifs(&temp.0).unwrap();
        assert_eq!(library[0].name, "synthetic");
        assert_eq!(
            thumbnail(&library[0].path, &Cancel::default())
                .unwrap()
                .len(),
            FRAME
        );
        assert!(
            !preview(&library[0].path, &Cancel::default())
                .unwrap()
                .is_empty()
        );
    }
}
