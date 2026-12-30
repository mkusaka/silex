//! Preview-first migration from local launcher exports. No script evaluation.
use serde_json::{Value, json};
#[path = "migration/alfred.rs"]
mod alfred;
#[path = "migration/control.rs"]
mod control;
#[path = "migration/diagnostics.rs"]
mod diagnostics;
#[path = "migration/templates.rs"]
mod templates;
pub use control::check_control_args;
pub(crate) use control::import;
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

const INVALID_XML_FLAG: &str = "Invalid 'on' flag in plist";
struct Plist<'a>(&'a str);
impl Plist<'_> {
    // Skip comments only between elements. Scalars do not allow nested markup.
    fn skip_space(&mut self) -> bool {
        loop {
            self.0 = self.0.trim_start();
            let Some(start) = self.0.strip_prefix("<!--") else {
                return true;
            };
            let Some((comment, tail)) = start.split_once("-->") else {
                return false;
            };
            if comment.contains("--") || comment.ends_with('-') {
                return false;
            }
            self.0 = tail;
        }
    }
    fn eat(&mut self, tag: &str) -> bool {
        if !self.skip_space() {
            return false;
        }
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
    fn enabled(&mut self) -> Res<Value> {
        let flag = if self.eat("<integer>") {
            match self.string("</integer>")?.trim() {
                "0" => false,
                "1" => true,
                _ => return Err(INVALID_XML_FLAG.into()),
            }
        } else if self.eat("<true/>") || self.eat("<true />") {
            true
        } else if self.eat("<false/>") || self.eat("<false />") {
            false
        } else {
            return Err(INVALID_XML_FLAG.into());
        };
        Ok(Value::Bool(flag))
    }
    fn value(&mut self, depth: usize) -> Res<Value> {
        if depth > 24 {
            return Err("excessive plist nesting".into());
        }
        if self.eat("<array/>") || self.eat("<array />") {
            Ok(json!([]))
        } else if self.eat("<dict/>") || self.eat("<dict />") {
            Ok(json!({}))
        } else if self.eat("<array>") {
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
                let value = if key == "on" {
                    self.enabled()?
                } else {
                    self.value(depth + 1)?
                };
                if map.insert(key, value).is_some() {
                    return Err("duplicate plist key".into());
                }
            }
            Ok(Value::Object(map))
        } else if self.eat("<string>") {
            Ok(Value::String(self.string("</string>")?))
        } else if self.eat("<string/>") || self.eat("<string />") {
            Ok(Value::String(String::new()))
        } else if self.eat("<data>") {
            self.string("</data>")?;
            Ok(Value::Null)
        } else if self.eat("<data/>") || self.eat("<data />") {
            Ok(Value::Null)
        } else if self.eat("<date>") {
            self.string("</date>")?;
            Ok(Value::Null)
        } else if self.eat("<real>") {
            let number = self
                .string("</real>")?
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or("invalid plist real")?;
            Ok(Value::from(number))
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
    if !p.eat("<plist>") && !p.eat("<plist version=\"1.0\">") && !p.eat("<plist version='1.0'>") {
        return Err("expected XML plist".into());
    }
    let value = p.value(0)?;
    if !p.eat("</plist>") || !p.skip_space() || !p.0.is_empty() {
        return Err("unexpected trailing XML".into());
    }
    Ok(value)
}

const MAX_ROWS: usize = 2000;
fn column(name: &str) -> &'static str {
    match name.trim().to_ascii_lowercase().as_str() {
        "name" | "title" | "label" => "name",
        "keyword" | "trigger" | "shortcut" | "abbreviation" | "abbr" | "alias" => "keyword",
        "text" | "content" | "body" | "snippet" | "replace" | "replacement" | "phrase"
        | "value" | "expansion" | "plaintext" | "plain_text" | "with" => "text",
        "url" | "link" | "href" => "url",
        "app" | "openwith" | "open_with" | "open with" | "browser" => "openWith",
        _ => "",
    }
}

