//! Untrusted guest and manifest symbols share a local allowlist.
use super::{Json, json};

pub(super) fn icon(name: &str) -> Option<&str> {
    (name.len() <= 64
        && include_str!("extensions/icons.txt")
            .lines()
            .any(|s| s == name))
    .then_some(name)
}
pub(super) fn tint(name: &str) -> Option<&'static str> {
    if name.len() > 32 {
        return None;
    }
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "orange" | "yellow" | "amber" => "amber",
        "violet" | "purple" => "purple",
        "cyan" | "teal" => "teal",
        "grey" | "mono" | "gray" => "gray",
        "accent" => "accent",
        "green" => "green",
        "red" => "red",
        "blue" => "blue",
        _ => return None,
    })
}

#[derive(Default, Clone)]
pub(super) struct Style {
    icon: Option<String>,
    tint: Option<&'static str>,
    title: Option<String>,
}

impl Style {
    pub fn inherit(&self, row: &toml::Value) -> Self {
        let field = |k: &str| row.get(k).and_then(toml::Value::as_str);
        Self {
            icon: field("icon")
                .and_then(icon)
                .map(str::to_owned)
                .or_else(|| self.icon.clone()),
            tint: field("tint").and_then(tint).or(self.tint),
            title: field("title")
                .map(super::sanitized)
                .filter(|title| !title.is_empty())
                .or_else(|| self.title.clone()),
        }
    }
    pub fn widget(&self, metadata: &mut Json, guest_icon: Option<&str>) {
        if metadata["title"].as_str().is_none_or(str::is_empty)
            && let Some(title) = &self.title
        {
            metadata["title"] = json!(title);
        }
        metadata["icon"] = json!(
            guest_icon
                .and_then(icon)
                .or(self.icon.as_deref())
                .unwrap_or("puzzlepiece.extension.fill")
        );
        if let Some(tint) = self.tint {
            metadata["tint"] = json!(tint);
        }
    }
    pub fn apply(&self, rows: &mut [Json]) {
        for row in rows {
            if let Some(name) = &self.icon
                && row.get("icon").is_none()
            {
                row["icon"] = json!(name);
            }
            if let Some(value) = self.tint
                && row.get("tint").is_none()
            {
                row["tint"] = json!(value);
            }
        }
    }
}
#[test]
fn item_overrides_trigger_overrides_manifest() {
    let mut rows = [json!({}), json!({"icon":"number","tint":"red"})];
    let defaults = Style::default()
        .inherit(&toml::from_str("icon='circle.lefthalf.filled'\ntint='amber'").unwrap());
    defaults
        .inherit(&toml::from_str("icon='https://example.invalid/i'\ntint='cyan'").unwrap())
        .apply(&mut rows);
    assert_eq!(
        rows[0],
        json!({"icon":"circle.lefthalf.filled","tint":"teal"})
    );
    assert_eq!(rows[1], json!({"icon":"number","tint":"red"}));
}
