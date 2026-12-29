//! Preview-first migration from local launcher exports. No script evaluation.
use serde_json::{Value, json};
use std::{collections::HashSet, fs, io::Read, path::Path};

const MAX: usize = 1024 * 1024;
type Res<T> = Result<T, String>;

fn entities(mut s: &str) -> Res<String> {
    let mut out = String::new();
    while let Some((left, right)) = s.split_once('&') {
        out.push_str(left);
        let (name, tail) = right.split_once(';').ok_or("invalid XML reference")?;
        let c = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "apos" => '\'',
            "quot" => '"',
            _ => {
                let code = if let Some(hex) = name.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    name.strip_prefix('#').and_then(|v| v.parse().ok())
                };
                code.and_then(char::from_u32)
                    .filter(|&c| c != '\0')
                    .ok_or("invalid XML character")?
            }
        };
        out.push(c);
        s = tail;
    }
    out.push_str(s);
    Ok(out)
}

struct Plist<'a>(&'a str);
impl Plist<'_> {
    fn eat(&mut self, tag: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(tail) = self.0.strip_prefix(tag) {
            self.0 = tail;
            true
        } else {
            false
        }
    }
    fn string(&mut self, tag: &str) -> Res<String> {
        let (v, tail) = self.0.split_once(tag).ok_or("unclosed plist element")?;
        if v.contains('<') {
            return Err("unexpected markup in scalar".into());
        }
        self.0 = tail;
        entities(v)
    }
    fn value(&mut self, depth: usize) -> Res<Value> {
        if depth > 24 {
            return Err("excessive plist nesting".into());
        }
        if self.eat("<array>") {
            let mut items = Vec::new();
            while !self.eat("</array>") {
                items.push(self.value(depth + 1)?);
            }
            Ok(Value::Array(items))
        } else if self.eat("<dict>") {
            let mut map = serde_json::Map::new();
            while !self.eat("</dict>") {
                if !self.eat("<key>") {
                    return Err("expected plist key".into());
                }
                let key = self.string("</key>")?;
                if map.insert(key, self.value(depth + 1)?).is_some() {
                    return Err("duplicate plist key".into());
                }
            }
            Ok(Value::Object(map))
        } else if self.eat("<string>") {
            Ok(Value::String(self.string("</string>")?))
        } else if self.eat("<string/>") {
            Ok(Value::String(String::new()))
        } else if self.eat("<integer>") {
            self.string("</integer>")?
                .trim()
                .parse::<i64>()
                .map(Value::from)
                .map_err(|_| "invalid plist integer".into())
        } else if self.eat("<true/>") || self.eat("<true />") {
            Ok(Value::Bool(true))
        } else if self.eat("<false/>") || self.eat("<false />") {
            Ok(Value::Bool(false))
        } else {
            Err("unsupported plist value".into())
        }
    }
}

fn parse(raw: &str) -> Res<Value> {
    if raw.len() > MAX || raw.contains('\0') {
        return Err("expected UTF-8 export up to 1 MiB".into());
    }
    let raw = raw.trim_start_matches('\u{feff}').trim_start();
    if !raw.starts_with('<') {
        return serde_json::from_str(raw).map_err(|_| "invalid JSON export".into());
    }
    let mut p = Plist(raw);
    if p.eat("<?xml ") {
        p.0 = p.0.split_once("?>").ok_or("invalid XML declaration")?.1;
    }
    if p.eat("<!DOCTYPE plist") {
        let (decl, tail) = p.0.split_once('>').ok_or("invalid plist declaration")?;
        if decl.contains(['[', '<', ']']) {
            return Err("XML entities and subsets are unsupported".into());
        }
        p.0 = tail;
    }
    if !p.eat("<plist>") && !p.eat("<plist version=\"1.0\">") {
        return Err("expected XML plist".into());
    }
    let value = p.value(0)?;
    if !p.eat("</plist>") || !p.0.trim().is_empty() {
        return Err("unexpected trailing XML".into());
    }
    Ok(value)
}