fn table(raw: &str, sep: char, header_required: bool) -> Res<Value> {
    table_rows(raw, sep, header_required, false)
}

fn table_rows(raw: &str, sep: char, header_required: bool, control: bool) -> Res<Value> {
    let mut header = false;
    let mut cols = Vec::new();
    let mut rows = Vec::new();
    let mut chars = raw.chars().peekable();
    while chars.peek().is_some() {
        let quoted = chars.peek() == Some(&'"');
        let mut row = Vec::new();
        loop {
            if row.len() == 64 {
                return Err("too many table columns".into());
            }
            let mut field = String::new();
            if chars.next_if_eq(&'"').is_some() {
                loop {
                    let c = chars.next().ok_or("unclosed quoted cell")?;
                    if c == '"' && chars.next_if_eq(&'"').is_none() {
                        break;
                    }
                    field.push(c);
                }
            } else {
                while let Some(c) = chars.next_if(|&c| c != sep && c != '\n') {
                    if c == '"' {
                        return Err("quote in unquoted cell".into());
                    }
                    field.push(c)
                }
            }
            row.push(field);
            match chars.next() {
                Some('\n') | None => break,
                Some(c) if c == sep => (),
                _ => return Err("unexpected text after closing quote".into()),
            }
        }
        if row.len() == 1
            && if control {
                !quoted && row[0].is_empty()
            } else {
                row[0].trim().is_empty()
            }
        {
            continue;
        }
        if cols.is_empty() {
            cols = row.iter().map(|s| column(s)).collect();
            let mut roles = HashSet::new();
            if (cols.contains(&"text") || cols.contains(&"url"))
                && (cols.contains(&"keyword")
                    || cols.contains(&"name")
                    || (cols.contains(&"text") && cols.contains(&"url")))
            {
                header = true;
                for column in &mut cols {
                    if !column.is_empty() && !roles.insert(*column) {
                        if !control {
                            return Err("ambiguous table header".into());
                        }
                        // The control importer selects the first column of each kind.
                        *column = "";
                    }
                }
                continue;
            }
            if header_required || row.len() != 2 {
                return Err("expected header or two columns in a CSV or TSV file".into());
            }
            cols = vec!["keyword", "text"];
        }
        if rows.len() >= MAX_ROWS {
            return Err("too many table rows".into());
        }
        let number = rows.len() + 1 + usize::from(header);
        if control && !header && row.len() != 2 {
            rows.push(json!({"name":format!("Row {number}"), "migration_skip":"Expected 2 columns (keyword,text)"}));
            continue;
        }
        if !control && row.len() > cols.len() {
            rows.push(Value::Null);
            continue;
        }
        let mut obj = serde_json::Map::new();
        if control {
            obj.insert("row_number".into(), json!(number));
        }
        for (&key, val) in cols.iter().zip(row) {
            if !key.is_empty() {
                obj.insert(key.into(), Value::String(val));
            }
        }
        rows.push(Value::Object(obj));
    }
    Ok(Value::Array(rows))
}

fn te_entry(row: &Value) -> Option<Value> {
    if row
        .get("snippetType")
        .is_some_and(|s| s.as_i64() != Some(0))
    {
        return None;
    }
    let mut rest = row["plainText"].as_str()?;
    let mut text = String::new();
    while let Some((left, right)) = rest.split_once('%') {
        text.push_str(left);
        if let Some(tail) = right.strip_prefix('%') {
            text.push('%');
            rest = tail
        } else if let Some(tail) = right.strip_prefix('|') {
            text.push_str("{cursor}");
            rest = tail
        } else if let Some(tail) = right.strip_prefix("clipboard") {
            text.push_str("{clipboard}");
            rest = tail
        } else if ["fill", "snippet:", "key:", "script:"]
            .iter()
            .any(|m| right.starts_with(m))
        {
            return None;
        } else {
            text.push('%');
            rest = right
        }
    }
    text.push_str(rest);
    Some(json!({"text":text,"keyword":row["abbreviation"],"name":row["label"]}))
}

