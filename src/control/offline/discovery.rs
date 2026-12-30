//! Data-only description of the v0.1.3 URL catalog. It grants no authority to
//! execute the advertised commands. Untrusted navigation still uses links::parse.
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn records(raw: &str) -> impl Iterator<Item = std::str::Split<'_, char>> {
    raw.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        fields.next()?.contains(super::platform()).then_some(fields)
    })
}

pub(crate) fn describe() -> Value {
    let mut policies = BTreeMap::new();
    let mut views = Vec::new();
    for mut fields in records(include_str!("discovery.tsv")) {
        let (Some(kind), Some(id), Some(policy)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        match kind {
            "action" => {
                policies.insert(id, policy);
            }
            "mode" => views.push(json!({
                "id": id, "url": format!("switchblade://mode/{id}"),
                "accepts_query": policy == "query", "accepts_tab": policy == "tab",
            })),
            _ => (),
        }
    }
    let mut commands = Vec::new();
    for mut fields in records(include_str!("commands.tsv")) {
        let (Some(slug), Some(title)) = (fields.next(), fields.next()) else {
            continue;
        };
        let id = slug.strip_prefix("cmd:").unwrap_or(slug);
        let policy = policies.get(slug).copied().unwrap_or("deny");
        let url = match policy {
            "open" | "stage" | "run" => format!("switchblade://command/{id}"),
            _ => String::new(),
        };
        commands.push(json!({"id":id,"slug":slug,"title":title,"url":url,"policy":policy}));
    }
    let mut tabs = vec![
        "general",
        "search",
        "appearance",
        "hotkeys",
        "clipboard",
        "extensions",
        "opencode",
    ];
    if cfg!(any(target_os = "macos", windows)) {
        tabs.push("permissions");
    }
    tabs.extend(["updates", "labs"]);
    json!({"views":views, "commands":commands, "settings_tabs":tabs})
}
