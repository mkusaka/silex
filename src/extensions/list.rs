//! The public listing exposes target kinds and logical manifest identifiers only.
use super::*;
use std::{collections::BTreeMap, fmt::Write};

fn demo_packs() -> Result<Vec<Pack>, String> {
    let mut packs = Vec::new();
    for manifest in registry::BUNDLED {
        let mut pack = parse(manifest)?;
        if !cfg!(target_os = "macos")
            && matches!(pack.slug.as_str(), "cleanshot" | "spotify" | "speedtest")
        {
            continue;
        }
        pack.source = "demo";
        packs.push(pack);
    }
    Ok(packs)
}

fn summary(config: &Path, demo: bool, json: bool) -> Result<String, String> {
    let catalog = if demo {
        demo_packs()?
    } else {
        registry::registry(config)
    };
    let mut packs = Vec::new();
    let mut commands = Vec::new();
    for pack in catalog {
        let slug = pack.slug;
        let source = pack.source;
        let origin = if demo { "bundled" } else { source };
        packs.push(json!({"slug":slug, "title":pack.title, "source":source,
            "commands":pack.commands.len(), "manifest":format!("{origin}:{slug}")}));
        for command in pack.commands {
            commands.push(json!({"key":format!("ext:{slug}/{}",command.name), "pack":slug,
                "title":command.title, "source":source, "target":command.target, "tint":command.tint}));
        }
    }
    if !demo {
        let mut counts = BTreeMap::<String, usize>::new();
        for (id, title, _) in crate::plugin::catalog(config.parent().unwrap_or(config)) {
            if let Some((slug, _)) = id.trim_start_matches("ext:").split_once('/') {
                *counts.entry(slug.into()).or_default() += 1;
                commands.push(
                    json!({"key":id, "pack":slug, "title":title, "source":"user",
                    "target":"wasm", "tint":"accent"}),
                );
            }
        }
        for (slug, count) in counts {
            packs.push(json!({"slug":slug,"title":slug,"source":"user",
                "commands":count,"manifest":format!("user:{slug}")}));
        }
    }
    if json {
        let data = json!({"ok":true,"data":{"packs":packs,"commands":commands}});
        return Ok(format!("{data}\n"));
    }
    if commands.is_empty() {
        return Ok("0 extensions discovered\n".into());
    }
    let mut out = String::new();
    for row in commands {
        let [key, title, source, target] = ["key", "title", "source", "target"]
            .map(|field| row[field].as_str().unwrap_or_default());
        writeln!(out, "{key}\t{title}\t{source}\t{target}").unwrap();
    }
    Ok(out)
}

pub fn list_cli(args: &[String], config: &Path, demo: bool) -> Option<Result<String, String>> {
    let (name, tail) = args.split_first()?;
    if !matches!(name.as_str(), "ext" | "extensions") {
        return None;
    }
    let flags = match tail {
        [op, flags @ ..] if op == "list" => flags,
        [] => tail,
        _ => return None,
    };
    if !flags
        .iter()
        .all(|arg| matches!(arg.as_str(), "--demo" | "--json"))
    {
        return None;
    }
    Some(summary(
        config,
        demo || flags.iter().any(|f| f == "--demo"),
        flags.iter().any(|f| f == "--json"),
    ))
}