// Parse only the data-bearing subset of Espanso. A match that needs YAML
// anchors, forms, scripts or computed variables is rejected as a whole.
fn scalar(s: &str) -> Option<String> {
    let s = s.trim();
    if s.starts_with('"') {
        let mut values = serde_json::Deserializer::from_str(s).into_iter::<String>();
        let value = values.next()?.ok()?;
        let rest = s[values.byte_offset()..].trim();
        return (rest.is_empty() || rest.starts_with('#')).then_some(value);
    }
    if let Some(mut tail) = s.strip_prefix('\'') {
        let mut out = String::new();
        loop {
            let (head, rest) = tail.split_once('\'')?;
            out.push_str(head);
            if let Some(next) = rest.strip_prefix('\'') {
                out.push('\'');
                tail = next;
            } else {
                return (rest.trim().is_empty() || rest.trim().starts_with('#')).then_some(out);
            }
        }
    }
    let s = s
        .split_once(" #")
        .map_or(s, |(before, _)| before)
        .trim_end();
    (!s.is_empty() && !s.starts_with(['&', '*', '!', '#', '[', '{', '|', '>']))
        .then(|| s.to_owned())
}
fn inline_list(s: &str) -> Option<Vec<String>> {
    let inner = s.strip_prefix('[')?.strip_suffix(']')?;
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut values = Vec::new();
    for (i, c) in inner.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if q == c {
                quote = None
            } else if q == '"' && c == '\\' {
                escaped = true
            }
        } else if matches!(c, '\'' | '"') {
            quote = Some(c)
        } else if c == ',' {
            values.push(scalar(&inner[start..i])?);
            start = i + 1;
        }
    }
    if quote.is_some() {
        return None;
    }
    values.push(scalar(&inner[start..])?);
    Some(values)
}
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}
fn blank(s: &str) -> bool {
    s.trim().is_empty() || s.trim_start().starts_with('#')
}

fn block(lines: &[&str], mode: &str) -> Option<String> {
    let base = indent(lines.iter().find(|s| !s.trim().is_empty())?);
    let mut result = String::new();
    let mut extra = false;
    let mut gaps = 0;
    for &line in lines {
        if line.trim().is_empty() {
            gaps += 1;
            continue;
        }
        if indent(line) < base {
            return None;
        }
        let text = &line[base..];
        let fold = mode.starts_with('>') && !result.is_empty() && !extra && !text.starts_with(' ');
        if fold && gaps == 1 {
            result.push(' ')
        } else {
            result.extend(std::iter::repeat_n('\n', gaps - usize::from(fold)))
        }
        result.push_str(text);
        extra = text.starts_with(' ');
        gaps = 1;
    }
    if mode.ends_with('+') {
        result.extend(std::iter::repeat_n('\n', gaps))
    } else if !mode.ends_with('-') {
        result.push('\n')
    }
    Some(result)
}

