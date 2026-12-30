//! The extension CLI and ctl aliases share the same read-only icon catalog.

use serde_json::{Value, json};

const NAMES: &str = include_str!("../extensions/icons.txt");

pub fn text(args: &[String]) -> Option<&'static str> {
    match args {
        [command, op] if matches!(command.as_str(), "ext" | "extensions") && op == "icons" => {
            Some(NAMES)
        }
        _ => None,
    }
}

pub fn icons(args: &[String]) -> Option<Value> {
    let [command, op, flag] = args else {
        return None;
    };
    if !matches!(command.as_str(), "ext" | "extensions") || op != "icons" || flag != "--json" {
        return None;
    }
    let names: Vec<_> = NAMES.lines().collect();
    Some(json!({"count": names.len(), "icons": names}))
}
