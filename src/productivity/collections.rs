//! Unexpanded templates and metadata on the control protocol.
use super::*;
use serde_json::Value;

pub fn starter_snippets() -> Vec<Entry> {
    [
                (";date","Today's Date","{date}"),
                (";standup","Standup Update","Standup · {day}, {date}\n\nYesterday:\n- \n\nToday:\n- \n\nBlockers:\n- None"),
                (";sig","Email Sign-off","Thanks so much,\n\nBest regards"),
                (";bug","Bug Report","**Steps to reproduce**\n1. \n\n**Expected**\n\n**Actual**\n{clipboard}\n\nReported {date} at {time}"),
                (";meet","Meeting Notes","# Meeting Notes · {day} {date} · {time}\n\nAttendees:\n\nNotes:\n- \n\nAction items:\n- [ ] "),
                (";due","Follow-up Note",r#"Follow up · {date format="EEE, MMM d" offset=+1w} at {time format="h:mm a"}
- {cursor}
- Context: {clipboard}"#),
            ].into_iter().map(|(k,n,v)|(k.into(),n.into(),v.into())).collect()
}

pub(crate) fn initial_snippets() -> String {
    let mut raw = format!("{HEADER}\n");
    for ((k, n, v), symbol) in starter_snippets().into_iter().zip([
        "calendar",
        "person.2.wave.2",
        "signature",
        "ladybug",
        "list.bullet.clipboard",
        "clock.badge.checkmark",
    ]) {
        raw.push_str(&format!("{k}\t{n}\t{symbol}\t{}\n", escape(&v)));
    }
    raw
}

pub(crate) fn records(raw: &str, links: bool) -> Vec<Value> {
    if !links {
        return raw
            .lines()
            .filter_map(|line| {
                let (keyword, name, content) = snippet(line)?;
                let symbol = unescape(line.split('\t').nth(2).unwrap_or_default());
                let symbol = if symbol.trim().is_empty() {
                    "text.quote"
                } else {
                    symbol.trim()
                };
                Some(json!({"keyword":keyword,"name":name,"content":content,"symbol":symbol}))
            })
            .collect();
    }
    let mut metadata = BTreeMap::new();
    for line in raw.lines() {
        let mut fields = line.split('\t').map(str::trim);
        let Some(keyword) = fields.next() else {
            continue;
        };
        if let Some(url) = fields.nth(1)
            && allowed(url)
        {
            metadata.insert(
                keyword.to_lowercase(),
                (
                    fields.next().filter(|s| !s.is_empty()).unwrap_or("globe"),
                    fields.next().unwrap_or(""),
                ),
            );
        }
    }
    merged(raw)
        .into_iter()
        .map(|(keyword, name, url)| {
            let key = keyword.to_lowercase();
            let icon = match key.as_str() {
                "g" => Some("magnifyingglass"),
                "gh" => Some("chevron.left.forwardslash.chevron.right"),
                "yt" => Some("play.rectangle"),
                "map" => Some("map"),
                "wiki" => Some("book"),
                "mdn" => Some("doc.text.magnifyingglass"),
                "npm" => Some("shippingbox"),
                "rs" => Some("wrench.and.screwdriver"),
                "so" => Some("questionmark.bubble"),
                "x" => Some("bubble.left"),
                _ => None,
            };
            let (symbol, app) = metadata
                .get(&key)
                .copied()
                .unwrap_or((icon.unwrap_or("globe"), ""));
            json!({"keyword":keyword,"name":name,"url":url,"symbol":symbol,"app":app,
               "takes_query":url.contains("{query}"),"builtin":icon.is_some()})
        })
        .collect()
}

fn find<'a>(rows: &'a [Value], key: &str) -> Option<&'a Value> {
    rows.iter().find(|row| {
        row["keyword"]
            .as_str()
            .is_some_and(|k| same_keyword(k, key))
    })
}

fn add_link(raw: &str, rows: &[Value], key: &str, args: &[String]) -> Result<String, String> {
    let (url, opts) = args.split_first().ok_or("URL is required")?;
    let mut fields = BTreeMap::new();
    for pair in opts.chunks(2) {
        let [flag, value] = pair else {
            return Err("missing quicklink option".into());
        };
        if !matches!(
            flag.as_str(),
            "--name" | "--symbol" | "--app" | "--orig-keyword"
        ) || value.starts_with("--")
            || (flag == "--orig-keyword" && fields.contains_key(flag.as_str()))
        {
            return Err("invalid quicklink option".into());
        }
        fields.insert(flag.as_str(), value.as_str());
    }
    let old = fields.get("--orig-keyword").copied().unwrap_or("");
    let prior = find(rows, old);
    if let Some(existing) = find(rows, key)
        && !same_keyword(old, key)
    {
        return Err(format!(
            "Keyword \"{key}\" is already used by {}",
            existing["name"]
        ));
    }
    let field = |flag: &str, column: &str| {
        fields
            .get(flag)
            .copied()
            .or_else(|| prior.and_then(|r| r[column].as_str()))
    };
    customize_link(
        raw,
        key,
        field("--name", "name")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(key),
        url,
        field("--symbol", "symbol").unwrap_or("globe").trim(),
        field("--app", "app").unwrap_or("").trim(),
        // An unknown original is a create request. A taken destination still fails above.
        if prior.is_some() { old } else { "" },
    )
}