fn yaml_match(lines: &[&str]) -> Option<(Vec<String>, String, String)> {
    let level = indent(lines[0]) + 2;
    let mut keys = Vec::new();
    let mut body = None;
    let mut label = String::new();
    let mut seen = HashSet::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if blank(line) {
            i += 1;
            continue;
        }
        if i != 0 && indent(line) != level {
            return None;
        }
        let field = if i == 0 {
            line.trim_start().strip_prefix("- ")?
        } else {
            line.trim_start()
        };
        let (key, value) = field.split_once(':')?;
        let value = value.trim();
        if !seen.insert(key) {
            return None;
        }
        i += 1;
        match key {
            "label" => label = scalar(value)?,
            "trigger" if keys.is_empty() => keys.push(scalar(value)?),
            "triggers" if keys.is_empty() && !value.is_empty() => keys = inline_list(value)?,
            "triggers" if keys.is_empty() => {
                while i < lines.len() && (blank(lines[i]) || indent(lines[i]) > level) {
                    if !blank(lines[i]) {
                        keys.push(scalar(lines[i].trim_start().strip_prefix("- ")?)?)
                    }
                    i += 1;
                }
            }
            "replace" if matches!(value, "|" | "|+" | "|-" | ">" | ">+" | ">-") => {
                let start = i;
                while i < lines.len() && (lines[i].trim().is_empty() || indent(lines[i]) > level) {
                    i += 1
                }
                body = Some(block(&lines[start..i], value)?)
            }
            "replace" => body = Some(scalar(value)?),
            "vars" if value == "[]" => (),
            "word" | "left_word" | "right_word" | "propagate_case"
                if matches!(value, "false" | "true") => {}
            _ => return None,
        }
    }
    if keys.is_empty() || keys.iter().any(String::is_empty) {
        return None;
    }
    let text = body?
        .replace("$|$", "{cursor}")
        .replace("{{clipboard}}", "{clipboard}")
        .replace("{{date}}", "{date}")
        .replace("{{time}}", "{time}");
    Some((keys, label, text))
}
fn espanso(raw: &str) -> Res<Value> {
    let lines = raw.lines().collect::<Vec<_>>();
    if lines
        .iter()
        .any(|line| line.trim_start_matches(' ').starts_with('\t'))
    {
        return Err("tab indentation in YAML".into());
    }
    let header = lines
        .iter()
        .position(|s| s.starts_with("matches:"))
        .ok_or("expected matches in Espanso export")?;
    let value = lines[header]["matches:".len()..]
        .split('#')
        .next()
        .unwrap_or_default()
        .trim();
    if value == "[]" {
        return Ok(json!([]));
    }
    if !value.is_empty() {
        return Err("expected Espanso list".into());
    }
    let mut i = header + 1;
    while i < lines.len() && blank(lines[i]) {
        i += 1
    }
    let mut rows = Vec::new();
    let mut remaining = MAX;
    let Some(first) = lines.get(i) else {
        return Ok(json!([]));
    };
    let base = indent(first);
    while i < lines.len() {
        if indent(lines[i]) != base || !lines[i].trim_start().starts_with("- ") {
            break;
        }
        let start = i;
        i += 1;
        while i < lines.len() && (blank(lines[i]) || indent(lines[i]) > base) {
            i += 1
        }
        if rows.len() >= MAX_ROWS {
            return Err("too many Espanso matches".into());
        }
        if let Some((keys, label, text)) = yaml_match(&lines[start..i]) {
            if keys.len() + rows.len() > MAX_ROWS {
                return Err("too many Espanso triggers".into());
            }
            let multiple = keys.len() > 1;
            for key in keys {
                remaining = remaining
                    .checked_sub(label.len() + text.len() + key.len())
                    .ok_or("expanded YAML exceeds 1 MiB")?;
                let title = if multiple && !label.is_empty() {
                    format!("{label} ({key})")
                } else {
                    label.clone()
                };
                rows.push(json!({"keyword":key,"name":title,"text":text}));
            }
        } else {
            rows.push(diagnostics::espanso(&lines[start..i]))
        }
    }
    Ok(Value::Array(rows))
}

