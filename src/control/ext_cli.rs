//! JSON catalog for read-only control queries. Standalone `ext icons`
//! keeps its flat output for existing packaging tools.

use serde_json::{Value, json};

pub fn icons(args: &[String]) -> Option<Value> {
    let [command, op, flag] = args else {
        return None;
    };
    if !matches!(command.as_str(), "ext" | "extensions") || op != "icons" || flag != "--json" {
        return None;
    }
    let names: Vec<_> = include_str!("../extensions/icons.txt").lines().collect();
    Some(json!({"count": names.len(), "icons": names}))
}
