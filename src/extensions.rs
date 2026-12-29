//! Local schema 1 manifests. Import and inspection never execute command targets.
use serde_json::{Value as Json, json};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use toml::Value;

const MANIFEST: &str = "switchblade.toml";

struct Pack {
    slug: String,
    title: String,
    sensitive: bool,
    commands: Vec<Command>,
}
struct Command {
    name: String,
    title: String,
    target: String,
    link: Option<String>,
}

fn slug(s: &str) -> bool {
    let valid = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    s.bytes().next().is_some_and(valid) && s.bytes().all(|b| valid(b) || matches!(b, b'_' | b'-'))
}

fn label<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or_else(|| format!("expected nonempty {key}"))
}

fn argument(c: &Value) -> Result<Option<&str>, String> {
    if c.get("arg").is_some() {
        if c.get("arguments").is_some() {
            return Err("multiple command arguments".into());
        }
        label(c, "arg")?;
        return Ok(Some("arg"));
    }
    let Some(args) = c.get("arguments") else {
        return Ok(None);
    };
    let args = args.as_array().ok_or("expected arguments array")?;
    if args.is_empty() {
        return Ok(None);
    }
    if args.len() != 1 {
        return Err("at most one command argument".into());
    }
    let name = label(&args[0], "name")?;
    if !slug(name) || matches!(name, "selection" | "clipboard") {
        return Err("invalid argument name".into());
    }
    Ok(Some(name))
}

fn template(raw: &str, arg: Option<&str>) -> Result<Option<String>, String> {
    if raw.contains(['\\', '\n', '\r', '\t']) {
        return Err("invalid URL".into());
    }
    let (scheme, rest) = raw.split_once("://").ok_or("expected absolute URL")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if !matches!(scheme, "http" | "https")
        || authority.is_empty()
        || authority.contains(['{', '}', '@'])
    {
        return Err("expected a fixed HTTP(S) host without user information".into());
    }
    let probe = url::Url::parse(raw).map_err(|_| "invalid URL")?;
    if !probe.has_host() {
        return Err("expected a URL host".into());
    }
    if raw.contains("{selection}") || raw.contains("{clipboard}") {
        return Ok(None);
    }
    let sub = if arg.is_some() { "{query}" } else { "" };
    let mut url = raw.replace("{arg}", sub).replace("{query}", sub);
    if let Some(name) = arg {
        url = url.replace(&format!("{{{name}}}"), sub);
    }
    if url.replace("{query}", "").contains(['{', '}']) {
        return Err("unknown URL placeholder".into());
    }
    Ok(Some(url))
}

fn parse(raw: &str) -> Result<Pack, String> {
    let m = toml::from_str::<Value>(raw).map_err(|_| "invalid manifest TOML")?;
    if m.get("schema").and_then(Value::as_integer) != Some(1) {
        return Err("expected schema = 1".into());
    }
    let id = label(&m, "slug")?;
    if !slug(id) {
        return Err("invalid extension slug".into());
    }
    let title = if m.get("title").is_some() {
        label(&m, "title")?
    } else {
        id
    };
    let mut sensitive = false;
    if let Some(caps) = m.get("capabilities") {
        let caps = caps.as_table().ok_or("expected capabilities table")?;
        if let Some(flag) = caps.get("sensitive") {
            sensitive = flag.as_bool().ok_or("expected boolean sensitive flag")?;
        }
    }
    let rows = m
        .get("commands")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
        .ok_or("expected commands")?;
    let mut commands = Vec::new();
    let mut names = HashSet::new();
    for c in rows {
        let name = label(c, "name")?;
        if !slug(name) || !names.insert(name) {
            return Err("invalid or duplicate command name".into());
        }
        let title = label(c, "title")?;
        let arg = argument(c)?;
        let mut targets = ["url", "argv", "applescript", "prompt"]
            .into_iter()
            .filter(|key| c.get(*key).is_some());
        let target = targets.next().ok_or("missing command target")?;
        if targets.next().is_some() {
            return Err("multiple command targets".into());
        }
        let link = match target {
            "url" => template(label(c, target)?, arg)?,
            "argv" => {
                let argv = c[target].as_array().ok_or("expected argv array")?;
                if argv
                    .first()
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
                    || argv.iter().any(|a| a.as_str().is_none())
                {
                    return Err("invalid argv".into());
                }
                None
            }
            _ => {
                if c[target].as_str().is_none_or(|s| s.trim().is_empty()) {
                    return Err("empty target".into());
                }
                if target == "prompt"
                    && c.get("mode")
                        .is_some_and(|m| !matches!(m.as_str(), Some("paste" | "result")))
                {
                    return Err("invalid prompt mode".into());
                }
                None
            }
        };
        commands.push(Command {
            name: name.into(),
            title: title.into(),
            target: target.into(),
            link,
        });
    }
    Ok(Pack {
        slug: id.into(),
        title: title.into(),
        sensitive,
        commands,
    })
}