#[test]
fn renaming_a_missing_original_creates_only_if_the_destination_is_free() {
    let args = ["https://example.invalid/docs", "--orig-keyword", "gone"].map(String::from);
    let now = add_link("", &records("", true), "manual", &args).unwrap();
    let rows = records(&now, true);
    assert_eq!(find(&rows, "manual").unwrap()["name"], "manual");
    assert!(add_link(&now, &rows, "manual", &args).is_err());
}

pub(crate) fn preview(body: &str) -> String {
    let line = body
        .lines()
        .map(|s| s.replace("{cursor}", ""))
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let line = line.trim();
    if line.len() > 80 {
        format!("{}…", &line[..line.floor_char_boundary(79)])
    } else {
        line.into()
    }
}

fn generated(rows: &[Value], body: &str) -> String {
    let word: String = body
        .chars()
        .skip_while(|c| !c.is_alphanumeric())
        .take_while(|c| c.is_alphanumeric())
        .take(12)
        .collect();
    let base = format!(
        ";{}",
        if word.is_empty() {
            "snip".into()
        } else {
            word.to_lowercase()
        }
    );
    let mut candidate = base.clone();
    for i in 2.. {
        if find(rows, &candidate).is_none() {
            break;
        }
        candidate = format!("{base}{i}");
    }
    candidate
}

pub(crate) fn control(
    config: &Path,
    demo: bool,
    cmd: &str,
    args: &[String],
) -> Result<Value, String> {
    let (collection, verb) = cmd.split_once('.').ok_or("missing operation")?;
    let links = match collection {
        "quicklinks" => true,
        "snippets" => false,
        _ => return Err("unknown collection".into()),
    };
    let write = verb != "list";
    if demo && write {
        return Err("profile writes disabled in demo".into());
    }
    let path = config.join(format!("{collection}.tsv"));
    let _lock = write.then(|| lock(config)).transpose()?;
    let failed = || format!("Could not read {collection}");
    let existing = if demo {
        None
    } else {
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= 8 << 20 => {
                Some(fs::read_to_string(&path).map_err(|_| failed())?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            _ => return Err(failed()),
        }
    };
    let raw = existing.unwrap_or_else(|| {
        if links {
            String::new()
        } else {
            initial_snippets()
        }
    });
    let rows = records(&raw, links);
    if !write {
        if !args.is_empty() && args != ["--json"] {
            return Err("unexpected list argument".into());
        }
        return Ok(Value::Array(rows));
    }
    let (keyword, tail) = args.split_first().ok_or("keyword is required")?;
    let mut key = keyword.trim().to_owned();
    let updated = match (verb, tail) {
        ("remove", []) => {
            if key.is_empty() {
                return Err("keyword is required".into());
            }
            if find(&rows, &key).is_none() {
                return Err(format!(
                    "{} not found: {key}",
                    if links { "quicklink" } else { "snippet" }
                ));
            }
            edit(&raw, links, &key, None)?
        }
        ("add", _) if links => add_link(&raw, &rows, &key, tail)?,
        ("add", [name, body @ ..]) if !body.is_empty() => {
            let content = body.join(" ");
            if content.trim().is_empty() {
                return Err("content is required".into());
            }
            if key.is_empty() {
                key = generated(&rows, &content);
            }
            if let Some(existing) = find(&rows, &key) {
                return Err(format!(
                    "\"{key}\" already expands {}",
                    existing["name"].as_str().unwrap_or_default()
                ));
            }
            let title = if name.trim().is_empty() {
                preview(&content)
            } else {
                name.to_owned()
            };
            // Stored control snippets can exceed the automatic expansion limit.
            edit_metadata(&raw, false, &key, Some((&title, &content)), None, None)?
        }
        _ => return Err("invalid collection operation".into()),
    };
    let response = if verb == "remove" {
        json!({"removed":key})
    } else {
        find(&records(&updated, links), &key)
            .cloned()
            .ok_or("invalid entry")?
    };
    if updated.len() > 8 << 20 {
        return Err("collection too large".into());
    }
    crate::save(&path, &updated).map_err(|_| "could not save collection")?;
    Ok(response)
}
