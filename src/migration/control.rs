//! Protocol import defaults to append. The standalone and desktop paths default to preview.
use super::{MAX, MAX_ROWS, Path, Read, Res, Value, alfred, decode, flatten, fs, json};
use crate::productivity;
#[path = "detect.rs"]
mod detect;
#[path = "plan.rs"]
mod plan;

/// Validate the argument grammar before contacting a control socket or reading an export.
pub fn check_control_args(args: &[String]) -> Result<(), String> {
    options(args).map(|_| ())
}

fn options(args: &[String]) -> Res<(&Path, String, bool)> {
    let mut path = None;
    let mut format = None;
    let mut dry_run = None;
    let mut it = args.iter().map(String::as_str);
    while let Some(arg) = it.next() {
        match arg {
            "--dry-run" if dry_run != Some(false) => dry_run = Some(true),
            "--apply" if dry_run.is_none() => dry_run = Some(false),
            "--format" => {
                let value = it
                    .next()
                    .filter(|s| !s.trim().is_empty() && !s.starts_with('-'));
                format = Some(value.ok_or("missing format")?);
            }
            flag if flag.starts_with("--format=") => {
                let value = flag[9..].trim();
                if value.is_empty() {
                    return Err("missing format".into());
                }
                format = Some(value);
            }
            file if !file.is_empty() && !file.starts_with('-') && path.is_none() => {
                path = Some(Path::new(file))
            }
            _ => return Err("expected ctl import FILE [--format FORMAT] [--dry-run]".into()),
        }
    }
    let format = format.unwrap_or("auto").trim().to_ascii_lowercase();
    let format = match format.as_str() {
        "yaml" | "yml" => "espanso",
        "tsv" => "csv",
        "plist" | "macos" => "macos-plist",
        "te" => "textexpander",
        "auto" | "json" | "alfred" | "raycast" | "espanso" | "csv" | "macos-plist"
        | "textexpander" => &format,
        _ => return Err("unknown import format".into()),
    };
    Ok((
        path.ok_or("path is required")?,
        format.into(),
        dry_run.unwrap_or(false),
    ))
}

