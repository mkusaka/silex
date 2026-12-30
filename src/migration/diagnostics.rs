//! Keep only bounded labels and fixed reasons from rejected records. Dynamic
//! expressions are never evaluated or included in the serialized report.
use super::{Value, json, scalar};

fn rejected(label: &str, reason: &str, special: bool) -> Value {
    let label = if label.len() > 160 {
        format!("{}…", &label[..label.floor_char_boundary(156)])
    } else {
        label.to_owned()
    };
    json!({"name":label,"migration_skip":reason,"migration_special":special})
}

pub(super) fn text_expander(item: &Value) -> Value {
    let label = ["label", "abbreviation"]
        .iter()
        .filter_map(|k| item[*k].as_str())
        .find(|s| !s.trim().is_empty())
        .unwrap_or("TextExpander snippet");
    let (reason, special) = if item
        .get("snippetType")
        .is_some_and(|s| s.as_i64() != Some(0))
    {
        ("Non-plain-text or script snippet", true)
    } else if item["plainText"].as_str().is_none() {
        ("Missing plainText", false)
    } else {
        ("uses unsupported TextExpander macro", true)
    };
    rejected(label, reason, special)
}

pub(super) fn espanso(lines: &[&str]) -> Value {
    let mut label = None;
    let mut trigger = None;
    let mut rejected_as = None;
    let mut invalid = "Missing trigger or replace";
    let level = super::indent(lines[0]) + 2;
    for (i, line) in lines.iter().enumerate() {
        if i != 0 && super::indent(line) != level {
            continue;
        }
        let line = line.trim_start();
        let Some((name, value)) = line.strip_prefix("- ").unwrap_or(line).split_once(':') else {
            continue;
        };
        let v = value.trim();
        match name {
            "trigger" => trigger = scalar(v),
            "label" => label = scalar(v),
            "replace" if scalar(v).is_none() => invalid = "Invalid replace value",
            "vars" if v != "[]" => {
                rejected_as.get_or_insert("uses vars (dynamic/shell/script)");
            }
            "shell" | "script" => {
                rejected_as.get_or_insert("uses shell or script");
            }
            "regex" => {
                rejected_as.get_or_insert("uses regex trigger");
            }
            "form" | "form_fields" => {
                rejected_as.get_or_insert("uses interactive form");
            }
            "image_path" => {
                rejected_as.get_or_insert("uses image_path");
            }
            "html" | "markdown" => {
                rejected_as.get_or_insert("uses html or markdown replacement");
            }
            _ => (),
        }
    }
    let label = label.or(trigger);
    rejected(
        label.as_deref().unwrap_or("Espanso match"),
        rejected_as.unwrap_or(invalid),
        rejected_as.is_some(),
    )
}
