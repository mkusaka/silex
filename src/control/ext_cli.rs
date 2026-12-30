//! The extension CLI and ctl aliases share the same read-only icon catalog.

use serde_json::{Value, json};

const NAMES: &str = include_str!("../extensions/icons.txt");

fn format(args: &[String]) -> Option<bool> {
    let [command, op, flags @ ..] = args else {
        return None;
    };
    (matches!(command.as_str(), "ext" | "extensions") && op == "icons")
        .then(|| flags.iter().any(|flag| flag == "--json"))
}

pub fn text(args: &[String]) -> Option<&'static str> {
    (format(args) == Some(false)).then_some(NAMES)
}

pub fn icons(args: &[String]) -> Option<Value> {
    if format(args) != Some(true) {
        return None;
    }
    let names: Vec<_> = NAMES.lines().collect();
    Some(json!({"count": names.len(), "icons": names}))
}
