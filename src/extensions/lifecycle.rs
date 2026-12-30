//! Local extension management. Approval covers the bytes loaded for review.
//! Removal archives the installed package. Only an explicit purge unlinks data.
use super::*;
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};

const NEW: &str = "usage: silex ext new <slug> [--dir <parent>]";
const INSTALL: &str = "usage: silex ext install <source> [--yes]";
const REMOVE: &str = "usage: silex ext remove <slug> [--purge]";
const UNSAFE: &str = "Expected regular extension files and directories.";

pub fn is_usage_error(value: &str) -> bool {
    matches!(value, NEW | INSTALL | REMOVE)
}

fn identifier(value: &str) -> bool {
    value.len() <= 64 && slug(value)
}

fn existing(path: &Path, directory: bool) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(m) if (directory && m.is_dir()) || (!directory && m.is_file()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(UNSAFE.into()),
    }
}

fn create(args: &[String]) -> Result<String, String> {
    let mut name = None;
    let mut parent = Path::new(".");
    let mut iter = args.iter();
    while let Some(word) = iter.next() {
        match word.as_str() {
            "--dir" => parent = Path::new(iter.next().filter(|p| !p.is_empty()).ok_or(NEW)?),
            raw if name.is_none() && identifier(raw.trim()) => name = Some(raw.trim()),
            _ => return Err(NEW.into()),
        }
    }
    let id = name.ok_or(NEW)?;
    existing(parent, true)?;
    registry::scaffold(parent, id)?;
    Ok(format!("Created plugin '{id}'"))
}

fn confirm(id: &str, summary: &str, yes: bool) -> Result<(), String> {
    println!("{summary}");
    if yes {
        return Ok(());
    }
    if !io::stdin().is_terminal() {
        return Err("Pass --yes to approve these permissions and install.".into());
    }
    print!("Install '{id}'? [y/N] ");
    io::stdout()
        .flush()
        .map_err(|_| "Cannot display confirmation.")?;
    let mut reply = String::new();
    io::stdin()
        .read_line(&mut reply)
        .map_err(|_| "Cannot read confirmation.")?;
    if matches!(reply.trim().to_ascii_lowercase().as_str(), "yes" | "y") {
        Ok(())
    } else {
        Err("Cancelled.".into())
    }
}

fn add(home: &Path, args: &[String]) -> Result<String, String> {
    let mut yes = false;
    let mut source = None;
    for word in args {
        match word.as_str() {
            "--yes" | "-y" => yes = true,
            path if source.is_none() && !path.is_empty() && !path.starts_with('-') => {
                source = Some(Path::new(path))
            }
            _ => return Err(INSTALL.into()),
        }
    }
    let source = source.ok_or(INSTALL)?;
    let raw = read_manifest(source, true).map_err(|_| "Cannot read local extension manifest.")?;
    let (id, count) = validate::check(&raw, &mut Vec::new())
        .ok_or("Invalid manifest. Run ext validate first.")?;
    let config = home.join("config");
    existing(&config, true)?;
    existing(&config.join("extensions"), true)?;
    let doc = toml::from_str::<Value>(&raw).map_err(|_| "Invalid manifest.")?;
    if doc.get("schema").and_then(Value::as_integer) == Some(2) {
        let dir = if source.is_dir() {
            source
        } else {
            source.parent().ok_or(INSTALL)?
        };
        let plan = crate::plugin::Installation::prepare(dir, Some(&raw))
            .map_err(|_| "Invalid plugin. Run plugin validate first.")?;
        let mut grants = Vec::new();
        if let Some(caps) = doc.get("capabilities").and_then(Value::as_table) {
            for (key, value) in caps {
                if value.as_bool() != Some(false) && value.as_str() != Some("none") {
                    grants.push(key.as_str());
                }
            }
        }
        let grants = if grants.is_empty() {
            "none".into()
        } else {
            grants.join(", ")
        };
        confirm(
            &id,
            &format!("{id} [schema 2]\nCommands ({count})\nRequested capabilities: {grants}"),
            yes,
        )?;
        plan.apply(home)?;
    } else {
        let pack = parse(&raw)?;
        let mut summary = format!("{id} [schema 1]\nCommands ({count})\nTargets:");
        for command in &pack.commands {
            summary.push_str(&format!("\n  - {}: {}", command.target, command.name));
        }
        if pack.sensitive {
            summary.push_str("\n  - sensitive: omit from history and frecency");
        }
        confirm(&id, &summary, yes)?;
        install(&config, &pack, &raw)?;
    }
    Ok(format!("Installed {id}"))
}

fn purge_paths(home: &Path, id: &str) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    let share = home.join("share");
    if existing(&share, true)? {
        for suffix in ["kv", "log", "secrets"] {
            paths.push(share.join(format!("plugin-{id}.{suffix}")));
        }
    }
    let data = home.join("data");
    if existing(&data, true)? {
        for suffix in ["kv", "grant"] {
            paths.push(data.join(format!("plugin-{id}.{suffix}")));
        }
        for item in fs::read_dir(&data).map_err(|_| UNSAFE)? {
            let entry = item.map_err(|_| UNSAFE)?;
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            if file
                .strip_prefix("root-widget-")
                .or_else(|| file.strip_prefix("root-inline-"))
                .and_then(|s| s.strip_suffix(".grant"))
                .and_then(|s| s.split_once('+'))
                .is_some_and(|(owner, name)| owner == id && slug(name))
            {
                paths.push(entry.path());
            }
        }
    }
    for path in &paths {
        existing(path, false)?;
    }
    Ok(paths)
}

fn remove(home: &Path, args: &[String]) -> Result<String, String> {
    let mut purge = false;
    let mut id = None;
    for arg in args {
        match arg.as_str() {
            "--purge" => purge = true,
            value if id.is_none() && identifier(value.trim()) => id = Some(value.trim()),
            _ => return Err(REMOVE.into()),
        }
    }
    let id = id.ok_or(REMOVE)?;
    let config = home.join("config");
    existing(&config, true)?;
    let paths = if purge {
        purge_paths(home, id)?
    } else {
        Vec::new()
    };
    // Do not race a store update or unlink its advisory lock file.
    let lock_path = home.join("data").join(format!("plugin-{id}.lock"));
    let _lock = if purge && existing(&lock_path, false)? {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(|_| UNSAFE)?;
        file.try_lock().map_err(|_| "Plugin store is busy.")?;
        Some(file)
    } else {
        None
    };
    registry::archive(&config, id)?;
    for path in paths {
        if let Err(e) = fs::remove_file(path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err("Extension archived, but plugin data could not be fully purged.".into());
        }
    }
    Ok(if purge {
        format!("Removed {id} (and purged plugin data)")
    } else {
        format!("Removed {id}")
    })
}

pub fn cli(home: &Path, args: &[String], demo: bool) -> Option<Result<String, String>> {
    let [name, verb, tail @ ..] = args else {
        return None;
    };
    if !matches!(name.as_str(), "ext" | "extensions")
        || !matches!(verb.as_str(), "new" | "remove" | "install")
    {
        return None;
    }
    if demo {
        return Some(Err("profile writes disabled in demo".into()));
    }
    Some(match verb.as_str() {
        "new" => create(tail),
        _ if home.as_os_str().is_empty() || existing(home, true).is_err() => Err(UNSAFE.into()),
        "remove" => remove(home, tail),
        _ => add(home, tail),
    })
}
