//! Profile-backed snippets and quicklinks. Template values are inserted once.
mod collections;
pub mod editor;
pub mod forms;
use chrono::{Datelike, Duration, Local, Months, NaiveDateTime};
pub use collections::starter_snippets;
pub(crate) use collections::{control, initial_snippets, preview, records};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path};
type Entry = (String, String, String);
type Fields = BTreeMap<String, String>;
const HEADER: &str = "SWITCHBLADE_SNIPPETS_V1";
pub(crate) const COMMENT_ROW: &str = "A snippet row cannot start with #. Use a keyword like ;note";

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let escaped = match chars.peek() {
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('\\') => '\\',
                _ => {
                    out.push(c);
                    continue;
                }
            };
            chars.next();
            out.push(escaped)
        } else {
            out.push(c)
        }
    }
    out
}
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}
fn snippet(line: &str) -> Option<Entry> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let mut f = line.trim_end_matches(['\n', '\r']).splitn(4, '\t');
    let keyword = unescape(f.next()?).trim().to_owned();
    let name = unescape(f.next()?).trim().to_owned();
    if name.is_empty() {
        return None;
    }
    f.next()?;
    Some((keyword, name, unescape(f.next()?)))
}

fn attrs(mut s: &str) -> Option<Fields> {
    let mut result = Fields::new();
    while !s.is_empty() {
        if !s.starts_with([' ', '\t']) {
            return None;
        }
        s = s.trim_start_matches([' ', '\t']);
        if s.is_empty() {
            break;
        }
        let n = s.bytes().take_while(u8::is_ascii_lowercase).count();
        if n == 0 {
            return None;
        }
        let key = &s[..n];
        s = &s[n..];
        let flag = matches!(key, "optional" | "required");
        let value = if let Some(tail) = s.strip_prefix('=') {
            if let Some(tail) = tail.strip_prefix('"') {
                let mut val = String::new();
                let mut chars = tail.chars();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            c @ ('"' | '\\') => val.push(c),
                            _ => return None,
                        },
                        c => val.push(c),
                    }
                }
                s = chars.as_str();
                val
            } else if flag || key == "offset" {
                let end = tail.find([' ', '\t']).unwrap_or(tail.len());
                s = &tail[end..];
                tail[..end].to_owned()
            } else {
                return None;
            }
        } else if flag {
            "true".into()
        } else {
            return None;
        };
        if result.insert(key.into(), value).is_some() {
            return None;
        }
    }
    Some(result)
}
fn shifted(base: NaiveDateTime, offset: &str) -> Option<NaiveDateTime> {
    if !offset.is_ascii() || !(3..=8).contains(&offset.len()) || !offset.starts_with(['+', '-']) {
        return None;
    }
    let (number, unit) = offset.split_at(offset.len() - 1);
    let n = number.parse::<i64>().ok()?;
    let dt = match unit {
        "M" | "y" => {
            let count = Months::new(n.unsigned_abs() as u32 * if unit == "y" { 12 } else { 1 });
            if n < 0 {
                base.checked_sub_months(count)
            } else {
                base.checked_add_months(count)
            }
        }
        "m" | "h" | "d" | "w" => {
            let seconds = n * match unit {
                "m" => 60,
                "h" => 3600,
                "d" => 86400,
                _ => 604800,
            };
            base.checked_add_signed(Duration::seconds(seconds))
        }
        _ => return None,
    };
    Some(
        dt.filter(|t| (1..=9999).contains(&t.year()))
            .unwrap_or(base),
    )
}
fn format_date(dt: NaiveDateTime, pattern: &str) -> String {
    let mut text = String::new();
    let mut quoted = false;
    let mut it = pattern.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\'' {
            if it.peek() == Some(&'\'') {
                it.next();
                text.push(c)
            } else {
                quoted = !quoted
            }
            continue;
        }
        if quoted || !"yMdEHhmsa".contains(c) {
            text.push(c);
            continue;
        }
        let mut n = 1;
        while it.peek() == Some(&c) {
            it.next();
            n += 1
        }
        let fmt = match (c, n) {
            ('y', 1) => "%-Y",
            ('y', 2) => "%y",
            ('y', _) => "%Y",
            ('M', 1) => "%-m",
            ('M', 2) => "%m",
            ('M', 3 | 5) => "%b",
            ('M', _) => "%B",
            ('d', 1) => "%-d",
            ('d', _) => "%d",
            ('E', 1..=3 | 5 | 6) => "%a",
            ('E', _) => "%A",
            ('H', 1) => "%-H",
            ('H', _) => "%H",
            ('h', 1) => "%-I",
            ('h', _) => "%I",
            ('m', 1) => "%-M",
            ('m', _) => "%M",
            ('s', 1) => "%-S",
            ('s', _) => "%S",
            _ => "%p",
        };
        let value = dt.format(fmt).to_string();
        text.push_str(match (c, n) {
            ('M' | 'E', 5) => &value[..1],
            ('E', 6) => &value[..2],
            _ => &value,
        })
    }
    text
}
fn date(spec: &str, dt: NaiveDateTime) -> Option<String> {
    let n = spec.find([' ', '\t']).unwrap_or(spec.len());
    let default = match &spec[..n] {
        "date" => "yyyy-MM-dd",
        "time" => "HH:mm",
        "day" => "EEEE",
        _ => return None,
    };
    let mut params = attrs(&spec[n..])?;
    let pattern = params.remove("format").unwrap_or_else(|| default.into());
    let shifted = if let Some(v) = params.remove("offset") {
        shifted(dt, &v)?
    } else {
        dt
    };
    if pattern.is_empty() || !params.is_empty() {
        return None;
    }
    Some(format_date(shifted, &pattern))
}
fn argument(spec: &str, fields: &Fields) -> Option<Result<String, &'static str>> {
    let field = forms::parse(spec)?;
    let required = field.required();
    let value = fields
        .get(&field.name)
        .cloned()
        .or(field.default)
        .unwrap_or_default();
    Some(if value.is_empty() && required {
        Err("missing template argument")
    } else {
        Ok(value)
    })
}
pub(crate) fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            write!(out, "%{b:02X}").expect("string write")
        }
    }
    out
}
pub(crate) fn closing_brace(s: &str) -> Option<usize> {
    let mut quoted = false;
    let mut escape = false;
    for (i, c) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if quoted => escape = true,
            '"' => quoted = !quoted,
            '}' if !quoted => return Some(i),
            _ => {}
        }
    }
    None
}
pub(crate) fn imported_argument(tag: &str) -> Option<String> {
    // Required inputs can be absent while importing a template.
    let _ = argument(tag, &Fields::new())?;
    attrs(tag.strip_prefix("argument")?)?.remove("name")
}

