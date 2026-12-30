//! CLI diagnostics for an explicit manifest. Discovery and installation keep
//! their own checks, including binary validation for installed guests.
mod nested;
use super::*;
use std::{collections::BTreeMap, fmt::Write};

pub const USAGE: &str = "usage: silex ext validate <path> [--json]";
pub const REJECTED: &str = "extension validation failed";
const ROOT: &str = "schema slug id title name subtitle description app bundle_id icon symbol tint legacy_ids version author homepage abi wasm commands capabilities widgets budget";
const COMMAND: &str = "name id slug title subtitle description icon symbol tint keyword alias keywords mode url open argv command applescript prompt model input cwd legacy_ids arg argument arguments args shell sh bash";

#[derive(Default)]
struct Position {
    section: String,
    header: usize,
    fields: BTreeMap<String, usize>,
}
impl Position {
    fn line(&self, key: &str) -> usize {
        self.fields.get(key).copied().unwrap_or(self.header.max(1))
    }
}

// Use TOML for values. This index only provides line hints for diagnostics.
fn positions(raw: &str) -> (Position, Vec<Position>) {
    let mut sections = vec![Position::default()];
    for (index, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            let section = line.split('#').next().unwrap_or_default().trim();
            sections.push(Position {
                section: section.into(),
                header: index + 1,
                ..Default::default()
            });
        } else if !line.starts_with('#')
            && let Some((key, _)) = line.split_once('=')
            && let Some(pos) = sections.last_mut()
        {
            pos.fields.entry(key.trim().to_owned()).or_insert(index + 1);
        }
    }
    (sections.remove(0), sections)
}

fn diagnostic(line: usize, code: &str, message: &str) -> Json {
    let severity = if code == "ext.manifest.unknown_icon" {
        "warning"
    } else {
        "error"
    };
    json!({"line":line,"code":code,"severity":severity,"message":message})
}

fn key_label(key: &str) -> &str {
    if key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        key
    } else {
        "[redacted]"
    }
}

fn fields(node: &Value, pos: &Position, command: bool, issues: &mut Vec<Json>) {
    let Some(table) = node.as_table() else { return };
    let (keys, scope) = if command {
        (COMMAND, "[[commands]]")
    } else {
        (ROOT, "manifest root")
    };
    for (key, field) in table {
        let line = pos.line(key);
        if !keys.split_whitespace().any(|k| k == key) {
            issues.push(diagnostic(
                line,
                "ext.manifest.unknown_key",
                &format!("unknown key '{}' in {scope}", key_label(key)),
            ));
        }
        if command && matches!(key.as_str(), "arg" | "argument") && field.as_str().is_none() {
            issues.push(diagnostic(
                line,
                "ext.manifest.type_mismatch",
                &format!("'{key}' must be a string"),
            ));
        }
        if matches!(key.as_str(), "keywords" | "legacy_ids")
            && !field
                .as_array()
                .is_some_and(|values| values.iter().all(|v| v.as_str().is_some()))
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.type_mismatch",
                &format!("'{key}' must be an array of strings"),
            ));
        }
        if command
            && key == "mode"
            && let Some(mode) = field.as_str()
            && !matches!(
                mode,
                "compact"
                    | "silent"
                    | "full_output"
                    | "fullOutput"
                    | "full-output"
                    | "paste"
                    | "result"
                    | "view"
                    | "no-view"
                    | "inline"
            )
        {
            issues.push(diagnostic(line,"ext.manifest.invalid_mode",&format!("unsupported mode '{}' (expected compact|silent|full_output|paste|result|view|no-view|inline)",key_label(mode))));
        }
        if matches!(key.as_str(), "icon" | "symbol")
            && let Some(icon) = field.as_str().map(str::trim)
            && !icon.is_empty()
            && !include_str!("icons.txt").lines().any(|name| name == icon)
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.unknown_icon",
                &format!(
                    "unknown icon '{}' (run 'silex ext icons' for built-in names)",
                    key_label(icon)
                ),
            ));
        }
        if key == "tint"
            && !matches!(
                field.as_str(),
                Some("accent" | "green" | "amber" | "red" | "blue" | "purple" | "teal" | "gray")
            )
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.invalid_tint",
                &if command {
                    format!(
                        "invalid command tint '{}'",
                        key_label(field.as_str().unwrap_or_default())
                    )
                } else {
                    "invalid tint".to_owned()
                },
            ));
        }
        if command && matches!(key.as_str(), "shell" | "sh" | "bash") {
            issues.push(diagnostic(
                line,
                "ext.manifest.forbidden_shell",
                "pass direct arguments in argv",
            ));
        }
    }
}

