//! C-locale output from pactl versions without JSON. Only top-level fields
//! identify endpoints. Nested labels and property values are never commands.
use super::{Kind, Result, Value, valid};
use serde_json::json;
use std::collections::HashSet;

const INVALID: &str = "Invalid pactl endpoint list";

pub(super) fn parse(raw: &str, kind: Kind) -> Result<Vec<Value>> {
    let prefix = if kind == Kind::Output {
        "Sink #"
    } else {
        "Source #"
    };
    let mut rows = Vec::new();
    let mut names = HashSet::new();
    for line in raw.lines().filter(|line| !line.trim().is_empty()) {
        if let Some(index) = line.strip_prefix(prefix) {
            if index.parse::<u32>().is_err() || rows.len() >= 256 {
                return Err(INVALID.into());
            }
            rows.push(json!({}));
            continue;
        }
        let row = rows.last_mut().ok_or(INVALID)?;
        let field = line
            .strip_prefix('\t')
            .or_else(|| line.strip_prefix("    "))
            .ok_or(INVALID)?;
        if let Some(name) = field.strip_prefix("Name: ") {
            if !row["name"].is_null()
                || !valid(name)
                || name.chars().any(char::is_whitespace)
                || !names.insert(name)
            {
                return Err(INVALID.into());
            }
            row["name"] = json!(name);
        } else if let Some(label) = field.strip_prefix("Description: ") {
            row["description"] = json!(label);
        } else if let Some(mute) = field.strip_prefix("Mute: ") {
            if matches!(mute, "yes" | "no") {
                row["mute"] = json!(mute == "yes");
            }
        } else if let Some(channels) = field.strip_prefix("Volume: ") {
            let peak = channels
                .split_ascii_whitespace()
                .filter_map(|part| part.strip_suffix('%')?.parse::<u32>().ok())
                .max();
            if let Some(peak) = peak {
                row["volume"] = json!({"peak":{"value_percent":peak}});
            }
        } else if let Some(sink) = field.strip_prefix("Monitor of Sink: ") {
            row["monitor_of_sink"] = json!(sink);
        } else if let Some((key @ ("device.bus" | "device.class"), value)) =
            field.trim_start().split_once(" = ")
        {
            row["properties"][key] = json!(value.trim_matches('"'));
        }
    }
    if names.len() != rows.len() {
        return Err(INVALID.into());
    }
    Ok(rows)
}

pub(super) fn default_name(raw: &str, kind: Kind) -> Option<String> {
    let prefix = if kind == Kind::Output {
        "Default Sink: "
    } else {
        "Default Source: "
    };
    let mut names = raw.lines().filter_map(|line| line.strip_prefix(prefix));
    let first = names.next()?;
    names.next().is_none().then(|| first.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_or_missing_identifiers_are_rejected() {
        for raw in [
            "Source #1\n\tName: wrong-direction",
            "Sink #?\n\tName: invalid",
            "Sink #1\n\t\tName: nested",
            "Sink #1\n\tName: first\n\tName: second",
            "Sink #1\n\tName: first\nSink #2\n\tName: first",
            "Sink #1\n\tName: --help",
        ] {
            assert!(parse(raw, Kind::Output).is_err());
        }
        assert!(default_name("Default Sink: one\nDefault Sink: two", Kind::Output).is_none());
    }
}