fn placeholder_like(tag: &str) -> bool {
    if !tag.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        return false;
    }
    let n = tag
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        .count();
    let (head, tail) = tag.split_at(n);
    if tail.is_empty() || tail.starts_with('|') {
        return true;
    }
    if let Some(value) = tail.strip_prefix(':') {
        return !value.is_empty() && !value.starts_with([' ', '\t']);
    }
    tail.starts_with([' ', '\t'])
        && (tail.contains(['=', '|'])
            || matches!(
                head.to_ascii_lowercase().as_str(),
                "date"
                    | "time"
                    | "day"
                    | "datetime"
                    | "isodate"
                    | "clipboard"
                    | "selection"
                    | "cursor"
                    | "uuid"
                    | "uid"
                    | "argument"
                    | "arg"
                    | "query"
                    | "snippet"
                    | "random"
                    | "var"
                    | "browser-tab"
                    | "browser-url"
                    | "file"
                    | "selected-text"
                    | "frontmost-app"
            ))
}
/// Validate placeholders without substituting clipboard, selection or user inputs.
pub(crate) fn import_template(mut text: &str) -> Result<(), String> {
    let mut fields = std::collections::BTreeSet::new();
    while let Some((prefix, tail)) = text.split_once('{') {
        let Some(i) = closing_brace(tail) else { break };
        let tag = &tail[..i];
        text = &tail[i + 1..];
        if tag.starts_with('{') && text.starts_with('}') {
            return Err("unsupported placeholder".into());
        }
        if prefix.ends_with('$') || !placeholder_like(tag) {
            continue;
        }
        if matches!(
            tag,
            "cursor" | "clipboard" | "selection" | "clipboard | trim"
        ) {
            continue;
        }
        if date(tag, NaiveDateTime::default()).is_some() {
            if let Some(pattern) = tag
                .split_once([' ', '\t'])
                .and_then(|(kind, _)| attrs(&tag[kind.len()..]))
                .and_then(|mut a| a.remove("format"))
            {
                let mut quoted = false;
                for c in pattern.chars() {
                    if c == '\'' {
                        quoted = !quoted;
                    } else if !quoted && c.is_ascii_alphabetic() && !"yMdEHhmsa".contains(c) {
                        return Err("Unsupported date or time format".into());
                    }
                }
                if quoted {
                    return Err("Unclosed quote in date or time format".into());
                }
            }
            continue;
        }
        let Some(name) = imported_argument(tag) else {
            // Never put arbitrary template text in a diagnostic.
            if tag.len() <= 32
                && tag
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':'))
            {
                return Err(format!("unsupported placeholder {{{tag}}}"));
            }
            return Err("unsupported placeholder".into());
        };
        fields.insert(name.to_lowercase());
        if fields.len() > 3 {
            return Err("More than three input fields".into());
        }
    }
    Ok(())
}