fn check_argument_and_url(row: &Value, line: usize, tag: &str, issues: &mut Vec<Json>) {
    match argument(row) {
        Err(e)
            if matches!(
                e.as_str(),
                "multiple command arguments" | "at most one command argument"
            ) =>
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.too_many_args",
                &format!("Tier 0 command '{tag}' supports at most 1 inline Root argument"),
            ));
        }
        Err(e) if e == "invalid argument name" => {
            let name = row
                .get("arguments")
                .or_else(|| row.get("args"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let message = if matches!(name, "selection" | "clipboard") {
                "reserved argument name".to_owned()
            } else {
                format!(
                    "argument name '{}' must match [a-z0-9][a-z0-9_-]*",
                    key_label(name)
                )
            };
            issues.push(diagnostic(line, "ext.manifest.invalid_arg_name", &message));
        }
        Ok(arg)
            if row
                .get("url")
                .or_else(|| row.get("open"))
                .and_then(Value::as_str)
                .is_some_and(|url| {
                    !url.trim().is_empty() && template(url.trim(), arg).is_err()
                }) =>
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.unsafe_url",
                &format!("command '{tag}' has invalid or disallowed URL scheme"),
            ));
        }
        _ => {}
    }
}

pub(super) fn check(raw: &str, issues: &mut Vec<Json>) -> Option<(String, usize)> {
    let root = match toml::from_str::<Value>(raw) {
        Ok(value) => value,
        Err(error) => {
            let offset = error.span().map_or(0, |s| s.start.min(raw.len()));
            let line = 1 + raw.as_bytes()[..offset]
                .iter()
                .filter(|b| **b == b'\n')
                .count();
            issues.push(diagnostic(line, "ext.manifest.syntax", "invalid TOML"));
            return None;
        }
    };
    let (pos, sections) = positions(raw);
    fields(&root, &pos, false, issues);
    let schema = root.get("schema").and_then(Value::as_integer);
    match schema {
        None if root.get("schema").is_none() => issues.push(diagnostic(
            1,
            "ext.manifest.missing_schema",
            "missing required top-level 'schema' (expected schema = 1 or 2)",
        )),
        None => issues.push(diagnostic(
            pos.line("schema"),
            "ext.manifest.type_mismatch",
            "'schema' must be an integer",
        )),
        Some(1 | 2) => {}
        Some(n) => issues.push(diagnostic(
            pos.line("schema"),
            "ext.manifest.unsupported_schema",
            &format!("unsupported schema = {n} (expected schema = 1 or 2)"),
        )),
    }
    let id = manifest_slug(&root).unwrap_or_default();
    if id.is_empty() {
        issues.push(diagnostic(
            1,
            "ext.manifest.missing_slug",
            "missing required top-level 'slug'",
        ))
    } else if !slug(id) || id.len() > 64 {
        issues.push(diagnostic(
            1,
            "ext.manifest.invalid_slug",
            &format!("slug '{}' must match [a-z0-9][a-z0-9_-]*", key_label(id)),
        ))
    }
    let rows = root
        .get("commands")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if rows.is_empty() && !(schema == Some(2) && root.get("widgets").is_some()) {
        issues.push(diagnostic(
            1,
            "ext.manifest.no_commands",
            "manifest defines 0 [[commands]]",
        ));
    }
    nested::check(&root, &sections, rows, schema == Some(2), issues);
    let mut names = HashSet::new();
    let mut headers = sections.iter().filter(|p| p.section == "[[commands]]");
    for row in rows {
        let fallback = Position::default();
        let pos = headers.next().unwrap_or(&fallback);
        let line = pos.header.max(1);
        fields(row, pos, true, issues);
        let name = command_name(row).unwrap_or_default();
        let tag = key_label(name);
        if name.is_empty() {
            issues.push(diagnostic(
                line,
                "ext.manifest.missing_cmd_name",
                "[[commands]] entry is missing 'name'",
            ))
        } else if !slug(name) || name.len() > 64 {
            issues.push(diagnostic(
                line,
                "ext.manifest.invalid_cmd_name",
                &format!("command name '{tag}' must match [a-z0-9][a-z0-9_-]*"),
            ))
        } else if !names.insert(name) {
            issues.push(diagnostic(
                line,
                "ext.manifest.duplicate_cmd",
                &format!("duplicate command name '{tag}'"),
            ))
        }
        if row
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
        {
            issues.push(diagnostic(
                line,
                "ext.manifest.missing_cmd_title",
                &format!("command '{tag}' is missing 'title'"),
            ));
        }
        if schema == Some(1) {
            check_argument_and_url(row, line, tag, issues);
        }
        let count = ["url", "open", "argv", "command", "applescript", "prompt"]
            .iter()
            .filter_map(|k| row.get(*k))
            .filter(|field| match field {
                Value::String(s) => !s.trim().is_empty(),
                Value::Array(args) => !args.is_empty(),
                _ => true,
            })
            .count();
        if count == 0 && schema == Some(1) {
            issues.push(diagnostic(
                line,
                "ext.manifest.missing_target",
                &format!("command '{tag}' must set one of url, argv, applescript, or prompt"),
            ));
        } else if count > 1 {
            issues.push(diagnostic(line,"ext.manifest.multiple_targets",&format!("command '{tag}' sets multiple targets (choose one of url, argv, applescript, prompt)")));
        }
    }
    issues.sort_by_key(|issue| issue["line"].as_u64());
    if issues.iter().any(|issue| issue["severity"] == "error") {
        return None;
    }
    let supported = if schema == Some(2) {
        crate::plugin::validate_manifest(raw)
    } else {
        parse(raw).map(|_| ())
    };
    if let Err(error) = supported {
        let code = match error.as_str() {
            "invalid command mode" | "invalid prompt mode" => "ext.manifest.invalid_mode",
            "expected direct executable and arguments" => "ext.manifest.forbidden_shell",
            "invalid argv" => "ext.manifest.empty_argv",
            "invalid model" => "ext.manifest.invalid_model",
            "invalid argument name" => "ext.manifest.invalid_arg_name",
            "at most one command argument" => "ext.manifest.too_many_args",
            _ if error.contains("URL") => "ext.manifest.unsafe_url",
            _ => "ext.manifest.invalid",
        };
        issues.push(diagnostic(
            1,
            code,
            "unsupported or invalid manifest declaration",
        ));
        return None;
    }
    Some((id.into(), rows.len()))
}

