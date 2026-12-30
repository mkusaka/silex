//! Protocol import defaults to append. The standalone and desktop paths default to preview.
use super::{MAX, MAX_ROWS, Path, Read, Res, Value, alfred, decode, flatten, fs, json};
use crate::productivity;
#[path = "plan.rs"]
mod plan;

fn options(args: &[String]) -> Res<(&Path, String, bool)> {
    let mut path = None;
    let mut format = None;
    let mut dry_run = None;
    let mut it = args.iter().map(String::as_str);
    while let Some(arg) = it.next() {
        match arg {
            "--dry-run" | "--apply" if dry_run.is_none() => dry_run = Some(arg == "--dry-run"),
            "--format" if format.is_none() => format = Some(it.next().ok_or("missing format")?),
            flag if flag.starts_with("--format=") && format.is_none() => format = Some(&flag[9..]),
            file if !file.starts_with('-') && path.is_none() => path = Some(Path::new(file)),
            _ => return Err("expected ctl import FILE [--format FORMAT] [--dry-run]".into()),
        }
    }
    let format = format.unwrap_or("auto").trim().to_ascii_lowercase();
    let format = match format.as_str() {
        "" => "auto",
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
        return Err(
            "Binary plist is not supported; convert to XML with plutil -convert xml1".into(),
        );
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
    // Only forward known diagnostics. Untrusted parser errors can contain export data.
    let table = format == "csv" || (format == "auto" && matches!(ext.as_str(), "csv" | "tsv"));
    let value = decode(raw, path, format).map_err(|issue| match issue.as_str() {
        "expected header or two columns in a CSV or TSV file" if table => {
            "CSV needs a recognized header row or 2 columns (keyword,text)"
        }
        "unclosed quoted cell" if table => "Malformed CSV: unclosed quoted field",
        "quote in unquoted cell" if table => "Malformed CSV: quote inside unquoted field",
        "unexpected text after closing quote" if table => {
            "Malformed CSV: unexpected character after closing quote"
        }
        super::INVALID_XML_FLAG => super::INVALID_XML_FLAG,
        "tab indentation in YAML" => "Invalid Espanso YAML: tab indentation is not supported",
        "expected matches in Espanso export" => "No top-level matches: list found in Espanso YAML",
        "expected Espanso list" => "Invalid Espanso YAML: expected a list under matches:",
        "missing TextExpander snippets" => {
            "No snippetPlists or snippetsTE2 array found in TextExpander plist"
        }
        "too many table rows"
        | "too many Espanso matches"
        | "too many Espanso triggers"
        | "too many TextExpander snippets" => "Choose at most 2,000 entries",
        _ => "unrecognized or malformed import file",
    })?;
    let first = value.as_array().and_then(|v| v.first()).unwrap_or(&value);
    let resolved = if format != "auto" {
        format
    } else if matches!(ext.as_str(), "csv" | "tsv") {
        "csv"
    } else if matches!(ext.as_str(), "yaml" | "yml")
        || raw.lines().any(|s| s.starts_with("matches:"))
    {
        "espanso"
    } else if ext == "textexpander"
        || raw.contains("<key>snippetPlists</key>")
        || raw.contains("<key>snippetsTE2</key>")
    {
        "textexpander"
    } else if first.get("alfredsnippet").is_some() {
        "alfred"
    } else if ext == "plist"
        || raw.trim_start().starts_with('<')
        || value.get("NSUserReplacementItems").is_some()
        || value.get("NSUserDictionaryReplacementItems").is_some()
        || first.get("shortcut").is_some() && first.get("phrase").is_some()
        || first.get("replace").is_some() && first.get("with").is_some()
    {
        "macos-plist"
    } else if ext == "rayconfig" {
        "raycast"
    } else if raw
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with(['{', '['])
    {
        "json"
    } else {
        "csv"
    };
    let items = batch(value, resolved)?;
    if items.len() > MAX_ROWS {
        return Err("Choose at most 2,000 entries".into());
    }
    Ok((resolved.into(), items))
}

// Keep typed wrappers separate. A URL under snippets must not become a
// Quicklink and a body under quicklinks must not become a snippet.
fn batch(mut value: Value, format: &str) -> Res<Vec<Value>> {
    if matches!(format, "json" | "raycast")
        && let Some(map) = value.as_object_mut()
    {
        for (key, link) in [
            ("snippets", false),
            ("quicklinks", true),
            ("quickLinks", true),
        ] {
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
    let report = plan.receipt(&format, preview);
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