fn expand(
    s: &str,
    dt: NaiveDateTime,
    fields: &Fields,
    query: Option<&str>,
) -> Result<String, String> {
    expand_template(s, dt, fields, query, None)
}

fn expand_template(
    mut s: &str,
    dt: NaiveDateTime,
    fields: &Fields,
    query: Option<&str>,
    form: Option<&Fields>,
) -> Result<String, String> {
    let mut out = String::new();
    while let Some((prefix, tail)) = s.split_once('{') {
        out.push_str(prefix);
        let Some(i) = closing_brace(tail) else {
            out.push('{');
            s = tail;
            break;
        };
        let tag = &tail[..i];
        s = &tail[i + 1..];
        let value = if let Some(values) = form
            && let Some(field) = forms::parse(tag)
        {
            values.get(&field.name).cloned()
        } else if let Some(arg) = argument(tag, fields) {
            Some(arg?)
        } else if let Some(q) = query {
            (tag == "query").then(|| q.trim().to_owned())
        } else {
            match tag {
                "cursor" => Some(String::new()),
                "selection" | "clipboard" => Some(fields.get(tag).cloned().unwrap_or_default()),
                _ if tag.split_once('|').is_some_and(|(a, b)| {
                    a.trim_end_matches([' ', '\t']) == "clipboard"
                        && b.trim_start_matches([' ', '\t']) == "trim"
                }) =>
                {
                    Some(fields.get("clipboard").map_or("", |s| s.trim()).to_owned())
                }
                _ => date(tag, dt),
            }
        };
        match value {
            Some(v) if query.is_some() => out.push_str(&encode(&v)),
            Some(v) => out.push_str(&v),
            None => {
                out.push('{');
                out.push_str(tag);
                out.push('}')
            }
        }
    }
    out.push_str(s);
    Ok(out)
}
/// Display a template without accessing selection or clipboard contents.
pub fn snippet_preview(template: &str) -> String {
    expand(template, Local::now().naive_local(), &Fields::new(), None)
        .unwrap_or_else(|_| template.to_owned())
}
pub fn snippets(config: &Path) -> Vec<Entry> {
    let dt = Local::now().naive_local();
    crate::text(&config.join("snippets.tsv"))
        .lines()
        .filter_map(snippet)
        .map(|(k, t, v)| {
            let body = if forms::collect(&v).fields.is_empty() {
                expand(&v, dt, &Fields::new(), None).unwrap_or(v)
            } else {
                v
            };
            (k, t, body)
        })
        .collect()
}