fn decode(raw: &str, path: &Path, format: &str) -> Res<Value> {
    if raw.contains('\0') || raw.len() > MAX {
        return Err("expected UTF-8 export up to 1 MiB".into());
    }
    let normalized = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let raw = normalized.as_str();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let format = if format == "auto" {
        match ext.as_str() {
            "yml" | "yaml" | "csv" | "tsv" | "textexpander" | "json" => ext.as_str(),
            _ if raw.trim_start().starts_with(['<', '{', '[']) => "auto",
            _ if raw.lines().any(|s| s.starts_with("matches:")) => "espanso",
            _ => "table-header",
        }
    } else {
        format
    };
    match format {
        "espanso" | "yaml" | "yml" => espanso(raw),
        "csv" | "tsv" | "table-header" => {
            let first = raw
                .lines()
                .find(|s| !s.trim().is_empty())
                .unwrap_or_default();
            let sep = if format == "tsv"
                || (first.contains('\t') && (ext == "tsv" || !first.contains(',')))
            {
                '\t'
            } else {
                ','
            };
            table(raw, sep, format == "table-header")
        }
        "auto" | "json" | "raycast" | "alfred" | "macos-plist" | "macos" | "plist"
        | "textexpander" | "te" => {
            let te = matches!(format, "textexpander" | "te");
            if te && !raw.trim_start().starts_with('<') {
                return Err("expected TextExpander XML plist".into());
            }
            if matches!(format, "json" | "raycast" | "alfred") && raw.trim_start().starts_with('<')
            {
                return Err("expected JSON".into());
            }
            let value = parse(raw)?;
            let modern = value.get("snippetPlists");
            let legacy = value.get("snippetsTE2");
            if modern.is_some() && legacy.is_some() {
                return Err("ambiguous TextExpander collections".into());
            }
            if let Some(items) = modern.or(legacy) {
                let list = items.as_array().ok_or("expected TextExpander array")?;
                if list.len() > MAX_ROWS {
                    return Err("too many TextExpander snippets".into());
                }
                return Ok(Value::Array(
                    list.iter()
                        .map(|v| te_entry(v).unwrap_or_else(|| diagnostics::text_expander(v)))
                        .collect(),
                ));
            }
            if te {
                return Err("missing TextExpander snippets".into());
            }
            Ok(value)
        }
        _ => Err("unknown import format".into()),
    }
}

fn read(path: &Path, budget: &mut usize, format: &str) -> Res<Value> {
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
    decode(&raw, path, format)
}

