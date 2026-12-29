//! Explicit media import. Parsing the input and showing a review are offline.
use super::*;

const LIMIT: usize = 64 * 1024 * 1024;
pub(super) enum Source {
    File(Url, String),
    Post(String, usize),
}
pub(super) fn extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(ext.as_str(), "gif" | "mp4" | "m4v" | "mov" | "webm" | "mkv").then_some(ext)
}
fn url(text: &str) -> Option<Url> {
    if text.len() > 2048 || text.chars().any(char::is_control) {
        return None;
    }
    let mut value = Url::parse(text).ok()?;
    if value.scheme() != "https"
        || value.port().is_some()
        || !value.username().is_empty()
        || value.password().is_some()
    {
        return None;
    }
    let domain = value.domain()?;
    if !domain.contains('.')
        || domain.ends_with('.')
        || [".local", ".localhost", ".internal", ".lan", ".home"]
            .iter()
            .any(|s| domain.ends_with(s))
    {
        return None;
    }
    value.set_fragment(None);
    Some(value)
}
pub(super) fn parse(text: &str) -> Option<Source> {
    let value = url(text)?;
    let domain = value
        .domain()?
        .trim_start_matches("www.")
        .trim_start_matches("mobile.");
    if matches!(
        domain,
        "twitter.com"
            | "x.com"
            | "fxtwitter.com"
            | "vxtwitter.com"
            | "fixupx.com"
            | "fixvx.com"
            | "twittpr.com"
    ) {
        let parts = value
            .path()
            .trim_matches('/')
            .split('/')
            .collect::<Vec<_>>();
        let [user, "status", id, tail @ ..] = parts.as_slice() else {
            return None;
        };
        if !(1..=32).contains(&user.len())
            || !user.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !(1..=24).contains(&id.len())
            || !id.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let index = match tail {
            [] => 0,
            ["video", i] => i.parse::<usize>().ok()?.checked_sub(1)?,
            _ => return None,
        };
        return Some(Source::Post(
            format!("https://api.fxtwitter.com/{user}/status/{id}"),
            index,
        ));
    }
    if value.query().is_some() {
        return None;
    }
    let ext = extension(Path::new(value.path()))?;
    Some(Source::File(value, ext))
}
fn resolve(data: &Value, index: usize) -> Option<(Url, String)> {
    if data.get("code").is_some_and(|v| v != 200) {
        return None;
    }
    let media = &data["tweet"]["media"];
    let entry = media["all"]
        .as_array()
        .or_else(|| media["videos"].as_array())?
        .iter()
        .filter(|m| matches!(m["type"].as_str(), Some("gif" | "video")))
        .nth(index)?;
    let target = url(entry["url"].as_str()?)?;
    if target.domain() != Some("video.twimg.com") {
        return None;
    }
    let ext = extension(Path::new(target.path()))?;
    Some((target, ext))
}
fn fetch(url: &Url, stop: &Cancel) -> Res<Vec<u8>> {
    let mut cmd = transport(url.as_str())?;
    cmd.args([
        "--proto",
        "=https",
        "--max-filesize",
        &LIMIT.to_string(),
        "--write-out",
        "\n%{http_code}",
        "--url",
        url.as_str(),
    ]);
    let mut body = checked(&mut cmd, None, LIMIT + 4, stop, 47)?;
    if !body.ends_with(b"\n200") {
        return Err("Media request failed.".into());
    }
    body.truncate(body.len() - 4);
    Ok(body)
}
pub(super) struct Download {
    path: PathBuf,
    _work: Work,
}
impl Drop for Download {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
impl Download {
    pub(super) fn load(source: &str, stop: &Cancel) -> Res<Self> {
        Self::with(source, |u| http(u, None, stop), |u| fetch(u, stop))
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    fn with(
        source: &str,
        post: impl FnOnce(&str) -> Res<Value>,
        media: impl FnOnce(&Url) -> Res<Vec<u8>>,
    ) -> Res<Self> {
        let (target, ext) = match parse(source).ok_or(
            "Use an HTTPS media URL without credentials or query parameters, or a public X post.",
        )? {
            Source::File(u, ext) => (u, ext),
            Source::Post(u, n) => {
                resolve(&post(&u)?, n).ok_or("No matching public video or GIF in this post.")?
            }
        };
        let bytes = media(&target)?;
        if bytes.is_empty() || bytes.len() > LIMIT {
            return Err("Expected a media file up to 64 MiB.".into());
        }
        let work = Work::new()?;
        let path = work.0.join(format!("download.{ext}"));
        let file = Self { path, _work: work };
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.write(true)
            .create_new(true)
            .open(&file.path)
            .and_then(|mut f| f.write_all(&bytes))
            .map_err(|_| "Cannot stage the media file.")?;
        Ok(file)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_second_video_ignores_photos_and_cleans_up() {
        let item=Download::with("https://x.com/example/status/123/video/2?share=test",|api|{
            assert_eq!(api,"https://api.fxtwitter.com/example/status/123");
            Ok(json!({"code":200,"tweet":{"media":{"all":[{"type":"photo"},{"type":"gif","url":"https://video.twimg.com/demo.mp4"},{"type":"video","url":"https://video.twimg.com/example.mp4?tag=1"}]}}}))
        },|u|{assert_eq!(u.path(),"/example.mp4");Ok(b"synthetic".to_vec())}).unwrap();
        let path = item.path().to_owned();
        assert_eq!(fs::read(&path).unwrap(), b"synthetic");
        drop(item);
        assert!(!path.exists());
    }
    #[test]
    fn direct_sources_and_malformed_responses() {
        let direct = Download::with(
            "https://example.test/demo.gif",
            |_| unreachable!(),
            |_| Ok(b"GIF89a fixture".to_vec()),
        )
        .unwrap();
        assert_eq!(direct.path().extension().unwrap(), "gif");
        for raw in [
            "http://example.test/a.mp4",
            "https://example.test/a.mp4?key=1",
            "https://127.0.0.1/demo.gif",
            "https://localhost/demo.gif",
            "https://u@example.test/demo.gif",
            "https://x.com/sample/status/12/video/0",
            "https://example.test/file.exe",
        ] {
            assert!(parse(raw).is_none());
        }
        assert!(Download::with("https://x.com/user/status/32",|_|Ok(json!({"tweet":{"media":{"videos":[{"type":"video","url":"https://example.test/test.mp4"}]}}})),|_|unreachable!()).is_err());
    }
}