fn read(path: &Path) -> Result<(Pack, String), String> {
    let mut raw = String::new();
    let file = if path.is_dir() {
        let primary = path.join(MANIFEST);
        if primary.exists() {
            primary
        } else {
            path.join("manifest.toml")
        }
    } else {
        path.to_path_buf()
    };
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("expected a regular extension manifest".into());
    }
    File::open(file)
        .map_err(|_| "cannot open manifest")?
        .take(1048577)
        .read_to_string(&mut raw)
        .map_err(|_| "cannot read UTF-8 manifest")?;
    if raw.len() > 1048576 {
        return Err("manifest exceeds 1 MiB".into());
    }
    Ok((parse(&raw)?, raw))
}
fn discover(config: &Path) -> Vec<Pack> {
    let mut packs = Vec::new();
    let mut seen = HashSet::new();
    for (directory, folder) in [("extensions", true), ("providers.d", false)] {
        let Ok(entries) = fs::read_dir(config.join(directory)) else {
            continue;
        };
        let mut paths = entries
            .flatten()
            .filter_map(|e| {
                let ty = e.file_type().ok()?;
                let p = e.path();
                ((folder && ty.is_dir())
                    || (!folder && ty.is_file() && p.extension().is_some_and(|x| x == "toml")))
                .then_some(p)
            })
            .collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            if let Ok((p, _)) = read(&path)
                && seen.insert(p.slug.clone())
            {
                packs.push(p);
            }
        }
    }
    packs
}

pub fn links(config: &Path) -> Vec<(String, String, String)> {
    discover(config)
        .into_iter()
        .filter(|p| !p.sensitive)
        .flat_map(|p| p.commands)
        .filter_map(|c| Some((c.name, c.title, c.link?)))
        .collect()
}

fn describe(p: &Pack) -> Json {
    let commands = p
        .commands
        .iter()
        .map(|c| {
            json!({"id":format!("ext:{}/{}",p.slug,c.name),"title":c.title,
        "target":c.target,"available":!p.sensitive&&c.link.is_some()})
        })
        .collect::<Vec<_>>();
    json!({"slug":p.slug,"title":p.title,"sensitive":p.sensitive,"commands":commands})
}

fn install(config: &Path, p: &Pack, raw: &str) -> Result<(), String> {
    let parent = config.join("extensions");
    fs::create_dir_all(&parent).map_err(|_| "cannot create extensions directory")?;
    let dest = parent.join(&p.slug);
    fs::create_dir(&dest).map_err(|_| "extension already exists or is inaccessible")?;
    let tmp = dest.join(".new");
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(raw.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dest.join(MANIFEST))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(dest);
        return Err("cannot store manifest".into());
    }
    Ok(())
}

pub fn cli(args: &[String], config: &Path) -> Result<String, String> {
    let words = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect::<Vec<_>>();
    match words.as_slice() {
        ["list"] => Ok(Json::Array(discover(config).iter().map(describe).collect()).to_string()),
        ["inspect", id] if slug(id) && !Path::new(id).exists() => discover(config)
            .iter()
            .find(|p| p.slug == *id)
            .map(|p| describe(p).to_string())
            .ok_or_else(|| "unknown extension".into()),
        [op @ ("inspect" | "validate" | "install"), path] => {
            let (p, raw) = read(Path::new(path))?;
            if *op == "install" {
                install(config, &p, &raw)?;
            }
            Ok(describe(&p).to_string())
        }
        _ => Err("expected ext list, inspect SLUG, validate PATH or install PATH".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PACK: &str = r#"schema=1
slug="docs"
title="Documentation"
[[commands]]
name="find"
title="Find"
url="https://example.org/?q={q}"
[[commands.arguments]]
name="q"
placeholder="Topic"
"#;
    #[test]
    fn validate_and_normalize() {
        let p = parse(PACK).unwrap();
        assert_eq!(
            p.commands[0].link.as_deref(),
            Some("https://example.org/?q={query}")
        );
        assert_eq!(
            template("https://example.org/{arg}", None)
                .unwrap()
                .as_deref(),
            Some("https://example.org/")
        );
        assert!(
            template("https://example.org/{selection}", None)
                .unwrap()
                .is_none()
        );
        assert!(template("https://{query}.example.org/", Some("arg")).is_err());
        assert!(template("file:///example", None).is_err());
        assert!(parse(&PACK.replace("docs", "../escape")).is_err());
        assert!(parse(&PACK.replace("url=", "argv=['echo']\nurl=")).is_err());
        assert!(parse(&PACK.replace("schema=1", "schema=2")).is_err());
    }
    #[test]
    fn install_and_inspect() {
        let root = std::env::temp_dir().join(format!("silex-pack-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let src = root.join("example.toml");
        fs::write(&src, PACK).unwrap();
        let install = ["install".into(), src.to_string_lossy().into_owned()];
        let result = cli(&install, &root).unwrap();
        assert!(result.contains("ext:docs/find"));
        assert!(cli(&install, &root).is_err());
        assert_eq!(links(&root).len(), 1);
        let sensitive = PACK.replace(
            "[[commands]]",
            "[capabilities]\nsensitive=true\n[[commands]]",
        );
        fs::write(root.join("extensions/docs/switchblade.toml"), sensitive).unwrap();
        assert!(links(&root).is_empty());
        let provider = root.join("providers.d");
        fs::create_dir(&provider).unwrap();
        fs::write(provider.join("local.toml"), PACK.replace("docs", "other")).unwrap();
        assert_eq!(links(&root).len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
