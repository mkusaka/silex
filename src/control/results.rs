//! Control search exposes templates. Launching an item still uses the desktop resolver.
use crate::{Action, Launcher, Row, productivity};
use serde_json::Value;

pub(super) fn link(row: &Row, argument: &str, exact: bool) -> Option<Row> {
    let Action::Open(template) = &row.action else {
        return None;
    };
    let (title, detail, url) = if !argument.is_empty() {
        if !template.contains("{query}") {
            return None;
        }
        (
            format!("Search {} for \"{argument}\"", row.title),
            row.title.clone(),
            template.replace("{query}", &productivity::encode(argument)),
        )
    } else {
        let detail = if !exact || template.contains("{query}") {
            // A title match displays the host, including an explicit port.
            let rest = template
                .strip_prefix("https://")
                .or_else(|| template.strip_prefix("http://"))
                .unwrap_or(template);
            rest.strip_prefix("www.")
                .unwrap_or(rest)
                .split(['/', '?', '#'])
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(template)
                .to_owned()
        } else {
            template.clone()
        };
        (row.title.clone(), detail, template.clone())
    };
    Some(Row {
        title,
        detail,
        key: format!("ql:{}", row.detail.to_lowercase()),
        kind: "quicklink",
        action: Action::Open(url),
    })
}

fn snippet(app: &Launcher, keyword: &str) -> Option<Row> {
    let items =
        productivity::control(&app.home.join("config"), app.demo, "snippets.list", &[]).ok()?;
    let item = items.as_array()?.iter().find(|s| {
        s["keyword"]
            .as_str()
            .is_some_and(|k| productivity::same_keyword(k, keyword))
    })?;
    let detail = item["keyword"].as_str()?;
    let key = format!("snip:{}", detail.to_lowercase());
    if app.profile.hidden().contains(&key)
        || app.profile.hidden().contains(&format!("snippet:{detail}"))
    {
        return None;
    }
    Some(Row {
        kind: "snippet",
        key,
        title: item["name"].as_str()?.to_owned(),
        detail: detail.into(),
        action: Action::Copy(item["content"].as_str()?.into()),
    })
}

pub(super) fn search(app: &Launcher, query: &str, limit: usize) -> Vec<Value> {
    let limit = if limit == 0 { 10 } else { limit.min(50) };
    let hits = app.search(query, limit);
    let q = query.trim();
    if app.mode != "root" || q.is_empty() || query.len() > 4096 || q.contains(['\n', '\r']) {
        return hits.iter().map(Row::wire).collect();
    }
    let (keyword, argument) = q
        .split_once([' ', '\t'])
        .map_or((q, ""), |(key, arg)| (key, arg.trim()));
    let mut rows = Vec::new();
    let mut matched = false;
    // Only fetch a stored template when the ranked list contains its keyword.
    let exact = |kind| {
        hits.iter()
            .any(|row| row.kind == kind && productivity::same_keyword(&row.detail, keyword))
    };
    if (exact("quicklink") || q.contains('\t'))
        && let Some(row) = app.preference_rows().iter().rev().find(|row| {
            row.kind == "quicklink"
                && productivity::same_keyword(&row.detail, keyword)
                && !app.profile.hidden().contains(&row.key)
        })
    {
        matched = true;
        if let Some(link) = link(row, argument, true)
            && !app.profile.hidden().contains(&link.key)
        {
            rows.push(link);
        }
    }
    if argument.is_empty()
        && (exact("snippet") || keyword.starts_with(';'))
        && let Some(row) = snippet(app, keyword)
    {
        rows.push(row);
        matched = true;
    }
    if !matched {
        return hits.iter().map(Row::wire).collect();
    }
    if argument.is_empty() {
        rows.extend(hits.into_iter().filter(|row| {
            !matches!(row.kind, "snippet" | "quicklink" | "dictionary")
                && !matches!(row.action, Action::Ask(_))
        }));
    }
    for fallback in app.fallback_rows(q, limit) {
        if rows.len() >= limit {
            break;
        }
        if !rows.iter().any(|row| row.key == fallback.key) {
            rows.push(fallback);
        }
    }
    rows.iter().take(limit).map(Row::wire).collect()
}
