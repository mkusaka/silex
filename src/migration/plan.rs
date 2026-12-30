//! Plan against raw templates. Expanding dates or clipboard content before
//! comparison would make the same export produce different results over time.
use super::super::{Entry, escape, field, parse_entry};
use super::{Value, json, productivity};
use std::collections::HashMap;

pub(super) struct Plan {
    pub snippets: String,
    pub links: String,
    pub snippet_count: usize,
    pub link_count: usize,
    stored: [Vec<Value>; 2],
    keywords: [HashMap<String, usize>; 2],
    next_suffix: HashMap<String, usize>,
    skipped: usize,
    unsupported_special: usize,
    warnings: [Vec<String>; 3],
}

fn suggest(url: &str, name: &str) -> String {
    let slug = |s: &str| {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .take(14)
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let Ok(parsed) = url::Url::parse(url) else {
        return String::new();
    };
    let host = parsed.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<_> = host.split('.').collect();
    let root = match parts.as_slice() {
        ["docs" | "app" | "mail" | "news" | "m", second, _, ..] => *second,
        [first, ..] => *first,
        _ => "",
    };
    let segment = slug(
        parsed
            .path()
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default(),
    );
    if matches!(host, "github.com" | "linear.app" | "notion.so") && segment.len() >= 2 {
        return segment;
    }
    let base = if root.len() >= 2 {
        slug(root)
    } else {
        slug(name)
    };
    if base.len() < 2 { "link".into() } else { base }
}

fn append(raw: &mut String, line: &str) {
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    if !raw.is_empty() && !raw.ends_with('\n') {
        raw.push_str(eol);
    }
    raw.push_str(line);
    raw.push_str(eol);
}

impl Plan {
    pub fn new(snippets: String, links: String) -> Self {
        let stored = [
            productivity::records(&snippets, false),
            productivity::records(&links, true),
        ];
        let keywords = stored.each_ref().map(|rows| {
            rows.iter()
                .enumerate()
                .filter_map(|(i, r)| Some((r["keyword"].as_str()?.to_lowercase(), i)))
                .collect()
        });
        Self {
            stored,
            keywords,
            next_suffix: HashMap::new(),
            snippets,
            links,
            snippet_count: 0,
            link_count: 0,
            skipped: 0,
            unsupported_special: 0,
            warnings: Default::default(),
        }
    }
    fn skip(&mut self, group: usize, title: &str, reason: &str) {
        self.skipped += 1;
        if self.warnings[group].len() < 33
            && !title.is_empty()
            && title.len() <= 256
            && !title.chars().any(char::is_control)
        {
            self.warnings[group].push(format!("Skip   {title}   ·   {reason}"));
        }
    }
    pub fn add(&mut self, mut item: Value, format: &str) {
        if item.as_object().is_some_and(|map| map.len() > 64) {
            return self.skip(0, "", "");
        }
        if let Some(nested) = item.get_mut("alfredsnippet") {
            item = nested.take();
        } else if matches!(format, "json" | "raycast" | "alfred")
            && !["text", "content", "link", "url"]
                .iter()
                .any(|key| item.get(*key).is_some())
        {
            return self.skip(0, "", "");
        }
        if matches!(format, "espanso" | "textexpander" | "csv")
            && let Some(reason) = item["migration_skip"].as_str()
        {
            if item["migration_special"] == true {
                self.unsupported_special += 1;
            }
            return self.skip(0, item["name"].as_str().unwrap_or_default(), reason);
        }
        if matches!(format, "json" | "raycast")
            && let Some(fields) = item.as_object_mut()
        {
            for (primary, fallback) in [("name", "title"), ("text", "content"), ("link", "url")] {
                if fields.get(primary).is_some_and(|v| !v.is_null()) {
                    fields.remove(fallback);
                }
            }
            if fields.contains_key("text")
                || fields.contains_key("content")
                || fields
                    .get("keyword")
                    .and_then(Value::as_str)
                    .is_some_and(|kw| !kw.trim().is_empty())
            {
                fields.remove("alias");
            } else if fields.contains_key("alias") {
                fields.remove("keyword");
            }
        }
        if format == "macos-plist" {
            let key = field(&item, &["shortcut", "replace"]).unwrap_or_default();
            let label = if key.is_empty() {
                "Text replacement"
            } else {
                key
            };
            let enabled = match item.get("on") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(enabled)) => *enabled,
                Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v != 0.),
                _ => false,
            };
            if !enabled {
                return self.skip(0, label, "Disabled replacement");
            }
            let Some(body) = field(&item, &["phrase", "with"]).filter(|v| !v.is_empty()) else {
                return self.skip(0, label, "Missing shortcut or phrase");
            };
            if item
                .get("shortcut")
                .or_else(|| item.get("replace"))
                .is_none()
            {
                return self.skip(0, label, "Missing shortcut or phrase");
            }
            let body = body.replace("\r\n", "\n");
            let mut name = key.trim().to_owned();
            if name.is_empty() {
                name = body
                    .lines()
                    .map(str::trim)
                    .find(|s| !s.is_empty())
                    .unwrap_or_default()
                    .replace('\t', " ");
                name.truncate(name.floor_char_boundary(64));
            }
            item = json!({"keyword":key,"text":body,"name":name});
        }
        let app = item.as_object_mut().and_then(|m| m.remove("openWith"));
        let app = app
            .as_ref()
            .filter(|v| !v.is_null())
            .map_or(Some(""), Value::as_str);
        let name = field(&item, &["name", "title"]).unwrap_or_default().trim();
        let keyword =
            field(&item, &["keyword", "alias", "shortcut", "replace"]).unwrap_or_default();
        let title = if name.is_empty() { keyword } else { name };
        let link = field(&item, &["url", "link"]).is_some_and(|url| !url.trim().is_empty());
        if format == "csv" {
            let text = item["text"].as_str().is_some_and(|t| !t.trim().is_empty());
            if link == text {
                let reason = if link {
                    "Row has both text and URL"
                } else {
                    "Missing text or URL"
                };
                if title.trim().is_empty()
                    && let Some(number) = item["row_number"].as_u64()
                {
                    return self.skip(0, &format!("Row {number}"), reason);
                }
                return self.skip(0, title, reason);
            }
        }
        let group = if link { 2 } else { 1 };
        if matches!(format, "json" | "raycast" | "alfred") {
            let text = field(&item, &["text", "content", "snippet"]);
            let url = field(&item, &["link", "url"]);
            if text.is_none()
                || url.is_none()
                || text.is_some_and(|s| !s.is_empty()) && url.is_some_and(|s| !s.is_empty())
            {
                return self.skip(0, "", "");
            }
            if name.is_empty() && text.is_some_and(|v| !v.is_empty()) {
                return self.skip(0, "Snippet", "Missing or invalid snippet fields");
            }
        }
        if !link && (keyword.len() > 128 || keyword.chars().any(char::is_control)) {
            return self.skip(0, title, "Invalid snippet keyword");
        }
        if !link && keyword.trim() != keyword {
            return self.skip(1, title, "Keyword begins or ends with whitespace");
        }
        let Some(app) = app.map(str::trim).filter(|s| {
            s.len() <= 256
                && !s.starts_with('-')
                && !s.contains(['/', '\\'])
                && !s.chars().any(char::is_control)
        }) else {
            return self.skip(2, title, "Unsupported Open With app");
        };
        if keyword.contains(' ') {
            return self.skip(
                group,
                title,
                "keyword contains spaces; review before saving",
            );
        }
        if keyword.starts_with('#') {
            return self.skip(group, title, "keyword starts with #; review before saving");
        }
        if !link && keyword.is_empty() && title.starts_with('#') {
            return self.skip(group, title, crate::productivity::COMMENT_ROW);
        }
        if link && keyword.starts_with('-') {
            return self.skip(group, title, "keyword starts with -; review before saving");
        }
        if format == "espanso" && item.is_null() {
            self.unsupported_special += 1;
        }
        if name.len() > 256 || item.as_object().is_none_or(|m| m.len() > 64) {
            return self.skip(0, "", "");
        }
        let Some(e) = parse_entry(&item, true) else {
            if link
                && let Some(reason) =
                    field(&item, &["link", "url"]).and_then(super::super::templates::link_warning)
            {
                return self.skip(2, title, &reason);
            }
            if !link
                && let Some(text) = field(&item, &["text", "content", "snippet", "phrase", "with"])
            {
                if format == "espanso"
                    && let Some((_, tail)) = text.split_once("{{")
                    && let Some((id, _)) = tail.split_once("}}")
                {
                    self.unsupported_special += 1;
                    let message = if id.len() <= 32
                        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    {
                        format!("unsupported Espanso variable {{{{{id}}}}}")
                    } else {
                        "unsupported Espanso variable".into()
                    };
                    return self.skip(0, title, &message);
                }
                if let Err(reason) =
                    productivity::import_template(&text.replace("{datetime}", "{date} {time}"))
                {
                    return self.skip(1, title, &reason);
                }
            }
            return self.skip(
                0,
                title,
                if link {
                    let url = field(&item, &["link", "url"])
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase();
                    if url.starts_with("http://") || url.starts_with("https://") {
                        "Invalid web address or link fields"
                    } else {
                        "Only HTTP and HTTPS links are supported"
                    }
                } else {
                    "Missing or invalid snippet fields"
                },
            );
        };
        if e.value.len() > if e.link { 4096 } else { 65536 } {
            return self.skip(0, title, "Missing or invalid fields");
        }
        self.append_entry(e, title, keyword, app);
    }

    fn append_entry(&mut self, mut e: Entry, title: &str, keyword: &str, app: &str) {
        let index = usize::from(e.link);
        let group = index + 1;
        let rows = &mut self.stored[index];
        let keywords = &mut self.keywords[index];
        if e.link && keyword.is_empty() {
            let base = suggest(&e.value, &e.title);
            e.key = base.clone();
            // Walk a collision chain once, even for thousands of URLs on one host.
            let n = self.next_suffix.entry(base.clone()).or_insert(2);
            while keywords.contains_key(&e.key) {
                e.key = format!("{base}{n}");
                *n += 1;
            }
        }
        let property = if e.link { "url" } else { "content" };
        if rows.iter().any(|row| {
            row["name"] == e.title && row[property] == e.value && (!e.link || row["app"] == app)
        }) {
            return self.skip(group, title, "Already saved");
        }
        let key = e.key.to_lowercase();
        if !key.is_empty()
            && let Some(old) = keywords.get(&key).map(|&i| &rows[i])
        {
            let reason = if e.link {
                "Keyword already in use".into()
            } else {
                format!(
                    "\"{}\" already expands {}",
                    e.key,
                    old["name"].as_str().unwrap_or_default()
                )
            };
            return self.skip(group, title, &reason);
        }
        if e.link {
            let suffix = if app.is_empty() {
                String::new()
            } else {
                format!("\t{app}")
            };
            append(
                &mut self.links,
                &format!("{}\t{}\t{}\tglobe{suffix}", e.key, e.title, e.value),
            );
            self.link_count += 1;
        } else {
            if self.snippets.is_empty() {
                self.snippets.push_str("SWITCHBLADE_SNIPPETS_V1\n");
            }
            append(
                &mut self.snippets,
                &format!(
                    "{}\t{}\ttext.quote\t{}",
                    escape(&e.key),
                    escape(&e.title),
                    escape(&e.value)
                ),
            );
            self.snippet_count += 1;
        }
        keywords.insert(key, rows.len());
        rows.push(json!({"keyword":e.key,"name":e.title,(property):e.value,"app":app}));
    }
    pub fn receipt(&self, format: &str, dry: bool) -> Value {
        let mut warnings: Vec<_> = self.warnings.iter().flatten().take(33).cloned().collect();
        let rows = &self.stored[0];
        let eligible = |row: &&Value| {
            row["keyword"]
                .as_str()
                .is_some_and(|k| (2..=32).contains(&k.encode_utf16().count()))
                && row["content"].as_str().is_some_and(|body| {
                    !body.is_empty() && body.len() <= 16_384 && !body.contains("{argument ")
                })
        };
        if rows.len() > 512
            && rows[rows.len() - self.snippet_count..]
                .iter()
                .any(|row| eligible(&row))
            && rows.iter().filter(eligible).nth(512).is_some()
        {
            warnings.insert(self.warnings[0].len().min(warnings.len()),"Only the first 512 eligible keywords can expand automatically. All snippets remain available by name.".to_owned());
        }
        if self.unsupported_special > 0 {
            let count = self.unsupported_special;
            let summary = if format == "textexpander" {
                let noun = if count == 1 { "snippet" } else { "snippets" };
                format!(
                    "Skipped {count} TextExpander {noun} (script, rich text, or unsupported macro)"
                )
            } else {
                let noun = if count == 1 { "match" } else { "matches" };
                format!(
                    "Skipped {count} Espanso {noun} using vars, scripts, or unsupported features"
                )
            };
            warnings.insert(0, summary);
        }
        if warnings.len() > 32 {
            warnings.truncate(32);
            warnings.push("more warnings omitted".into());
        }
        json!({"format":format,"dry_run":dry,"imported":self.snippet_count+self.link_count,
            "imported_snippets":self.snippet_count,"imported_quicklinks":self.link_count,
            "skipped":self.skipped,"warnings":warnings})
    }
}
