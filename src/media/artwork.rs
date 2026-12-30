//! Decode a single bounded PNG to a small in-memory RGBA thumbnail.
use super::Artwork;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;

fn decode(bytes: &[u8]) -> Option<Arc<Artwork>> {
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (w, h) = (info.width as usize, info.height as usize);
    if info.animation_control.is_some() || w.max(h) > 4096 || w.min(h) == 0 || w * h > 4_000_000 {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size().filter(|&n| n <= 16_000_000)?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    if frame.bit_depth != png::BitDepth::Eight {
        return None;
    }
    reader.finish().ok()?;
    let channels = frame.color_type.samples();
    let longest = w.max(h);
    let thumb = |n: usize| (n * longest.min(128) / longest).max(1);
    let (width, height) = (thumb(w), thumb(h));
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let offset = (y * h / height * w + x * w / width) * channels;
            let pixel = match pixels.get(offset..offset + channels)? {
                [g] => [*g, *g, *g, 255],
                [g, a] => [*g, *g, *g, *a],
                [r, g, b] => [*r, *g, *b, 255],
                [r, g, b, a] => [*r, *g, *b, *a],
                _ => return None,
            };
            rgba.extend(pixel);
        }
    }
    Some(Arc::new(Artwork {
        width,
        height,
        rgba,
    }))
}

pub(super) fn embedded(data: &str) -> Option<Arc<Artwork>> {
    if data.len() > 48 * 1024 {
        return None;
    }
    decode(&STANDARD.decode(data).ok()?)
}

fn cache_file(uri: &str, root: &Path) -> Option<Arc<Artwork>> {
    if !root.is_absolute()
        || root.parent().is_none()
        || uri.len() > 2048
        || !uri.starts_with("file:///")
        || uri.contains(['?', '#', '\\'])
        || uri.chars().any(char::is_control)
    {
        return None;
    }
    let path = url::Url::parse(uri).ok()?.to_file_path().ok()?;
    if !path.starts_with(root)
        || !path.extension()?.to_str()?.eq_ignore_ascii_case("png")
        || path.to_str()?.chars().any(char::is_control)
        || path.canonicalize().ok()? != path
    {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    decode(&bytes)
}

pub(super) fn local(uri: &str) -> Option<Arc<Artwork>> {
    if let Some(data) = uri.strip_prefix("data:image/png;base64,") {
        return embedded(data);
    }
    if !uri.starts_with("file:///") {
        return None;
    }
    let root = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| Path::new(s).is_absolute())
        .map(std::path::PathBuf::from)
        .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?;
    cache_file(uri, &root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut image = png::Encoder::new(&mut bytes, 256, 128);
            image.set_color(png::ColorType::Rgba);
            image.set_depth(png::BitDepth::Eight);
            let mut writer = image.write_header().unwrap();
            writer
                .write_image_data(&[23, 61, 45, 127].repeat(256 * 128))
                .unwrap();
        }
        bytes
    }

    #[test]
    fn png_thumbnails_bound_dimensions_and_preserve_unmultiplied_alpha() {
        let bytes = sample();
        let data = STANDARD.encode(&bytes);
        let thumbnail = local(&format!("data:image/png;base64,{data}")).unwrap();
        assert_eq!((thumbnail.width, thumbnail.height), (128, 64));
        assert_eq!(thumbnail.rgba, [23, 61, 45, 127].repeat(128 * 64));
        assert!(decode(&bytes[..30]).is_none());
        assert!(embedded("not a PNG").is_none());
        assert!(embedded(&"A".repeat(49153)).is_none());
        let raw = serde_json::json!({"title":"Fixture","state":"playing","artwork":data});
        let parsed = super::super::provider::json(&raw.to_string(), 0).unwrap();
        assert_eq!(parsed.artwork.as_ref(), Some(&thumbnail));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn local_images_are_restricted_to_regular_cache_files() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "silex-media-fixture-{:016x}",
            getrandom::u64().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let cache = root.join("cache");
        std::fs::create_dir(&cache).unwrap();
        let path = cache.join("sample file.png");
        let outside = root.join("outside.png");
        let link = cache.join("link.png");
        std::fs::write(&path, sample()).unwrap();
        std::fs::write(&outside, sample()).unwrap();
        symlink(&outside, &link).unwrap();
        let uri = |path: &Path| url::Url::from_file_path(path).unwrap().to_string();
        let thumbnail = cache_file(&uri(&path), &cache);
        let rejected = [
            uri(&outside),
            uri(&link),
            format!("{}?bad", uri(&path)),
            "https://example.invalid/cover.png".into(),
            "file://remote.invalid/a.png".into(),
            "file:///proc/self/fd/1.png".into(),
        ]
        .iter()
        .all(|u| cache_file(u, &cache).is_none());
        std::fs::remove_dir_all(root).unwrap();
        assert!(thumbnail.is_some() && rejected);
    }
}
