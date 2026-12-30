//! Protocol-specific format detection and bounded, non-reflective diagnostics.
//! Resolve the format once, before flattening wrappers or discarding headers.
use super::super::{INVALID_XML_FLAG, parse, table_rows};
use super::{Path, Res, Value, decode};

const MALFORMED: &str = "unrecognized or malformed import file";
pub(super) const BINARY: &str =
    "Binary plist is not supported; convert to XML with plutil -convert xml1";

fn delimiter(body: &str, ext: &str) -> char {
    match ext {
        "csv" => return ',',
        "tsv" => return '\t',
        _ => {}
    }
    let (mut quoted, mut tabs, mut commas) = (false, 0, 0);
    for b in body.bytes() {
        match b {
            b'"' => quoted = !quoted,
            b'\t' if !quoted => tabs += 1,
            b',' if !quoted => commas += 1,
            b'\n' | b'\r' if !quoted => break,
            _ => {}
        }
    }
    if tabs > 0 && tabs >= commas {
        '\t'
    } else {
        ','
    }
}

fn detect(body: &str, ext: &str) -> &'static str {
    let trimmed = body.trim();
    let xml = || {
        if trimmed.contains("<key>snippetPlists</key>")
            || trimmed.contains("<key>snippetsTE2</key>")
        {
            "textexpander"
        } else {
            "macos-plist"
        }
    };
    match ext {
        "textexpander" => return "textexpander",
        "plist" => return xml(),
        "yaml" | "yml" => return "espanso",
        "csv" | "tsv" => return "csv",
        "rayconfig" | "json" => return "json",
        _ => {}
    }
    if trimmed.starts_with(['{', '[']) {
        return "json";
    }
    if trimmed.starts_with('<') || trimmed.starts_with("bplist00") {
        return xml();
    }
    if trimmed.lines().any(|line| line.starts_with("matches:")) {
        return "espanso";
    }
    // Only a recognizable header can opt an unknown extension into CSV.
    if let Some(line) = trimmed.lines().next()
        && !line.is_empty()
        && line.len() <= 4096
        && table_rows(line, delimiter(line, ""), true, true).is_ok()
    {
        return "csv";
    }
    "json"
}

fn within_depth(value: &Value, remaining: usize) -> bool {
    match value {
        Value::Array(a) => remaining > 0 && a.iter().all(|v| within_depth(v, remaining - 1)),
        Value::Object(o) => remaining > 0 && o.values().all(|v| within_depth(v, remaining - 1)),
        _ => true,
    }
}

fn replacements(value: &Value) -> bool {
    value.get("NSUserReplacementItems").is_some()
        || value.get("NSUserDictionaryReplacementItems").is_some()
        || value.get(0).is_some_and(|first| {
            first.get("shortcut").is_some() && first.get("phrase").is_some()
                || first.get("replace").is_some()
                    && first.get("with").is_some()
                    && first.get("text").is_none()
        })
}

fn mac_rows(value: Value, xml: bool) -> Res<Value> {
    match value {
        Value::Array(_) => Ok(value),
        Value::Object(map) if !xml && map.len() > 64 => Ok(Value::Array(Vec::new())),
        Value::Object(mut map) => {
            if let Some(rows) = map
                .remove("NSUserReplacementItems")
                .or_else(|| map.remove("NSUserDictionaryReplacementItems"))
                && rows.is_array()
            {
                return Ok(rows);
            }
            if xml {
                return Err("No macOS text replacements found in plist".into());
            }
            Ok(Value::Array(Vec::new()))
        }
        _ => Err("Expected <array> or <dict> in macOS text replacements plist".into()),
    }
}

pub(super) fn text<'a>(
    raw: &str,
    path: &Path,
    ext: &str,
    requested: &'a str,
) -> Res<(&'a str, Value)> {
    let body = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let format = if requested == "auto" {
        detect(body, ext)
    } else {
        requested
    };
    let json_plist = format == "macos-plist" && body.trim_start().starts_with(['{', '[']);
    if matches!(format, "json" | "raycast" | "alfred") || json_plist {
        let invalid = if json_plist {
            "Malformed JSON"
        } else {
            MALFORMED
        };
        let value: Value = serde_json::from_str(body).map_err(|_| invalid)?;
        if !(value.is_array() || value.is_object()) || !within_depth(&value, 16) {
            return Err(invalid.into());
        }
        if requested == "auto"
            && format == "json"
            && (value.get("alfredsnippet").is_some() || value[0].get("alfredsnippet").is_some())
        {
            return Ok(("alfred", value));
        }
        if json_plist || format == "json" && replacements(&value) {
            return Ok(("macos-plist", mac_rows(value, false)?));
        }
        return Ok((
            if requested == "auto" && ext == "rayconfig" {
                "raycast"
            } else {
                format
            },
            value,
        ));
    }
    let result = match format {
        "csv" => {
            let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
            table_rows(&normalized, delimiter(body, ext), false, true)
        }
        "espanso" => decode(body, path, format),
        _ => {
            if body.starts_with("bplist00") {
                return Err(BINARY.into());
            }
            if body.to_ascii_lowercase().contains("<!entity") {
                return Err("Invalid XML plist: entity declarations are not allowed".into());
            }
            if !body.trim_start().starts_with('<') {
                return Err("Malformed XML plist".into());
            }
            if format == "textexpander" {
                decode(body, path, format)
            } else {
                parse(body)
            }
        }
    };
    let value = result.map_err(|issue| match issue.as_str() {
        "expected header or two columns in a CSV or TSV file" => {
            "CSV needs a recognized header row or 2 columns (keyword,text)"
        }
        "unclosed quoted cell" => "Malformed CSV: unclosed quoted field",
        "quote in unquoted cell" => "Malformed CSV: quote inside unquoted field",
        "unexpected text after closing quote" => {
            "Malformed CSV: unexpected character after closing quote"
        }
        "too many table columns" => "CSV row has too many columns (max 64)",
        INVALID_XML_FLAG => INVALID_XML_FLAG,
        "expected XML plist" => "Expected a <plist> root element",
        "unexpected trailing XML" => "Malformed XML plist: trailing content or missing </plist>",
        "XML entities and subsets are unsupported" | "invalid plist declaration" => {
            "Malformed or unsafe XML plist DOCTYPE"
        }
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
        _ if matches!(format, "macos-plist" | "textexpander") => "Malformed XML plist",
        _ => MALFORMED,
    })?;
    if format == "macos-plist" {
        return Ok((format, mac_rows(value, true)?));
    }
    Ok((format, value))
}