fn load(path: &Path, format: &str) -> Res<(String, Vec<Value>)> {
    let meta = path
        .symlink_metadata()
        .map_err(|_| "import file not found")?;
    if meta.is_symlink() {
        return Err("import path must be a regular file, not a symlink".into());
    }
    if !meta.is_file() {
        return Err("import path must be a regular file".into());
    }
    if meta.len() > alfred::ARCHIVE_LIMIT as u64 {
        return Err("import file exceeds 8 MiB limit".into());
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|file| {
            file.take(alfred::ARCHIVE_LIMIT as u64 + 1)
                .read_to_end(&mut data)
        })
        .map_err(|_| "could not read import file")?;
    if data.len() > alfred::ARCHIVE_LIMIT {
        return Err("import file exceeds 8 MiB limit".into());
    }
    if data.is_empty() {
        return Err("import file is empty".into());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let archive = matches!(ext.as_str(), "alfredsnippets" | "zip")
        || data.starts_with(b"PK\x03\x04")
        || data.starts_with(b"PK\x05\x06");
    if archive && matches!(format, "auto" | "alfred") {
        return Ok((
            "alfred".into(),
            alfred::archive(&data)
                .ok_or("Couldn't read Alfred archive. Check its format and size.")?,
        ));
    }
    if data.starts_with(b"bplist00") {
        return Err(detect::BINARY.into());
    }
    if data.len() > MAX {
        return Err("Choose an export file up to 1 MiB".into());
    }
    if data.contains(&0) {
        return Err("Import file contains NUL bytes (binary formats are not supported)".into());
    }
    let raw = std::str::from_utf8(&data).map_err(|_| "Import file is not valid UTF-8")?;
    if matches!(format, "auto" | "alfred")
        && let Some(lines) = raw.strip_prefix("ALFRED\n")
    {
        let mut rows = Vec::new();
        for line in lines.lines().filter(|line| !line.is_empty()) {
            if rows.len() == MAX_ROWS {
                return Err("Choose at most 2,000 entries".into());
            }
            // The line stream carries exactly one snippet per non-empty line.
            let item = serde_json::from_str(line)
                .ok()
                .and_then(|v| flatten(v).ok())
                .filter(|rows| rows.len() == 1)
                .and_then(|mut rows| rows.pop())
                .filter(|item| {
                    let obj = item.get("alfredsnippet").unwrap_or(item);
                    obj.get("link").is_none() && obj.get("url").is_none()
                });
            rows.push(item.unwrap_or(Value::Null));
        }
        return Ok(("alfred".into(), rows));
    }
    let (resolved, value) = detect::text(raw, path, &ext, format)?;
    let items = batch(value, resolved)?;
    if items.len() > MAX_ROWS {
        return Err("Choose at most 2,000 entries".into());
    }
    Ok((resolved.into(), items))
}

// Keep typed wrappers separate. A URL under snippets must not become a
// Quicklink and a body under quicklinks must not become a snippet.
fn batch(mut value: Value, format: &str) -> Res<Vec<Value>> {
    if matches!(format, "json" | "raycast" | "alfred")
        && let Some(map) = value.as_object_mut()
    {
        if map.len() > 64
            || ["snippets", "quicklinks"]
                .iter()
                .any(|key| map.get(*key).is_some_and(|v| !v.is_array()))
        {
            return Ok(Vec::new());
        }
        if ![
            "snippets",
            "quicklinks",
            "alfredsnippet",
            "text",
            "content",
            "snippet",
            "link",
            "url",
        ]
        .iter()
        .any(|k| map.contains_key(*k))
        {
            return Ok(Vec::new());
        }
        map.remove("quickLinks");
        map.remove("NSUserReplacementItems");
        map.remove("NSUserDictionaryReplacementItems");
        for (key, link) in [("snippets", false), ("quicklinks", true)] {
            if let Some(items) = map.get_mut(key).and_then(Value::as_array_mut) {
                for item in items {
                    let url = item
                        .get("link")
                        .or_else(|| item.get("url"))
                        .is_some_and(Value::is_string);
                    if link != url {
                        *item = Value::Null;
                    }
                }
            }
        }
    }
    flatten(value)
}

fn existing(path: &Path) -> Res<Option<String>> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() <= 8 << 20 => fs::read_to_string(path)
            .map(Some)
            .map_err(|_| "cannot read collection".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err("cannot read collection".into()),
    }
}

fn persist(path: &Path, before: Option<&str>, after: &str) -> Res<()> {
    if existing(path)?.as_deref() != before {
        return Err("collection changed during import".into());
    }
    crate::save(path, after).map_err(|_| "could not save collection".into())
}

pub(crate) fn import(args: &[String], config: &Path) -> Res<Value> {
    let (path, requested, preview) = options(args)?;
    let (format, items) = load(path, &requested)?;
    let _lock = (!preview && !items.is_empty())
        .then(|| productivity::lock(config))
        .transpose()?;
    let snippets = config.join("snippets.tsv");
    let links = config.join("quicklinks.tsv");
    let prev_s = existing(&snippets)?;
    let prev_l = existing(&links)?;
    let mut plan = plan::Plan::new(
        prev_s
            .clone()
            .unwrap_or_else(productivity::initial_snippets),
        prev_l.clone().unwrap_or_default(),
    );
    for item in items {
        plan.add(item, &format);
    }
    if plan.links.len() > 8 << 20 || plan.snippets.len() > 8 << 20 {
        return Err("import would exceed collection size limit".into());
    }
    // Explicit JSON can carry macOS replacement records, but the wire
    // response still names the requested format.
    let reported = if requested == "json" { "json" } else { &format };
    let report = plan.receipt(reported, preview);
    if !preview {
        if plan.link_count > 0 {
            persist(&links, prev_l.as_deref(), &plan.links)?;
        }
        if plan.snippet_count > 0
            && let Err(error) = persist(&snippets, prev_s.as_deref(), &plan.snippets)
        {
            if plan.link_count > 0 {
                if existing(&links)?.as_deref() != Some(plan.links.as_str()) {
                    return Err("quicklinks changed before rollback".into());
                }
                let rollback = match prev_l {
                    Some(before) => crate::save(&links, &before),
                    None => fs::remove_file(&links),
                };
                rollback.map_err(|_| "could not restore quicklinks after failed import")?;
            }
            return Err(error);
        }
    }
    Ok(report)
}