fn read(path: &Path, budget: &mut usize) -> Res<Value> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("expected a regular export file".into());
    }
    let mut raw = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(*budget as u64 + 1).read_to_string(&mut raw))
        .map_err(|_| "cannot read UTF-8 export")?;
    *budget = budget
        .checked_sub(raw.len())
        .ok_or("export exceeds 1 MiB")?;
    parse(&raw)
}

fn rows(path: &Path) -> Res<Vec<Value>> {
    let mut budget = MAX;
    if path.is_dir() {
        let info = path.join("info.plist");
        let metadata = if info.exists() {
            read(&info, &mut budget)?
        } else {
            json!({})
        };
        let affix = |name: &str| match metadata.get(name) {
            Some(v) => v.as_str().ok_or("invalid Alfred affix"),
            None => Ok(""),
        };
        let prefix = affix("snippetkeywordprefix")?;
        let suffix = affix("snippetkeywordsuffix")?;
        if prefix.len() + suffix.len() > 128 {
            return Err("oversized Alfred affix".into());
        }
        let mut files = Vec::new();
        for entry in fs::read_dir(path).map_err(|_| "cannot open Alfred directory")? {
            let file = entry.map_err(|_| "cannot enumerate collection")?.path();
            if file.extension().is_some_and(|s| s == "json") {
                files.push(file);
            }
            if files.len() > 4096 {
                return Err("too many collection files".into());
            }
        }
        files.sort();
        let mut items = Vec::new();
        for file in files {
            let mut row = read(&file, &mut budget)?;
            let Some(obj) = row.get_mut("alfredsnippet") else {
                items.push(Value::Null);
                continue;
            };
            if let Some(k) = obj
                .get("keyword")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                let merged = format!("{prefix}{k}{suffix}");
                obj["keyword"] = Value::String(merged);
            }
            items.push(row);
        }
        return Ok(items);
    }
    match read(path, &mut budget)? {
        Value::Array(a) => Ok(a),
        Value::Object(mut m) => {
            let mut out = Vec::new();
            let mut wrapped = false;
            for key in [
                "snippets",
                "quicklinks",
                "quickLinks",
                "NSUserReplacementItems",
            ] {
                if let Some(v) = m.remove(key) {
                    wrapped = true;
                    let Value::Array(mut a) = v else {
                        return Err("expected array in export wrapper".into());
                    };
                    out.append(&mut a);
                }
            }
            if !wrapped {
                out.push(Value::Object(m));
            }
            Ok(out)
        }
        _ => Err("expected export object or array".into()),
    }
}

struct Entry {
    link: bool,
    key: String,
    title: String,
    value: String,
}

fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let mut found = None;
    for key in keys {
        if let Some(value) = v.get(*key).filter(|v| !v.is_null()) {
            if found.is_some() {
                return None;
            }
            found = Some(value.as_str()?);
        }
    }
    Some(found.unwrap_or_default())
}
fn entry(v: &Value) -> Option<Entry> {
    let obj = v.get("alfredsnippet").unwrap_or(v);
    if !matches!(obj.get("on"), None | Some(Value::Bool(true)))
        && obj.get("on")?.as_i64() != Some(1)
    {
        return None;
    }
    let mut key = field(obj, &["keyword", "alias", "shortcut", "replace"])?.to_owned();
    match obj.get("dontautoexpand") {
        Some(Value::Bool(true)) => key.clear(),
        Some(Value::Bool(false)) | None => {}
        _ => return None,
    }
    let text = field(obj, &["text", "content", "snippet", "phrase", "with"])?;
    let target = field(obj, &["link", "url"])?;
    if text.trim().is_empty() == target.trim().is_empty() {
        return None;
    }
    let title = field(obj, &["name", "title"])?.trim();
    let title = if title.is_empty() {
        key.clone()
    } else {
        title.to_owned()
    };
    if title.is_empty()
        || title.chars().any(char::is_control)
        || key.starts_with(['#', '-'])
        || key.contains(char::is_whitespace)
        || key.chars().any(char::is_control)
        || key.encode_utf16().count() > 32
    {
        return None;
    }
    let link = !target.is_empty();
    let value = if link {
        if !field(obj, &["openWith"])?.is_empty() {
            return None;
        }
        let url = target.replace("{Query}", "{query}");
        let parsed = url::Url::parse(&url).ok()?;
        if !matches!(parsed.scheme(), "https" | "http")
            || !parsed.has_host()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || url.chars().any(char::is_control)
            || url.replace("{query}", "").contains(['{', '}'])
        {
            return None;
        }
        if key.is_empty() {
            key = title
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(24)
                .collect::<String>()
                .to_ascii_lowercase();
        }
        if key.is_empty() {
            return None;
        }
        url
    } else {
        if text.contains('\0') {
            return None;
        }
        let mut rest = text;
        while let Some((_, tail)) = rest.split_once('{') {
            let (tag, end) = tail.split_once('}')?;
            if !matches!(tag, "date" | "day" | "time") && !tag.starts_with("argument name=\"") {
                return None;
            }
            rest = end;
        }
        text.to_owned()
    };
    Some(Entry {
        link,
        key,
        title,
        value,
    })
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}
fn current(path: &Path) -> Res<String> {
    match fs::read_to_string(path) {
        Ok(raw) => Ok(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err("cannot read target collection".into()),
    }
}

pub fn cli(args: &[String], config: &Path) -> Res<String> {
    let (file, apply) = match args {
        [path] => (path, false),
        [path, flag] if flag == "--apply" || flag == "--dry-run" => (path, flag == "--apply"),
        _ => return Err("expected import FILE [--apply]".into()),
    };
    let items = rows(Path::new(file))?;
    if items.is_empty() || items.len() > 4096 {
        return Err("expected 1 to 4096 entries".into());
    }
    let _lock = if apply {
        crate::private_dir(config).map_err(|_| "cannot create configuration directory")?;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(config.join("productivity.lock"))
            .map_err(|_| "cannot open collection lock")?;
        file.lock().map_err(|_| "cannot lock collections")?;
        Some(file)
    } else {
        None
    };
    let paths = [config.join("snippets.tsv"), config.join("quicklinks.tsv")];
    let mut raw = [current(&paths[0])?, current(&paths[1])?];
    let mut keys = HashSet::new();
    let mut titles = HashSet::new();
    for (link, entries) in [
        (false, crate::productivity::snippets(config)),
        (true, crate::productivity::quicklinks(config)),
    ] {
        for (k, t, _) in entries {
            keys.insert((link, k.to_lowercase()));
            titles.insert((link, t.to_lowercase()));
        }
    }
    for line in raw[1].lines() {
        if let Some(removed) = line.strip_prefix('-') {
            keys.insert((true, removed.trim().to_lowercase()));
        }
    }
    let mut accepted = Vec::new();
    let mut changed = [false; 2];
    let mut skipped = Vec::new();
    for (n, row) in items.iter().enumerate() {
        let Some(e) = entry(row) else {
            skipped.push(json!({"row":n+1,"reason":"unsupported or ambiguous"}));
            continue;
        };
        let k = (e.link, e.key.to_lowercase());
        let t = (e.link, e.title.to_lowercase());
        if (!e.key.is_empty() && keys.contains(&k)) || titles.contains(&t) {
            skipped.push(json!({"row":n+1,"reason":"keyword or title conflict"}));
            continue;
        }
        keys.insert(k);
        titles.insert(t);
        let i = usize::from(e.link);
        changed[i] = true;
        let output = &mut raw[i];
        if !e.link && output.is_empty() {
            output.push_str("SWITCHBLADE_SNIPPETS_V1\n");
        }
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        if e.link {
            output.push_str(&format!("{}\t{}\t{}\tglobe\n", e.key, e.title, e.value));
        } else {
            output.push_str(&format!(
                "{}\t{}\ttext.quote\t{}\n",
                escape(&e.key),
                escape(&e.title),
                escape(&e.value)
            ));
        }
        accepted.push(json!({"row":n+1,"kind":if e.link{"quicklink"}else{"snippet"},"title":e.title,"keyword":e.key}));
    }
    if apply {
        for i in 0..2 {
            if changed[i] {
                crate::save(&paths[i], &raw[i])
                    .map_err(|_| "could not save collection, review targets before retrying")?;
            }
        }
    }
    Ok(json!({"applied":apply,"accepted":accepted,"skipped":skipped}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_plist_subset() {
        let xml = r#"<?xml version="1.0"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><array><dict><key>phrase</key><string>Now &amp; &#x2603;</string>
<key>shortcut</key><string>omw</string></dict></array></plist>"#;
        assert_eq!(entry(&parse(xml).unwrap()[0]).unwrap().value, "Now & ☃");
        assert!(parse("<!DOCTYPE plist [ ]><plist><string/></plist>").is_err());
        assert!(parse("<plist><string>&other;</string></plist>").is_err());
        assert!(
            parse("<plist><dict><key>a</key><true/><key>a</key><false/></dict></plist>").is_err()
        );
        assert!(parse(&format!("<plist>{}", "<dict><key>n</key>".repeat(100))).is_err());
        assert!(entry(&json!({"replace":"off","with":"text","on":0})).is_none());
    }
    #[test]
    fn preview_append_and_repeat() {
        let dir = std::env::temp_dir().join(format!("silex-import-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("config");
        let path = dir.join("export.json");
        fs::write(
            &path,
            r#"{"snippets":[
            {"keyword":";hello","name":"Hello","text":"Hi\nthere"},
            {"keyword":" ;bad","name":"Bad","text":"Never"},
            {"keyword":";HELLO","name":"Duplicate","text":"Never"},
            {"name":"Mixed","text":"Ambiguous","link":"https://example.org"}],
            "quickLinks":[{"name":"Lookup Example","link":"https://example.org/q={Query}"},
            {"name":"Blocked","url":"file:///private"}]}"#,
        )
        .unwrap();
        let mut args = vec![path.to_string_lossy().into_owned()];
        let summary =
            |a: &[String]| serde_json::from_str::<Value>(&cli(a, &config).unwrap()).unwrap();
        assert_eq!(summary(&args)["accepted"].as_array().unwrap().len(), 2);
        assert!(!config.exists());
        args.push("--apply".into());
        assert_eq!(summary(&args)["skipped"].as_array().unwrap().len(), 4);
        assert_eq!(crate::productivity::snippets(&config)[0].2, "Hi\nthere");
        assert!(
            crate::productivity::quicklinks(&config)
                .iter()
                .any(|(k, _, v)| k == "lookupexample" && v.ends_with("{query}"))
        );
        assert_eq!(summary(&args)["accepted"], json!([]));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn collection_affixes_and_disabled_expansion() {
        let dir = std::env::temp_dir().join(format!("silex-alfred-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("info.plist"),"<plist><dict><key>snippetkeywordprefix</key><string>;</string><key>snippetkeywordsuffix</key><string>!</string></dict></plist>").unwrap();
        for n in 0..2 {
            fs::write(dir.join(format!("{n}.json")),json!({"alfredsnippet":{"name":"Greeting","keyword":"hey","snippet":"Hi","dontautoexpand":n==1}}).to_string()).unwrap();
        }
        let items = rows(&dir).unwrap();
        assert_eq!(entry(&items[0]).unwrap().key, ";hey!");
        assert_eq!(entry(&items[1]).unwrap().key, "");
        fs::remove_dir_all(dir).unwrap();
    }
}