pub fn builtins() -> Vec<Entry> {
    let maps = if cfg!(target_os = "macos") {
        "https://maps.apple.com/?q={query}"
    } else {
        "https://www.google.com/maps/search/{query}"
    };
    [
        ("g", "Google", "https://www.google.com/search?q={query}"),
        ("gh", "GitHub", "https://github.com/search?q={query}"),
        (
            "yt",
            "YouTube",
            "https://www.youtube.com/results?search_query={query}",
        ),
        ("map", "Maps", maps),
        (
            "wiki",
            "Wikipedia",
            "https://en.wikipedia.org/w/index.php?search={query}",
        ),
        (
            "mdn",
            "MDN",
            "https://developer.mozilla.org/en-US/search?q={query}",
        ),
        ("npm", "npm", "https://www.npmjs.com/search?q={query}"),
        (
            "rs",
            "docs.rs",
            "https://docs.rs/releases/search?query={query}",
        ),
        (
            "so",
            "Stack Overflow",
            "https://stackoverflow.com/search?q={query}",
        ),
        ("x", "X", "https://x.com/search?q={query}"),
    ]
    .into_iter()
    .map(|(k, t, u)| (k.into(), t.into(), u.into()))
    .collect()
}
fn allowed(url: &str) -> bool {
    !url.chars().any(char::is_control)
        && url::Url::parse(url)
            .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}