pub struct Report {
    pub success: bool,
    pub text: String,
}

fn report(path: &Path, json_output: bool) -> Report {
    let mut issues = Vec::new();
    let valid = match read_manifest(path, true) {
        Ok(raw) => check(&raw, &mut issues),
        Err(_) => {
            issues.push(diagnostic(
                1,
                "ext.trust.unreadable",
                "unreadable or unsafe manifest file",
            ));
            None
        }
    };
    let success = valid.is_some();
    let path = if path == Path::new(".") {
        "./switchblade.toml"
    } else if path.ends_with("manifest.toml") {
        "manifest.toml"
    } else {
        MANIFEST
    };
    let text = if json_output {
        let result = match valid {
            Some((slug, commands)) => {
                json!({"ok":true,"slug":slug,"commands":commands,"path":path,"warnings":issues})
            }
            None => json!({"ok":false,"path":path,"diagnostics":issues}),
        };
        format!("{result}\n")
    } else {
        let mut text = String::new();
        for issue in issues {
            if issue["severity"] == "warning" {
                text.push_str("warning: ");
            }
            writeln!(
                text,
                "{}:{}: {}",
                issue["line"],
                issue["code"].as_str().unwrap_or_default(),
                issue["message"].as_str().unwrap_or_default()
            )
            .unwrap();
        }
        if let Some((slug, count)) = valid {
            writeln!(text, "OK: {slug} ({count} commands)").unwrap();
        }
        text
    };
    Report { success, text }
}

pub fn cli(args: &[String]) -> Option<Result<Report, String>> {
    let [name, verb, tail @ ..] = args else {
        return None;
    };
    if !matches!(name.as_str(), "ext" | "extensions") || verb != "validate" {
        return None;
    }
    let mut paths = tail.iter().filter(|s| s.as_str() != "--json");
    match (paths.next(), paths.next()) {
        (Some(path), None) if !path.is_empty() && !path.starts_with("--") => Some(Ok(report(
            Path::new(path),
            tail.iter().any(|s| s == "--json"),
        ))),
        _ => Some(Err(USAGE.into())),
    }
}
