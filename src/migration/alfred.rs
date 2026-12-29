//! In-memory Alfred collections. Member names never become filesystem paths.
use super::{MAX, MAX_ROWS, Value, parse};
use std::collections::{BTreeMap, HashSet};

pub(super) const ARCHIVE_LIMIT: usize = 8 * MAX;
const MAX_INFO: usize = 65536;
const PREFIX: &str = "snippetkeywordprefix";
const SUFFIX: &str = "snippetkeywordsuffix";

fn short(raw: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(raw.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn long(raw: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn safe(name: &str) -> bool {
    name.len() <= 1024
        && !name.contains(['\\', ':'])
        && !name.contains(char::is_control)
        && name
            .strip_suffix('/')
            .unwrap_or(name)
            .split('/')
            .all(|s| !matches!(s, "" | "." | ".."))
}

fn contents(zip: &[u8], record: &[u8], name: &str, limit: usize) -> Option<Vec<u8>> {
    let flags = short(record, 8)?;
    let method = short(record, 10)?;
    let crc = long(record, 16)?;
    let packed = long(record, 20)?;
    let size = long(record, 24)?;
    let local = zip.get(long(record, 42)?..)?;
    if size > limit
        || flags & !0x080e != 0
        || long(local, 0)? != 0x04034b50
        || short(local, 6)? != flags
        || short(local, 8)? != method
        || (flags & 8 == 0 && local.get(14..26)? != record.get(16..28)?)
        || short(local, 26)? != name.len()
        || local.get(30..30 + name.len())? != name.as_bytes()
    {
        return None;
    }
    let start = 30 + name.len() + short(local, 28)?;
    let data = local.get(start..start.checked_add(packed)?)?;
    let bytes = match method {
        0 if size == packed => data.to_vec(),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, size).ok()?,
        _ => return None,
    };
    (bytes.len() == size && crc32fast::hash(&bytes) as usize == crc).then_some(bytes)
}

pub(super) fn archive(raw: &[u8]) -> Option<Vec<Value>> {
    if raw.len() > ARCHIVE_LIMIT {
        return None;
    }
    let end = (raw.len().saturating_sub(65557)..=raw.len().checked_sub(22)?)
        .rev()
        .find(|&i| {
            raw[i..].starts_with(b"PK\x05\x06") && short(raw, i + 20) == Some(raw.len() - i - 22)
        })?;
    let footer = raw.get(end..)?;
    let count = short(footer, 10)?;
    let offset = long(footer, 16)?;
    if !(1..=8192).contains(&count)
        || long(footer, 4)? != 0
        || short(footer, 8)? != count
        || offset.checked_add(long(footer, 12)?)? != end
    {
        return None;
    }
    let mut central = raw.get(offset..end)?;
    let zip = raw.get(..offset)?;
    let mut seen = HashSet::new();
    let mut files = BTreeMap::new();
    let mut remaining = 16 * MAX;
    let mut info = (String::new(), String::new());
    for _ in 0..count {
        let record = central;
        let name_len = short(record, 28)?;
        let name = std::str::from_utf8(record.get(46..46 + name_len)?).ok()?;
        central = record.get(46 + name_len + short(record, 30)? + short(record, 32)?..)?;
        if long(record, 0)? != 0x02014b50
            || short(record, 34)? != 0
            || !safe(name)
            || long(record, 38)? >> 28 == 10
        {
            return None;
        }
        remaining = remaining.checked_sub(long(record, 24)?)?;
        if name.contains('/') || name.starts_with("._") {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !seen.insert(lower.clone()) {
            return None;
        }
        if lower == "info.plist" {
            info = affixes(&contents(zip, record, name, MAX_INFO)?)?;
        } else if lower.ends_with(".json") {
            if files.len() >= MAX_ROWS {
                return None;
            }
            files.insert(name, record);
        }
    }
    if files.is_empty() || !central.is_empty() {
        return None;
    }
    let mut budget = 2 * MAX;
    let mut rows = Vec::new();
    for (name, record) in files {
        let bytes = contents(zip, record, name, MAX.min(budget))?;
        let text = std::str::from_utf8(&bytes)
            .ok()?
            .trim_start_matches('\u{feff}');
        let mut value: Value = serde_json::from_str(text).ok()?;
        let snippet = value.get_mut("alfredsnippet")?.as_object_mut()?;
        if let Some(Value::String(keyword)) = snippet.get_mut("keyword")
            && !keyword.is_empty()
        {
            *keyword = format!("{}{}{}", info.0, keyword, info.1);
        }
        budget = budget.checked_sub(value.to_string().len() + 1)?;
        rows.push(value);
    }
    Some(rows)
}

fn affixes(raw: &[u8]) -> Option<(String, String)> {
    let (prefix, suffix) = if raw.starts_with(b"bplist00") {
        binary_affixes(raw)?
    } else {
        let s = std::str::from_utf8(raw).ok()?;
        let value = parse(s).ok()?;
        let obj = value.as_object()?;
        let get = |key: &str| match obj.get(key) {
            Some(v) => Some(v.as_str()?.to_owned()),
            None => Some(String::new()),
        };
        (get(PREFIX)?, get(SUFFIX)?)
    };
    (prefix.len() + suffix.len() <= 256).then_some((prefix, suffix))
}

// Binary plist support is restricted to the two top-level string settings.
// Resolve direct references only. Nested objects are never traversed.
fn number(bytes: &[u8]) -> Option<usize> {
    if !(1..=8).contains(&bytes.len()) {
        return None;
    }
    bytes
        .iter()
        .try_fold(0usize, |n, &b| n.checked_mul(256)?.checked_add(b as usize))
}

fn object(raw: &[u8], tag: u8) -> Option<(usize, &[u8])> {
    if raw.first()? >> 4 != tag {
        return None;
    }
    let size = raw[0] & 15;
    if size != 15 {
        return Some((size as usize, &raw[1..]));
    }
    let marker = *raw.get(1)?;
    if !(16..=19).contains(&marker) {
        return None;
    }
    let end = 2 + (1 << (marker - 16));
    Some((number(raw.get(2..end)?)?, raw.get(end..)?))
}
fn plist_string(raw: &[u8]) -> Option<String> {
    let tag = raw.first()? >> 4;
    let (count, data) = object(raw, tag)?;
    if count > 256 {
        return None;
    }
    match tag {
        5 | 7 => Some(std::str::from_utf8(data.get(..count)?).ok()?.into()),
        6 => String::from_utf16(
            &data
                .get(..count * 2)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_be_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
        .ok(),
        _ => None,
    }
}
fn binary_affixes(raw: &[u8]) -> Option<(String, String)> {
    let end = raw.len().checked_sub(32)?;
    let trailer = &raw[end..];
    let width = trailer[6] as usize;
    let reference = trailer[7] as usize;
    let count = number(&trailer[8..16])?;
    let top = number(&trailer[16..24])?;
    let base = number(&trailer[24..])?;
    if !(1..=8).contains(&width) || !(1..=8).contains(&reference) || count > MAX_INFO || base < 8 {
        return None;
    }
    let table = raw.get(base..end)?;
    if table.len() != width * count {
        return None;
    }
    let get = |n: usize| {
        if n >= count {
            return None;
        }
        let offset = number(table.get(n * width..(n + 1) * width)?)?;
        if offset < 8 {
            return None;
        }
        raw.get(offset..base)
    };
    let (size, data) = object(get(top)?, 13)?;
    if size > 512 {
        return None;
    }
    let item =
        |i: usize| plist_string(get(number(data.get(i * reference..(i + 1) * reference)?)?)?);
    let mut prefix = None;
    let mut suffix = None;
    for i in 0..size {
        let target = match item(i)?.as_str() {
            PREFIX => &mut prefix,
            SUFFIX => &mut suffix,
            _ => continue,
        };
        if target.replace(item(size + i)?).is_some() {
            return None;
        }
    }
    Some((prefix.unwrap_or_default(), suffix.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put16(dst: &mut [u8], offset: usize, n: usize) {
        dst[offset..offset + 2].copy_from_slice(&(n as u16).to_le_bytes())
    }
    fn put32(dst: &mut [u8], offset: usize, n: usize) {
        dst[offset..offset + 4].copy_from_slice(&(n as u32).to_le_bytes())
    }
    fn sample(name: &str, duplicate: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut dir = Vec::new();
        let xml = b"<plist><dict><key>snippetkeywordprefix</key><string>;</string></dict></plist>";
        let snippet =
            br#"{"alfredsnippet":{"name":"Greeting","keyword":"hey","snippet":"hello"}} "#;
        for (file, method, raw) in [
            ("info.plist", 0, xml.as_slice()),
            (name, 8, snippet.as_slice()),
        ] {
            let data = if method == 8 {
                miniz_oxide::deflate::compress_to_vec(raw, 5)
            } else {
                raw.to_vec()
            };
            let mut local = [0; 30];
            put32(&mut local, 0, 0x04034b50);
            put16(&mut local, 4, 20);
            put16(&mut local, 8, method);
            put32(&mut local, 14, crc32fast::hash(raw) as usize);
            put32(&mut local, 18, data.len());
            put32(&mut local, 22, raw.len());
            put16(&mut local, 26, file.len());
            let mut central = [0; 46];
            put32(&mut central, 0, 0x02014b50);
            central[6..32].copy_from_slice(&local[4..]);
            put32(&mut central, 42, bytes.len());
            bytes.extend(local);
            bytes.extend(file.as_bytes());
            bytes.extend(data);
            for _ in 0..(1 + usize::from(duplicate && method == 8)) {
                dir.extend(central);
                dir.extend(file.as_bytes())
            }
        }
        let mut footer = [0; 22];
        put32(&mut footer, 0, 0x06054b50);
        for i in [8, 10] {
            put16(&mut footer, i, 2 + usize::from(duplicate))
        }
        put32(&mut footer, 12, dir.len());
        put32(&mut footer, 16, bytes.len());
        bytes.extend(dir);
        bytes.extend(footer);
        bytes
    }
    #[test]
    fn stored_and_deflated_members_preserve_affixes() {
        let bytes = sample("Greeting.JSON", false);
        let rows = archive(&bytes).unwrap();
        assert_eq!(rows[0]["alfredsnippet"]["keyword"], ";hey");
        for i in 0..bytes.len() {
            assert!(archive(&bytes[..i]).is_none())
        }
        let mut broken = bytes;
        broken[43] ^= 1;
        assert!(archive(&broken).is_none());
        for invalid in [
            "../bad.json",
            "/bad.json",
            "sub/file.json",
            "bad\\path.json",
            "C:bad.json",
        ] {
            assert!(archive(&sample(invalid, false)).is_none())
        }
        assert!(archive(&sample("a.json", true)).is_none());
    }
    #[test]
    fn binary_settings_support_utf16() {
        let mut data = b"bplist00\xd1\x01\x02\x5f\x10\x14snippetkeywordprefix\x61\x26\x03".to_vec();
        let size = data.len();
        data.extend([8, 11, 34]);
        data.extend([0, 0, 0, 0, 0, 0, 1, 1]);
        data.extend(3_u64.to_be_bytes());
        data.extend(0_u64.to_be_bytes());
        data.extend((size as u64).to_be_bytes());
        assert_eq!(affixes(&data), Some(("☃".to_owned(), String::new())));
        for i in 0..data.len() {
            assert!(affixes(&data[..i]).is_none())
        }
    }
    #[test]
    fn preview_apply_and_reimport_archive() {
        let dir = std::env::temp_dir().join(format!("silex-archive-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.alfredsnippets");
        let config = dir.join("config");
        std::fs::write(&path, sample("Hello.json", false)).unwrap();
        let mut args = vec![path.to_string_lossy().into_owned()];
        let preview = super::super::cli(&args, &config).unwrap();
        assert!(preview.contains(";hey") && !preview.contains("hello"));
        assert!(!config.exists());
        args.push("--apply".into());
        super::super::cli(&args, &config).unwrap();
        assert!(
            super::super::cli(&args, &config)
                .unwrap()
                .contains("keyword or title conflict")
        );
        assert_eq!(crate::productivity::snippets(&config)[0].2, "hello");
        assert!(!dir.join("Hello.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