fn rows(path: &Path, format: &str) -> Res<Vec<Value>> {
    let mut budget = MAX;
    if path.is_dir() {
        if !matches!(format, "alfred" | "auto") {
            return Err("directories require Alfred format".into());
        }
        let info = path.join("info.plist");
        let metadata = if info.exists() {
            read(&info, &mut budget, "plist")?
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
            let mut row = read(&file, &mut budget, "json")?;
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
    if matches!(format, "auto" | "alfred") && path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        let mut file = fs::File::open(path).map_err(|_| "cannot open export")?;
        let mut signature = [0; 4];
        if file.read_exact(&mut signature).is_ok() && signature == *b"PK\x03\x04" {
            let mut bytes = signature.to_vec();
            file.take((alfred::ARCHIVE_LIMIT - 3) as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| "cannot read archive")?;
            return alfred::archive(&bytes)
                .ok_or_else(|| "invalid or oversized Alfred archive".into());
        }
    }
    flatten(read(path, &mut budget, format)?)
}

fn flatten(value: Value) -> Res<Vec<Value>> {
    match value {
        Value::Array(a) => Ok(a),
        Value::Object(mut m) => {
            let mut out = Vec::new();
            let mut wrapped = false;
            for key in [
                "snippets",
                "quicklinks",
                "quickLinks",
                "NSUserReplacementItems",
                "NSUserDictionaryReplacementItems",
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
    parse_entry(v, false)
}

fn parse_entry(v: &Value, control: bool) -> Option<Entry> {
    let obj = v.get("alfredsnippet").unwrap_or(v);
    if !matches!(obj.get("on"), None | Some(Value::Bool(true) | Value::Null))
        && !obj.get("on")?.as_f64().is_some_and(|n| n != 0.0)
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
        || key.starts_with('#')
        || (target.is_empty() && key.is_empty() && title.starts_with('#'))
        || key.contains(' ')
        || ((!control || !target.is_empty())
            && (key.starts_with('-') || key.contains(char::is_whitespace)))
        || key.chars().any(char::is_control)
        || key.len() > 128
        || (!control && key.encode_utf16().count() > 32)
    {
        return None;
    }
    let link = !target.is_empty();
    let value = if link {
        if !field(obj, &["openWith"])?.is_empty() {
            return None;
        }
        let url = templates::quicklink(target)?;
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
        let normalized = text.replace("{datetime}", "{date} {time}");
        crate::productivity::import_template(&normalized).ok()?;
        normalized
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

struct CollectionLock(fs::File);
impl Drop for CollectionLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub fn cli(args: &[String], config: &Path) -> Res<String> {
    let usage = "expected import FILE [--format FORMAT] [--dry-run|--apply]";
    let mut it = args.iter();
    let mut file = None;
    let mut apply = None;
    let mut format = None;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--apply" | "--dry-run" if apply.is_none() => apply = Some(arg == "--apply"),
            "--format" if format.is_none() => {
                format = Some(it.next().ok_or(usage)?.trim().to_ascii_lowercase())
            }
            path if !path.starts_with("--") && file.is_none() => file = Some(path),
            _ => return Err(usage.into()),
        }
    }
    let apply = apply.unwrap_or(false);
    let items = rows(
        Path::new(file.ok_or(usage)?),
        format.as_deref().unwrap_or("auto"),
    )?;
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
        Some(CollectionLock(file))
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
        assert_eq!(parse("<!-- head --><plist version='1.0'><array><!-- item --><string>  text</string></array></plist><!-- end -->").unwrap(), json!(["  text"]));
        for malformed in [
            "<plist><!--unclosed<string/></plist>",
            "<plist><string>x<!-- comment -->y</string></plist>",
            "<plist><array/></plist><!-- bad -- comment -->",
        ] {
            assert!(parse(malformed).is_err());
        }
        assert!(parse("<!DOCTYPE plist [ ]><plist><string/></plist>").is_err());
        assert!(parse("<plist><string>&other;</string></plist>").is_err());
        assert!(
            parse("<plist><dict><key>a</key><true/><key>a</key><false/></dict></plist>").is_err()
        );
        assert!(parse(&format!("<plist>{}", "<dict><key>n</key>".repeat(100))).is_err());
        assert!(entry(&json!({"replace":"off","with":"text","on":0})).is_none());
        for bad in [
            "<integer>2</integer>",
            "<integer>01</integer>",
            "<real>1</real>",
            "<string>1</string>",
        ] {
            assert_eq!(
                parse(&format!("<plist><dict><key>on</key>{bad}</dict></plist>")).unwrap_err(),
                INVALID_XML_FLAG
            );
        }
        assert!(parse("<plist><real>NaN</real></plist>").is_err());
        assert!(parse("<plist><real>1e9999</real></plist>").is_err());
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
        let items = rows(&dir, "auto").unwrap();
        assert_eq!(entry(&items[0]).unwrap().key, ";hey!");
        assert_eq!(entry(&items[1]).unwrap().key, "");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tables_support_quoted_lines_and_reject_ambiguous_cells() {
        let csv = "\u{feff}Name,Trigger,Body,URL\r\n\"Test, one\",;q,\"A \"\"quote\"\"\r\nand newline\",\r\nSearch,ex,,https://example.org/?q={Query}\r\nBoth,b,text,https://example.org/\nBare,x,\"=1+1\",\n";
        let rows = decode(csv, Path::new("export"), "auto").unwrap();
        assert_eq!(entry(&rows[0]).unwrap().value, "A \"quote\"\nand newline");
        assert_eq!(
            entry(&rows[1]).unwrap().value,
            "https://example.org/?q={query}"
        );
        assert!(entry(&rows[2]).is_none());
        assert_eq!(entry(&rows[3]).unwrap().value, "=1+1");
        let tsv = "abbreviation\tcontent\tlabel\n;ty\tThanks\tGreeting";
        assert_eq!(
            entry(&decode(tsv, Path::new("e.tsv"), "auto").unwrap()[0])
                .unwrap()
                .key,
            ";ty"
        );
        let pairs = table("text,hello\nx,\"two, cells\"\nz,y,x", ',', false).unwrap();
        assert_eq!(entry(&pairs[1]).unwrap().value, "two, cells");
        assert!(entry(&pairs[2]).is_none());
        for raw in [
            "a,b,c",
            "a,\"unclosed",
            "a,\"x\"y",
            "a,invalid\"cell",
            "keyword,body,value",
        ] {
            assert!(table(raw, ',', false).is_err())
        }
        assert!(table(&"a,b\n".repeat(MAX_ROWS + 1), ',', false).is_err());
        assert!(table(&"a,".repeat(64), ',', false).is_err());
    }

    #[test]
    fn espanso_safe_multitrigger_and_blocks() {
        let raw = r#"---
global_vars:
  - name: ignored
matches:
  - trigger: :hi # comment
    label: Greeting
    replace: "Hello $|$ {{clipboard}} {{date}} {{time}}\u00e9"
  - triggers: [':ty', ":thanks"]
    label: Thanks
    replace: 'It''s fine # literal'
  - triggers:
      - :one
      - :two
    replace: |-
      line one
      line two
  - trigger: :fold
    replace: >-
      header
      line

      next

        example

      end
  - trigger: :keep
    replace: |+
      final

"#;
        let rows = decode(raw, Path::new("export"), "auto").unwrap();
        let values = rows
            .as_array()
            .unwrap()
            .iter()
            .map(|row| entry(row).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 7);
        assert_eq!(values[0].value, "Hello {cursor} {clipboard} {date} {time}é");
        assert_eq!(values[1].title, "Thanks (:ty)");
        assert_eq!(values[2].value, "It's fine # literal");
        assert_eq!(values[3].value, "line one\nline two");
        assert_eq!(values[4].key, ":two");
        assert_eq!(values[5].value, "header line\nnext\n\n  example\n\nend");
        assert_eq!(values[6].value, "final\n\n");
    }

    #[test]
    fn espanso_unsafe_or_expensive_entries_are_rejected() {
        let rows=espanso("matches:\n- trigger: :yes\n  replace: ok\n  vars: []\n- trigger: :a\n  replace: ok\n  script: no\n- trigger: :b\n  replace: *alias\n- trigger: :c\n  replace: '{{unsupported}}'\n- trigger: :d\n  replace: foo\n  vars:\n    - type: shell\n").unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 5);
        assert_eq!(rows.as_array().unwrap().iter().filter_map(entry).count(), 1);
        assert!(espanso("matches:\n\t- trigger: no").is_err());
        assert!(
            espanso(&format!(
                "matches:\n- triggers: [a,b,c]\n  replace: {}",
                "x".repeat(MAX / 2)
            ))
            .is_err()
        );
    }

    #[test]
    fn text_expander_plain_only() {
        for key in ["snippetPlists", "snippetsTE2"] {
            let xml = format!(
                "<plist><dict><key>{key}</key><array><dict><key>abbreviation</key><string>;ok</string><key>plainText</key><string>Best %| 100%% %clipboard</string><key>snippetType</key><integer>0</integer></dict><dict><key>abbreviation</key><string>;no</string><key>plainText</key><string>script</string><key>snippetType</key><integer>3</integer></dict></array></dict></plist>"
            );
            let rows = decode(&xml, Path::new("a.plist"), "auto").unwrap();
            assert_eq!(
                entry(&rows[0]).unwrap().value,
                "Best {cursor} 100% {clipboard}"
            );
            assert!(entry(&rows[1]).is_none());
        }
        assert!(te_entry(&json!({"plainText":"%filltext:name=X%"})).is_none());
        assert!(decode("<plist><array/></plist>", Path::new("x"), "te").is_err());
    }

    #[test]
    fn override_dry_run_append_and_conflicts() {
        let dir = std::env::temp_dir().join(format!("silex-format-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("config");
        let file = dir.join("table.json");
        fs::write(&file, ";hello,Hello there\n;HELLO,Other").unwrap();
        let mut args = vec![file.to_string_lossy().into_owned()];
        assert!(cli(&args, &config).is_err());
        args.extend(["--format".into(), "CSV".into(), "--dry-run".into()]);
        let report = cli(&args, &config).unwrap();
        assert!(!report.contains("Hello there"));
        assert!(report.contains("keyword or title conflict"));
        assert!(!config.exists());
        args[3] = "--apply".into();
        cli(&args, &config).unwrap();
        cli(&args, &config).unwrap();
        assert_eq!(crate::productivity::snippets(&config).len(), 1);
        args.push("--dry-run".into());
        assert!(cli(&args, &config).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