pub(crate) fn same_keyword(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

fn merged(text: &str) -> Vec<Entry> {
    // Keep display order while avoiding repeated Unicode conversions of all previous rows.
    let initial = builtins();
    let mut positions: BTreeMap<_, _> = initial
        .iter()
        .enumerate()
        .map(|(index, (key, _, _))| (key.to_lowercase(), index))
        .collect();
    let mut links: Vec<_> = initial.into_iter().map(Some).collect();
    for line in text.lines() {
        let mut fields = line.split('\t').map(str::trim);
        let Some(k) = fields.next() else { continue };
        if k.is_empty() || k.starts_with('#') {
            continue;
        }
        if let Some(remove) = k.strip_prefix('-') {
            if let Some(index) = positions.remove(&remove.trim().to_lowercase()) {
                links[index] = None;
            }
            continue;
        }
        let (Some(name), Some(url)) = (fields.next(), fields.next()) else {
            continue;
        };
        if name.is_empty() || !allowed(url) {
            continue;
        }
        let item = (k.to_owned(), name.to_owned(), url.to_owned());
        let index = *positions.entry(k.to_lowercase()).or_insert_with(|| {
            links.push(None);
            links.len() - 1
        });
        links[index] = Some(item);
    }
    links.into_iter().flatten().collect()
}
pub fn quicklinks(config: &Path) -> Vec<Entry> {
    merged(&crate::text(&config.join("quicklinks.tsv")))
}
pub fn resolve(template: &str, query: &str) -> Option<String> {
    let result = expand(
        template,
        Local::now().naive_local(),
        &Fields::new(),
        Some(query),
    )
    .ok()?;
    allowed(&result).then_some(result)
}
fn edit(raw: &str, is_link: bool, key: &str, set: Option<(&str, &str)>) -> Result<String, String> {
    if !is_link && set.is_some() {
        if key.encode_utf16().count() > 32 {
            return Err("snippet keyword exceeds 32 UTF-16 units".into());
        }
        if key.starts_with('-') || key.contains(char::is_whitespace) {
            return Err("invalid keyword".into());
        }
    }
    edit_metadata(raw, is_link, key, set, None, None)
}

fn edit_metadata(
    raw: &str,
    is_link: bool,
    key: &str,
    set: Option<(&str, &str)>,
    metadata: Option<(&str, &str)>,
    original_snippet: Option<&Entry>,
) -> Result<String, String> {
    if is_link {
        if key.is_empty() {
            return Err("Enter a keyword (e.g. docs)".into());
        }
        if key.contains(char::is_whitespace) || key.chars().any(char::is_control) {
            return Err("Keyword cannot contain spaces".into());
        }
        if key.starts_with(['#', '-']) {
            return Err("Keyword cannot start with - or #".into());
        }
    } else {
        if key.is_empty() && set.is_none() && original_snippet.is_none() {
            return Err("invalid keyword".into());
        }
        if key.starts_with('#')
            || (key.is_empty() && set.is_some_and(|(title, _)| title.trim_start().starts_with('#')))
        {
            return Err(COMMENT_ROW.into());
        }
        if key.contains(' ') || key.chars().any(char::is_control) {
            return Err("A keyword is one word, without spaces".into());
        }
    }
    let mut result = String::new();
    let mut extra = String::new();
    let mut position = None;
    let mut found = false;
    let newline = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    if !is_link && raw.is_empty() {
        result.push_str(HEADER);
        result.push_str(newline)
    }
    for record in raw.split_inclusive('\n') {
        let line = record.trim_end_matches(['\r', '\n']);
        let mut columns = line.split('\t');
        let current = columns.next().unwrap_or_default().trim();
        let matches = if is_link {
            same_keyword(current.trim_start_matches('-'), key)
        } else if let Some(original) = original_snippet {
            snippet(line).as_ref() == Some(original)
        } else {
            !key.is_empty() && snippet(line).is_some_and(|(k, _, _)| same_keyword(&k, key))
        };
        if !matches {
            result.push_str(record);
            continue;
        }
        if !is_link && found {
            return Err("ambiguous snippet keyword".into());
        }
        if original_snippet.is_some() || (is_link && !found && !current.starts_with('-')) {
            position = Some(result.len());
        }
        found = true;
        extra = if is_link {
            columns.skip(2).collect::<Vec<_>>().join("\t")
        } else {
            columns.nth(1).unwrap_or_default().to_owned()
        };
    }
    if !result.is_empty() && !result.ends_with('\n') {
        result.push_str(newline)
    }
    if let Some((title, body)) = set {
        let title = title.trim();
        if title.is_empty() {
            return Err("expected a non-empty name".into());
        }
        let text = if is_link {
            if title.contains(['\t', '\r', '\n']) {
                return Err("invalid quicklink name".into());
            }
            let url = body.trim();
            let url = if !url.contains("://") && url.contains('.') && !url.contains([' ', '@', ':'])
            {
                format!("https://{url}")
            } else {
                url.to_owned()
            };
            if !allowed(&url) {
                return Err("expected an HTTP or HTTPS URL".into());
            }
            if let Some((symbol, app)) = metadata {
                let glyph = if symbol.is_empty() { "globe" } else { symbol };
                extra = format!("{glyph}\t{app}");
            }
            format!(
                "{key}\t{title}\t{url}\t{}",
                if extra.is_empty() { "globe" } else { &extra }
            )
        } else {
            format!(
                "{}\t{}\t{}\t{}",
                escape(key),
                escape(title),
                if extra.is_empty() {
                    "text.quote"
                } else {
                    &extra
                },
                escape(body)
            )
        };
        let offset = position.unwrap_or(result.len());
        result.insert_str(offset, &format!("{text}{newline}"));
    } else if is_link && builtins().iter().any(|(k, _, _)| same_keyword(k, key)) {
        result.push('-');
        result.push_str(key);
        result.push_str(newline)
    } else if !found {
        return Err("unknown keyword".into());
    }
    Ok(result)
}

fn customize_link(
    raw: &str,
    key: &str,
    name: &str,
    body: &str,
    symbol: &str,
    app: &str,
    old: &str,
) -> Result<String, String> {
    if [symbol, app, old]
        .iter()
        .any(|x| x.chars().any(char::is_control))
    {
        return Err("invalid quicklink metadata".into());
    }
    if app.trim_start().starts_with('-') {
        return Err("App name cannot start with -".into());
    }
    let renamed = if !old.is_empty() && !same_keyword(key, old) {
        if merged(raw).iter().any(|(k, _, _)| same_keyword(k, key)) {
            return Err("destination keyword is in use".into());
        }
        edit(raw, true, old, None)?
    } else {
        raw.to_owned()
    };
    edit_metadata(
        &renamed,
        true,
        key,
        Some((name, body)),
        Some((symbol, app)),
        None,
    )
}
pub(crate) fn lock(config: &Path) -> Result<fs::File, String> {
    crate::private_dir(config).map_err(|_| "Cannot prepare collection")?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(config.join("productivity.lock"))
        .map_err(|_| "Cannot open collection lock")?;
    file.lock().map_err(|_| "Cannot lock collection")?;
    Ok(file)
}
pub fn cli(args: &[String], config: &Path) -> Result<String, String> {
    let (kind, rest) = args.split_first().ok_or("missing collection")?;
    let is_link = match kind.as_str() {
        "quicklinks" => true,
        "snippets" => false,
        _ => return Err("invalid collection".into()),
    };
    let path = config.join(format!("{kind}.tsv"));
    let write = matches!(rest.first().map(String::as_str), Some("set" | "remove"));
    let _lock = write.then(|| lock(config)).transpose()?;
    let raw = editor::read_collection(&path)?;
    if write {
        let updated = match rest {
            [verb, key, name, body, symbol, app, old] if is_link && verb == "set" => {
                customize_link(&raw, key, name, body, symbol, app, old)?
            }
            [verb, key, name, body] if verb == "set" => {
                edit(&raw, is_link, key, Some((name, body)))?
            }
            [verb, key] if verb == "remove" => edit(&raw, is_link, key, None)?,
            _ => return Err("expected set KEY TITLE VALUE or remove KEY".into()),
        };
        crate::save(&path, &updated).map_err(|e| e.to_string())?;
        return Ok(json!({"ok":true}).to_string());
    }
    let entries = if is_link {
        merged(&raw)
    } else {
        raw.lines().filter_map(snippet).collect()
    };
    if rest.is_empty() || rest == ["list"] {
        return Ok(json!(entries).to_string());
    }
    let [verb, key, tail @ ..] = rest else {
        return Err("expected expand KEY".into());
    };
    if verb != "expand" {
        return Err("unknown operation".into());
    }
    let (_, _, template) = entries
        .into_iter()
        .find(|(k, _, _)| same_keyword(k, key))
        .ok_or("unknown keyword")?;
    let (query, tail) = if is_link {
        (
            Some(tail.first().map_or("", String::as_str)),
            tail.get(1..).unwrap_or_default(),
        )
    } else {
        (None, tail)
    };
    expand_input(&template, query, tail)
}

fn expand_input(template: &str, query: Option<&str>, tail: &[String]) -> Result<String, String> {
    let mut fields = Fields::new();
    for item in tail {
        let (k, v) = item.split_once('=').ok_or("expected NAME=VALUE")?;
        fields.insert(k.to_owned(), v.to_owned());
    }
    let value = expand(template, Local::now().naive_local(), &fields, query)?;
    if query.is_some() && !allowed(&value) {
        return Err("invalid expanded URL".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 11, 28)
            .unwrap()
            .and_hms_opt(9, 5, 6)
            .unwrap()
    }
    #[test]
    fn snippet_time_patterns() {
        let dt = base();
        let fields = Fields::new();
        for (input, output) in [
            ("{day}, {date} · {time}", "Saturday, 2026-11-28 · 09:05"),
            (
                r#"{date offset="+1d" format="EEEE, MMMM d, yyyy"}"#,
                "Sunday, November 29, 2026",
            ),
            (r#"{time format="h:mm:ss a" offset=-10h}"#, "11:05:06 PM"),
            (
                r#"{date format="yyyy-MM-dd'T'HH:mm:ss"}"#,
                "2026-11-28T09:05:06",
            ),
            ("{date offset=+1M}", "2026-12-28"),
            ("{date offset=-1y}", "2025-11-28"),
            ("left{cursor}right", "leftright"),
            ("{date offset=7d}", "{date offset=7d}"),
            ("{unknown}", "{unknown}"),
        ] {
            assert_eq!(expand(input, dt, &fields, None).unwrap(), output, "{input}")
        }
        let jan = chrono::NaiveDate::from_ymd_opt(2024, 1, 31)
            .unwrap()
            .and_time(dt.time());
        assert_eq!(date("date offset=+1M", jan).unwrap(), "2024-02-29")
    }
    #[test]
    fn injected_values_never_expand_recursively() {
        let fields = Fields::from([
            ("clipboard".into(), "  {cursor}  ".into()),
            ("selection".into(), "🍵".into()),
            ("User".into(), "Ada".into()),
        ]);
        let text = r#"{clipboard | trim} {selection} {argument name="User"} {argument name="branch" default="main"}"#;
        assert_eq!(
            expand(text, base(), &fields, None).unwrap(),
            "{cursor} 🍵 Ada main"
        );
        assert!(expand(r#"{argument name="Branch"}"#, base(), &fields, None).is_err());
        let malformed = r#"{argument name="A" name="B"}"#;
        assert_eq!(expand(malformed, base(), &fields, None).unwrap(), malformed);
    }
    #[test]
    fn urls_are_encoded_once() {
        assert_eq!(builtins().len(), 10);
        assert_eq!(encode("a+b#c ~日本"), "a%2Bb%23c%20~%E6%97%A5%E6%9C%AC");
        assert_eq!(
            resolve("https://example.test/{query}?q={query}", " {query} ").unwrap(),
            "https://example.test/%7Bquery%7D?q=%7Bquery%7D"
        );
        let t = r#"https://example.test/{argument name="branch" default="a/b"}/{query}"#;
        assert_eq!(resolve(t, "?").unwrap(), "https://example.test/a%2Fb/%3F");
        assert!(resolve("file:example", "").is_none());
        assert!(!allowed("unknown.test"))
    }
    #[test]
    fn link_overrides_and_tombstones() {
        let raw =
            "# Existing links\r\n-yt\r\nGH\tCode\thttps://example.test/{query}\tstar\tBrowser\r\n";
        let links = merged(raw);
        assert_eq!(links.len(), 9);
        assert!(
            links
                .iter()
                .any(|(key, name, _)| key == "GH" && name == "Code")
        );
        let next = edit(raw, true, "gh", Some(("New", "example.test?q={query}"))).unwrap();
        assert!(next.contains("https://example.test?q={query}\tstar\tBrowser\r\n"));
        let removed = edit(&next, true, "gh", None).unwrap();
        assert_eq!(merged(&removed).len(), 8);
        assert!(edit(&next, true, "gh", Some(("No", "data:text/plain,Hello"))).is_err())
    }
    #[test]
    fn quicklink_updates_keep_their_slot_and_renames_append() {
        let raw = "docs\tDocs\thttps://example.invalid/\tbook\tBrowser\r\nmore\tMore\thttps://example.invalid/more\tglobe\r\n";
        let update = customize_link(
            raw,
            "docs",
            "Docs",
            "https://example.invalid/new",
            "",
            "",
            "docs",
        )
        .unwrap();
        assert_eq!(
            update,
            "docs\tDocs\thttps://example.invalid/new\tglobe\t\r\nmore\tMore\thttps://example.invalid/more\tglobe\r\n"
        );
        let rename = customize_link(
            &update,
            "guide",
            "Docs",
            "https://example.invalid/new",
            "book",
            "Browser",
            "docs",
        )
        .unwrap();
        assert!(rename.starts_with("more\tMore"));
        assert!(rename.ends_with("guide\tDocs\thttps://example.invalid/new\tbook\tBrowser\r\n"));
        assert!(
            customize_link(
                raw,
                "docs",
                "Docs",
                "https://example.invalid/",
                "",
                "-option",
                "docs"
            )
            .is_err()
        );
    }

    #[test]
    fn an_imported_long_trigger_can_still_be_removed() {
        let boundary = "🙂".repeat(16);
        assert!(edit("", false, &boundary, Some(("At limit", "Body"))).is_ok());
        let key = format!("{boundary}x");
        let raw = format!("{key}\tImported\ttext.quote\tBody\n");
        assert_eq!(edit(&raw, false, &key, None).unwrap(), "");
        assert!(edit("", false, &key, Some(("Local", "Body"))).is_err());
    }

    #[test]
    fn snippet_edits_preserve_unrelated_rows() {
        let raw = "KNIFE_SNIPPETS_V1\r\n# Keep me\r\n;tea\tTea\tcup\told\r\nbroken row\r\n";
        let body = "x\tA\\B\r\nC";
        let next = edit(raw, false, ";tea", Some(("Chai", body))).unwrap();
        assert!(next.contains("# Keep me\r\nbroken row\r\n"));
        assert!(next.contains("\tChai\tcup\t"));
        assert_eq!(next.lines().find_map(snippet).unwrap().2, body);
        assert!(
            edit(&next, false, ";tea", None)
                .unwrap()
                .lines()
                .find_map(snippet)
                .is_none()
        );
    }
    #[test]
    fn command_round_trip() {
        let config =
            std::env::temp_dir().join(format!("silex-productivity-{}", std::process::id()));
        fs::create_dir(&config).unwrap();
        let call = |args: &[&str]| {
            cli(
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &config,
            )
        };
        call(&["snippets", "set", ";s", "Sign", "Hi {selection}"]).unwrap();
        assert_eq!(
            call(&["snippets", "expand", ";s", "selection=Alex"]).unwrap(),
            "Hi Alex"
        );
        assert_eq!(snippets(&config).len(), 1);
        call(&[
            "quicklinks",
            "set",
            "repo",
            "Repo",
            "https://example.test/{query}",
        ])
        .unwrap();
        assert_eq!(
            call(&["quicklinks", "expand", "repo", "a/b"]).unwrap(),
            "https://example.test/a%2Fb"
        );
        call(&["quicklinks", "remove", "repo"]).unwrap();
        assert_eq!(quicklinks(&config).len(), 10);
        fs::remove_dir_all(config).unwrap()
    }
}

#[test]
fn optional_keywords_and_renamed_link_metadata() {
    let raw = edit("", false, "", Some(("Note", "one"))).unwrap();
    let more = edit(&raw, false, "", Some(("Next", "two"))).unwrap();
    assert_eq!(more.lines().filter_map(snippet).count(), 2);
    let link = "test\tTitle\thttps://example.org\tglobe\n";
    let renamed = customize_link(
        link,
        "other",
        "New",
        "https://example.org",
        "star",
        "Safari",
        "test",
    )
    .unwrap();
    assert!(renamed.ends_with("\tstar\tSafari\n"));
    assert!(!merged(&renamed).iter().any(|(k, _, _)| k == "test"));
    assert!(
        customize_link(
            link,
            "other",
            "New",
            "https://example.org",
            "star\n",
            "Safari",
            "test"
        )
        .is_err()
    );
}
