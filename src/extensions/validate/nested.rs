//! Strict manifest diagnostics for sub-tables. Line hints are optional and
//! never drive execution or change the values parsed by the TOML decoder.
use super::{Json, Position, Value, diagnostic, key_label};

enum Kind {
    Bool,
    Text,
    Integer,
    Strings,
}
impl Kind {
    fn expected(&self, value: &Value) -> Option<&'static str> {
        match self {
            Self::Bool if value.as_bool().is_none() => Some("a boolean"),
            Self::Text if value.as_str().is_none() => Some("a string"),
            Self::Integer if value.as_integer().is_none() => Some("an integer"),
            Self::Strings
                if !value
                    .as_array()
                    .is_some_and(|xs| xs.iter().all(|s| s.as_str().is_some())) =>
            {
                Some("an array of strings")
            }
            _ => None,
        }
    }
}

fn table(value: &Value, pos: &Position, scope: &str, v2: bool, issues: &mut Vec<Json>) {
    let Some(table) = value.as_table() else {
        issues.push(diagnostic(
            pos.header.max(1),
            "ext.manifest.type_mismatch",
            "expected a table",
        ));
        return;
    };
    for (key, field) in table {
        let line = pos.line(key);
        let kind = match (scope, key.as_str()) {
            ("[capabilities]", "exec" | "network" | "clipboard_write" | "sensitive") => Kind::Bool,
            ("[capabilities]", "store" | "secrets" | "notify" | "selection") if v2 => Kind::Bool,
            ("[capabilities]", "http" | "open") if v2 => Kind::Strings,
            ("[capabilities]", "clipboard") if v2 => Kind::Text,
            ("[budget]", "memory_mb") | ("[[widgets]]", "refresh_s") => Kind::Integer,
            ("[[commands.arguments]]", "optional" | "required") => Kind::Bool,
            ("[[commands.arguments]]", "name" | "placeholder" | "title")
            | ("[[widgets]]", "name" | "title") => Kind::Text,
            _ => {
                issues.push(diagnostic(
                    line,
                    "ext.manifest.unknown_key",
                    &format!("unknown key '{}' in {scope}", key_label(key)),
                ));
                continue;
            }
        };
        if let Some(expected) = kind.expected(field) {
            issues.push(diagnostic(
                line,
                "ext.manifest.type_mismatch",
                &format!("'{key}' must be {expected}"),
            ));
            continue;
        }
        match (key.as_str(), field.as_integer()) {
            ("memory_mb", Some(n)) if !(16..=64).contains(&n) => {
                issues.push(diagnostic(
                    line,
                    "ext.manifest.invalid_budget",
                    &format!("memory_mb = {n} out of range (expected 16..=64)"),
                ));
            }
            ("refresh_s", Some(n)) if n < 60 => {
                let name = table
                    .get("name")
                    .and_then(Value::as_str)
                    .map(key_label)
                    .unwrap_or_default();
                issues.push(diagnostic(
                    pos.header.max(1),
                    "ext.manifest.invalid_widget_refresh",
                    &format!("widget '{name}' refresh_s = {n} must be at least 60"),
                ));
            }
            ("clipboard", _)
                if !matches!(field.as_str(), Some("none" | "write" | "read_write")) =>
            {
                issues.push(diagnostic(
                    line,
                    "ext.manifest.invalid_capability",
                    "expected clipboard grant none|write|read_write",
                ));
            }
            _ => {}
        }
    }
}

pub(super) fn check(
    root: &Value,
    sections: &[Position],
    rows: &[Value],
    v2: bool,
    issues: &mut Vec<Json>,
) {
    let fallback = Position::default();
    for (key, scope) in [("capabilities", "[capabilities]"), ("budget", "[budget]")] {
        if let Some(cap) = root.get(key) {
            let pos = sections
                .iter()
                .find(|p| p.section == scope)
                .unwrap_or(&fallback);
            table(cap, pos, scope, v2, issues);
            if !v2 && key == "budget" {
                issues.push(diagnostic(
                    pos.header.max(1),
                    "ext.manifest.unknown_key",
                    "unknown key '[budget]' in manifest",
                ));
            }
        }
    }
    let mut args = sections.iter().filter(|p| {
        matches!(
            p.section.as_str(),
            "[[commands.arguments]]" | "[[commands.args]]"
        )
    });
    for row in rows {
        if let Some(values) = row
            .get("arguments")
            .or_else(|| row.get("args"))
            .and_then(Value::as_array)
        {
            for arg in values {
                table(
                    arg,
                    args.next().unwrap_or(&fallback),
                    "[[commands.arguments]]",
                    v2,
                    issues,
                );
            }
        }
    }
    if v2 && let Some(widgets) = root.get("widgets").and_then(Value::as_array) {
        let mut headers = sections.iter().filter(|p| p.section == "[[widgets]]");
        for widget in widgets {
            table(
                widget,
                headers.next().unwrap_or(&fallback),
                "[[widgets]]",
                v2,
                issues,
            );
        }
    }
}
