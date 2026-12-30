//! Local schema 1 manifests. Import and inspection never execute command targets.
use serde_json::{Value as Json, json};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use toml::Value;
pub mod lifecycle;
mod list;
pub use list::list_cli;
mod registry;
mod runtime;
pub mod speedtest;
pub mod validate;
pub(crate) use registry::disabled;
pub use registry::{command, installed};
pub use runtime::{Inputs, Plan};

const MANIFEST: &str = "switchblade.toml";

struct Pack {
    source: &'static str,
    slug: String,
    title: String,
    sensitive: bool,
    commands: Vec<Command>,
}
#[derive(Clone)]
pub struct Command {
    pub speed: Option<speedtest::Tool>,
    pub argument: Option<String>,
    pub placeholder: String,
    pub optional: bool,
    pub mode: String,
    parts: Vec<String>,
    input: String,
    model: String,
    tint: String,
    keywords: String,
    name: String,
    pub title: String,
    pub target: String,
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

pub(crate) fn manifest_slug(doc: &Value) -> Option<&str> {
    doc.get("slug")
        .or_else(|| doc.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
}

pub(crate) fn command_name(row: &Value) -> Option<&str> {
    ["name", "id", "slug"]
        .into_iter()
        .find_map(|key| row.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
}

fn shorthand(c: &Value) -> Result<Option<&str>, String> {
    let mut placeholder = None;
    for key in ["arg", "argument"] {
        if let Some(field) = c.get(key) {
            let text = field.as_str().ok_or("expected string argument")?.trim();
            if !text.is_empty() {
                if placeholder.is_some() || c.get("arguments").or_else(|| c.get("args")).is_some() {
                    return Err("multiple command arguments".into());
                }
                placeholder = Some(label(c, key)?);
            }
        }
    }
    Ok(placeholder)
}

fn argument(c: &Value) -> Result<Option<&str>, String> {
    if shorthand(c)?.is_some() {
        return Ok(Some("arg"));
    }
    let Some(args) = c.get("arguments").or_else(|| c.get("args")) else {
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
    if raw.len() > 4096
        || raw.chars().any(char::is_whitespace)
        || raw.contains(['\\', '\n', '\r', '\t'])
    {
        return Err("invalid URL".into());
    }
    let (scheme, rest) = raw.split_once("://").ok_or("expected absolute URL")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if !matches!(scheme, "http" | "https" | "cleanshot" | "hex")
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
    let id = manifest_slug(&m).ok_or("expected nonempty slug")?;
    if !slug(id) {
        return Err("invalid extension slug".into());
    }
    let title = if m.get("title").is_some() {
        label(&m, "title")?
    } else if m.get("name").is_some() {
        label(&m, "name")?
    } else {
        id
    };
    let validate_tint = |node: &Value| -> Result<(), String> {
        if node.get("tint").is_some_and(|v| {
            !matches!(
                v.as_str(),
                Some("accent" | "green" | "amber" | "red" | "blue" | "purple" | "teal" | "gray")
            )
        }) {
            return Err("invalid tint".into());
        }
        Ok(())
    };
    validate_tint(&m)?;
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
        validate_tint(c)?;
        if ["shell", "bash", "sh"]
            .iter()
            .any(|key| c.get(*key).is_some())
        {
            return Err("expected direct argv".into());
        }
        let name = command_name(c).ok_or("expected nonempty name")?;
        if !slug(name) || !names.insert(name) {
            return Err("invalid or duplicate command name".into());
        }
        let title = label(c, "title")?;
        let arg = argument(c)?;
        let mut targets = ["url", "open", "argv", "command", "applescript", "prompt"]
            .into_iter()
            .filter(|key| c.get(*key).is_some());
        let target = targets.next().ok_or("missing command target")?;
        if targets.next().is_some() {
            return Err("multiple command targets".into());
        }
        let field = target;
        let target = match field {
            "open" => "url",
            "command" => "argv",
            t => t,
        };
        let mode = c
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or(if target == "prompt" {
                "result"
            } else {
                "compact"
            });
        if !matches!(
            mode,
            "compact"
                | "silent"
                | "paste"
                | "result"
                | "full_output"
                | "fullOutput"
                | "full-output"
        ) {
            return Err("invalid command mode".into());
        }
        let input = c.get("input").and_then(Value::as_str).unwrap_or_default();
        if !matches!(input, "" | "none" | "selection" | "clipboard")
            || (target != "prompt" && (c.get("input").is_some() || c.get("model").is_some()))
        {
            return Err("invalid prompt input or model".into());
        }
        let model = c.get("model").and_then(Value::as_str).unwrap_or_default();
        if model.chars().any(char::is_whitespace) {
            return Err("invalid model".into());
        }
        let arg_spec = c
            .get("arguments")
            .or_else(|| c.get("args"))
            .and_then(Value::as_array)
            .and_then(|args| args.first());
        let optional = arg_spec
            .and_then(|a| {
                a.get("optional")
                    .and_then(Value::as_bool)
                    .or_else(|| a.get("required").and_then(Value::as_bool).map(|b| !b))
            })
            .unwrap_or_default();
        let placeholder = arg_spec
            .and_then(|a| a.get("placeholder").or_else(|| a.get("title")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(shorthand(c)?)
            .unwrap_or("Argument");
        let mut parts = Vec::new();
        let link = match target {
            "url" => {
                let url = label(c, field)?;
                parts.push(url.into());
                template(url, arg)?
            }
            "argv" => {
                let argv = c[field].as_array().ok_or("expected argv array")?;
                if argv
                    .first()
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
                    || argv.iter().any(|a| a.as_str().is_none())
                {
                    return Err("invalid argv".into());
                }
                parts = argv
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                if !runtime::direct(&parts) {
                    return Err("expected direct executable and arguments".into());
                }
                None
            }
            _ => {
                if c[target].as_str().is_none_or(|s| s.trim().is_empty()) {
                    return Err("empty target".into());
                }
                parts.push(c[field].as_str().unwrap().into());
                if target == "prompt"
                    && c.get("mode")
                        .is_some_and(|m| !matches!(m.as_str(), Some("paste" | "result")))
                {
                    return Err("invalid prompt mode".into());
                }
                None
            }
        };
        let mut aliases = vec![name, title];
        for key in ["keyword", "alias", "subtitle", "description"] {
            if let Some(word) = c.get(key).and_then(Value::as_str) {
                aliases.push(word)
            }
        }
        if let Some(keywords) = c.get("keywords").and_then(Value::as_array) {
            aliases.extend(keywords.iter().filter_map(Value::as_str))
        }
        commands.push(Command {
            speed: None,
            tint: c
                .get("tint")
                .or_else(|| m.get("tint"))
                .and_then(Value::as_str)
                .unwrap_or("accent")
                .into(),
            keywords: aliases.join(" "),
            parts,
            model: model.into(),
            input: input.into(),
            mode: mode.into(),
            optional,
            placeholder: placeholder.into(),
            argument: arg.map(str::to_owned),
            name: name.into(),
            title: title.into(),
            target: target.into(),
            link,
        });
    }
    Ok(Pack {
        source: "user",
        slug: id.into(),
        title: title.into(),
        sensitive,
        commands,
    })
}

fn read(path: &Path) -> Result<(Pack, String), String> {
    let raw = read_manifest(path, false)?;
    Ok((parse(&raw)?, raw))
}

fn read_manifest(path: &Path, strict: bool) -> Result<String, String> {
    if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        return Err("expected a regular path".into());
    }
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
    let metadata = file
        .symlink_metadata()
        .map_err(|_| "missing extension manifest")?;
    if !metadata.is_file() || (strict && metadata.len() == 0) {
        return Err("expected a regular extension manifest".into());
    }
    #[cfg(unix)]
    if strict {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o002 != 0 {
            return Err("unsafe manifest permissions".into());
        }
    }
    File::open(file)
        .map_err(|_| "cannot open manifest")?
        .take(1048577)
        .read_to_string(&mut raw)
        .map_err(|_| "cannot read UTF-8 manifest")?;
    if raw.len() > 1048576 {
        return Err("manifest exceeds 1 MiB".into());
    }
    Ok(raw)
}
fn discover(config: &Path) -> Vec<Pack> {
    let mut packs = Vec::new();
    let mut seen = HashSet::new();
    for (directory, folder) in [("extensions", true), ("providers.d", false)] {
        let dir = config.join(directory);
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut paths = entries
            .take(1024)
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
            if let Ok((mut p, _)) = read(&path)
                && seen.insert(p.slug.clone())
            {
                p.source = if folder { "user" } else { "providers.d" };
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
        "target":c.target,"available":c.target!="applescript"||cfg!(target_os="macos"), "mode":c.mode, "argument":c.argument,"optional":c.optional})
        })
        .collect::<Vec<_>>();
    json!({"slug":p.slug,"title":p.title,"sensitive":p.sensitive,"commands":commands})
}

fn install(config: &Path, p: &Pack, raw: &str) -> Result<(), String> {
    let parent = config.join("extensions");
    crate::private_dir(&parent).map_err(|_| "cannot create extensions directory")?;
    if !parent.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("expected local directory".into());
    }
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
        .filter(|a| !matches!(*a, "--json" | "--yes" | "-y"))
        .collect::<Vec<_>>();
    match words.as_slice() {
        ["new", id] => registry::scaffold(Path::new("."), id),
        ["new", id, "--dir", parent] => registry::scaffold(Path::new(parent), id),
        ["list"] => Ok(Json::Array(registry::list(config)).to_string()),
        ["icons"] => {
            let names = include_str!("extensions/icons.txt");
            if args.iter().any(|a| a == "--json") {
                Ok(json!(names.lines().collect::<Vec<_>>()).to_string())
            } else {
                Ok(names.trim().into())
            }
        }
        [op @ ("enable" | "disable"), id] => registry::toggle(config, id, *op == "enable"),
        ["remove", id] => registry::archive(config, id),
        ["inspect", id] if slug(id) && !Path::new(id).exists() => registry::list(config)
            .into_iter()
            .find(|p| p["slug"] == *id)
            .map(|p| p.to_string())
            .ok_or_else(|| "unknown extension".into()),
        [op @ ("inspect" | "validate" | "install"), path] => {
            let (p, raw) = match read(Path::new(path)) {
                Ok(v) => v,
                Err(e) if e == "expected schema = 1" => {
                    let dir = Path::new(path);
                    let dir = if dir.file_name().is_some_and(|v| v == MANIFEST) {
                        dir.parent().unwrap_or(dir)
                    } else {
                        dir
                    };
                    if *op == "install" {
                        return crate::plugin::install(
                            config.parent().ok_or("missing profile")?,
                            dir,
                        );
                    }
                    return crate::plugin::cli(&[
                        "validate".into(),
                        dir.to_string_lossy().into_owned(),
                    ]);
                }
                Err(e) => return Err(e),
            };
            if *op == "install" {
                install(config, &p, &raw)?;
            }
            Ok(describe(&p).to_string())
        }
        _ => Err(
            "expected ext list, icons, new, inspect, validate, install, remove, enable or disable"
                .into(),
        ),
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
    fn command_aliases_preserve_identity_and_argument_semantics() {
        let source = PACK
            .replace("slug=", "id=")
            .replace("title=\"Documentation\"", "name=\"Documentation\"")
            .replace("name=\"find\"", "slug=\"find\"")
            .replace("url=", "open=")
            .replace("placeholder=", "title=");
        let pack = parse(&format!("{source}required=false\n")).unwrap();
        assert_eq!(
            (pack.slug.as_str(), pack.title.as_str()),
            ("docs", "Documentation")
        );
        let cmd = &pack.commands[0];
        assert_eq!(cmd.name, "find");
        assert_eq!(cmd.argument.as_deref(), Some("q"));
        assert_eq!(cmd.placeholder, "Topic");
        assert!(cmd.optional);
        let short = source
            .split("[[commands.arguments]]")
            .next()
            .unwrap()
            .replace("{q}", "{arg}");
        let pack = parse(&format!("{short}argument='Search phrase'\n")).unwrap();
        assert_eq!(pack.commands[0].argument.as_deref(), Some("arg"));
        assert_eq!(pack.commands[0].placeholder, "Search phrase");
        assert_eq!(
            pack.commands[0].link.as_deref(),
            Some("https://example.org/?q={query}")
        );
        assert!(!pack.commands[0].optional);
        assert!(parse(&format!("{short}arg='One'\nargument='Two'")).is_err());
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
        let id = "ext:docs/find";
        assert!(command(&root, id).is_some());
        cli(&["disable".into(), "docs".into()], &root).unwrap();
        assert!(command(&root, id).is_none());
        cli(&["enable".into(), "docs".into()], &root).unwrap();
        cli(&["disable".into(), id.into()], &root).unwrap();
        assert!(command(&root, id).is_none());
        cli(&["enable".into(), id.into()], &root).unwrap();
        assert!(command(&root, id).is_some());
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
        cli(&["remove".into(), "docs".into()], &root).unwrap();
        assert!(command(&root, id).is_none());
        assert_eq!(
            root.join("extensions-removed").read_dir().unwrap().count(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }
}