#[test]
fn failed_second_write_restores_the_exact_original_quicklinks() {
    let root = std::env::temp_dir().join(format!("silex-rollback-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    let file = root.join("sample.json");
    let args = [file.to_str().unwrap().to_owned()];
    fs::write(
        &file,
        json!([
            {"keyword":";fixture","name":"Greeting","text":"Hello"},
            {"keyword":"fixture","name":"Example","url":"https://example.invalid/"}
        ])
        .to_string(),
    )
    .unwrap();
    let before = "# keep this comment\r\n";
    let links = root.join("quicklinks.tsv");
    let snippets = root.join("snippets.tsv");
    fs::write(&links, before).unwrap();
    // Reserve the save helper's temporary destination to simulate a failed
    // second write without depending on platform-specific ACL behavior.
    let blocked = snippets.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&blocked, "reserved").unwrap();
    assert!(import(&args, &root).is_err());
    assert_eq!(fs::read_to_string(&links).unwrap(), before);
    assert!(!snippets.exists());
    fs::remove_file(&links).unwrap();
    assert!(import(&args, &root).is_err());
    assert!(!links.exists());
    fs::remove_file(blocked).unwrap();
    assert_eq!(import(&args, &root).unwrap()["imported"], 2);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
mod detection_tests {
    use super::*;

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("silex-detect-{}", getrandom::u64().unwrap()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn preview(&self, name: &str, data: impl AsRef<[u8]>, format: &str) -> Res<Value> {
            let file = self.0.join(name);
            fs::write(&file, data).unwrap();
            import(
                &[
                    file.to_str().unwrap().into(),
                    "--dry-run".into(),
                    "--format".into(),
                    format.into(),
                ],
                &self.0.join("config"),
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn protocol_detection_precedes_flattening_and_keeps_diagnostics_bounded() {
        let fixture = Fixture::new();
        for (name, contents, issue) in [
            ("input.plist", "keyword,text\na,b", "Malformed XML plist"),
            (
                "input.plist",
                "<array></array>",
                "Expected a <plist> root element",
            ),
            (
                "input.plist",
                "<plist><dict/></plist>",
                "No macOS text replacements found in plist",
            ),
            ("input.textexpander", "not an export", "Malformed XML plist"),
            (
                "input.txt",
                "keyword,text\na,\"missing",
                "Malformed CSV: unclosed quoted field",
            ),
            (
                "input.csv",
                "keyword\ttext\na\tb",
                "CSV needs a recognized header row or 2 columns (keyword,text)",
            ),
            (
                "input.json",
                "null",
                "unrecognized or malformed import file",
            ),
            (
                "input.json",
                "[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]",
                "unrecognized or malformed import file",
            ),
        ] {
            assert_eq!(fixture.preview(name, contents, "auto").unwrap_err(), issue);
        }
        for input in ["bplist00\0", "\u{feff}bplist00example"] {
            assert_eq!(
                fixture.preview("input.plist", input, "auto").unwrap_err(),
                "Binary plist is not supported; convert to XML with plutil -convert xml1"
            );
        }
        assert!(!fixture.0.join("config").exists());
    }

    #[test]
    fn protocol_uses_first_header_occurrence_and_counts_unlabelled_rows() {
        let fixture = Fixture::new();
        let table = "keyword,trigger,text\nitem,other,content,extra\n , , \n";
        let plan = fixture.preview("test.csv", table, "auto").unwrap();
        assert_eq!(plan["imported"], 1);
        assert_eq!(plan["skipped"], 1);
        assert_eq!(
            plan["warnings"][0],
            "Skip   Row 3   ·   Missing text or URL"
        );
        let pairs = fixture
            .preview("test.tsv", "a\tHello\nb\tWorld\textra", "auto")
            .unwrap();
        assert_eq!(pairs["imported"], 1);
        assert_eq!(
            pairs["warnings"][0],
            "Skip   Row 2   ·   Expected 2 columns (keyword,text)"
        );
        let yaml = fixture
            .preview(
                "unknown",
                "\u{feff}matches:\n  - trigger: sample\n    replace: Hello\n",
                "auto",
            )
            .unwrap();
        assert_eq!(yaml["format"], "espanso");
        assert_eq!(yaml["imported"], 1);
        for input in ["{}", r#"{"snippets":"wrong"}"#, r#"{"unrelated":[{}]}"#] {
            let empty = fixture.preview("input.json", input, "auto").unwrap();
            assert_eq!(empty["imported"], 0);
            assert_eq!(empty["skipped"], 0);
        }
        let mac = r#"[{"shortcut":"fixture","phrase":"Hello"}]"#;
        for (requested, expected) in [("auto", "macos-plist"), ("json", "json")] {
            let plan = fixture.preview("input.json", mac, requested).unwrap();
            assert_eq!(plan["format"], expected);
            assert_eq!(plan["imported"], 1);
        }
        assert!(!fixture.0.join("config").exists());
    }
    #[test]
    fn repeated_flags_cannot_turn_a_preview_into_a_write() {
        let args = [
            "--dry-run",
            "--format=csv",
            "sample",
            "--format",
            "json",
            "--dry-run",
        ]
        .map(String::from);
        let (path, format, preview) = options(&args).unwrap();
        assert_eq!(path, Path::new("sample"));
        assert_eq!(format, "json");
        assert!(preview);
        for raw in [
            "sample --dry-run --apply",
            "sample --apply --dry-run",
            "sample --format=",
            "sample --format --dry-run",
        ] {
            let args = raw.split_whitespace().map(String::from).collect::<Vec<_>>();
            assert!(options(&args).is_err());
        }
    }

    #[test]
    fn explicit_replacement_format_honors_object_key_limits() {
        let fixture = Fixture::new();
        let valid = json!({"shortcut":"sample","phrase":"Hello"});
        let fields = (0..64)
            .map(|k| (k.to_string(), json!(k)))
            .collect::<serde_json::Map<_, _>>();
        let mut row = valid.clone();
        row.as_object_mut().unwrap().extend(fields.clone());
        let mut wrapper = Value::Object(fields);
        wrapper["NSUserReplacementItems"] = json!([valid]);
        let list = fixture
            .preview("sample.json", json!([row]).to_string(), "auto")
            .unwrap();
        assert_eq!(
            (list["imported"].as_u64(), list["skipped"].as_u64()),
            (Some(0), Some(1))
        );
        let plan = fixture
            .preview("sample.json", wrapper.to_string(), "auto")
            .unwrap();
        assert_eq!(plan["imported"], 0);
        assert_eq!(plan["skipped"], 0);
        let regular = fixture
            .preview("sample.json", json!([valid]).to_string(), "raycast")
            .unwrap();
        assert_eq!(regular["imported"], 0);
        assert_eq!(regular["skipped"], 1);
    }

    #[test]
    fn protocol_caps_regular_files_before_decoding() {
        let fixture = Fixture::new();
        let path = fixture.0.join("size.json");
        let mut exact = vec![b' '; MAX];
        exact[..2].copy_from_slice(b"[]");
        assert!(fixture.preview("size.json", exact, "auto").is_ok());
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(MAX as u64 + 1).unwrap();
        assert_eq!(
            load(&path, "auto").unwrap_err(),
            "Choose an export file up to 1 MiB"
        );
        file.set_len(alfred::ARCHIVE_LIMIT as u64 + 1).unwrap();
        assert_eq!(
            load(&path, "auto").unwrap_err(),
            "import file exceeds 8 MiB limit"
        );
        assert!(!fixture.0.join("config").exists());
    }
}
