//! Profile manifests shadow app integrations and then the bundled starter packs.
use super::*;
use std::path::PathBuf;
pub(super) const BUNDLED: [&str; 6] = [
    include_str!("hex.toml"),
    include_str!("cleanshot.toml"),
    include_str!("spotify.toml"),
    include_str!("deadbolt.toml"),
    include_str!("speedtest.toml"),
    include_str!("ai.toml"),
];

fn has_program(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|dirs| {
        std::env::split_paths(&dirs)
            .filter(|p| p.is_absolute())
            .any(|dir| dir.join(name).is_file())
    })
}
pub(super) fn registry(config: &Path) -> Vec<Pack> {
    let mut packs = discover(config);
    let mut seen: HashSet<_> = packs.iter().map(|p| p.slug.clone()).collect();
    for id in crate::plugin::catalog(config.parent().unwrap_or(config)) {
        if let Some((name, _)) = id.0.trim_start_matches("ext:").split_once('/') {
            seen.insert(name.to_owned());
        }
    }
    let system = if cfg!(target_os = "macos") {
        "/Library/Application Support/Silex/providers.d"
    } else {
        "/usr/share/silex/providers.d"
    };
    if !cfg!(windows)
        && let Ok(entries) = fs::read_dir(system)
    {
        let mut paths: Vec<_> = entries.take(1024).flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            if path.extension().is_some_and(|v| v == "toml")
                && let Ok((mut p, _)) = read(&path)
                && seen.insert(p.slug.clone())
            {
                p.source = "providers.d";
                packs.push(p)
            }
        }
    }
    let apps = crate::platform::application_catalog();
    for (_, path) in &apps {
        let source = if path.ends_with(".app") {
            PathBuf::from(path).join("Contents/Resources/switchblade.toml")
        } else if path.ends_with(".desktop") {
            PathBuf::from(format!("{path}.switchblade.toml"))
        } else {
            continue;
        };
        // A sidecar may contribute only ordinary web links until the host has
        // verified the owning application's signature and quarantine state.
        if let Ok((mut p, _)) = read(&source)
            && !p.sensitive
            && p.commands.iter().all(|c| {
                c.link
                    .as_ref()
                    .is_some_and(|v| v.starts_with("https://") || v.starts_with("http://"))
            })
            && !matches!(
                p.slug.as_str(),
                "ai" | "hex"
                    | "cleanshot"
                    | "spotify"
                    | "deadbolt"
                    | "speedtest"
                    | "opencode"
                    | "homebrew"
            )
            && seen.insert(p.slug.clone())
        {
            p.source = "app";
            packs.push(p)
        }
    }
    let has_app = |name: &str| {
        apps.iter()
            .any(|(title, _)| title.eq_ignore_ascii_case(name))
    };
    for raw in BUNDLED {
        let Ok(mut pack) = parse(raw) else { continue };
        if seen.contains(&pack.slug) {
            continue;
        }
        let present = match pack.slug.as_str() {
            "ai" => true,
            "hex" | "deadbolt" => has_program(&pack.slug) || has_app(&pack.title),
            "cleanshot" => cfg!(target_os = "macos") && has_app("CleanShot X"),
            "spotify" => cfg!(target_os = "macos") && has_app("Spotify"),
            "speedtest" => {
                let tool = speedtest::discover_tool();
                pack.commands[0].speed = tool;
                pack.commands[0].speed.is_some()
            }
            _ => false,
        };
        if present {
            pack.source = "bundled";
            packs.push(pack)
        }
    }
    packs
}

pub(crate) fn disabled(config: &Path) -> std::collections::BTreeSet<String> {
    let file = config.join("extensions-disabled.txt");
    if !file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() < 1048576)
    {
        return Default::default();
    }
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}
pub(super) fn toggle(config: &Path, key: &str, on: bool) -> Result<String, String> {
    let key = key.strip_prefix("ext:").unwrap_or(key);
    let (name, command) = key
        .split_once('/')
        .map_or((key, None), |(p, c)| (p, Some(c)));
    if !slug(name)
        || command.is_some_and(|c| !slug(c))
        || !list(config).iter().any(|p| {
            p["slug"] == name
                && command.is_none_or(|_| {
                    p["commands"].as_array().is_some_and(|rows| {
                        rows.iter().any(|row| row["id"] == format!("ext:{key}"))
                    })
                })
        })
    {
        return Err("Unknown pack or command.".into());
    }
    let mut off = disabled(config);
    if on {
        off.remove(key);
    } else {
        off.insert(key.into());
    }
    crate::private_dir(config)
        .and_then(|_| {
            crate::save(
                &config.join("extensions-disabled.txt"),
                &off.into_iter().collect::<Vec<_>>().join("\n"),
            )
        })
        .map_err(|_| "Could not save command settings.")?;
    Ok(json!({"id":format!("ext:{key}"),"enabled":on}).to_string())
}

pub(super) fn list(config: &Path) -> Vec<Json> {
    let mut items = Vec::new();
    let off = disabled(config);
    for p in registry(config) {
        let mut summary = describe(&p);
        let active = !off.contains(&p.slug);
        summary["enabled"] = json!(active);
        for row in summary["commands"].as_array_mut().unwrap() {
            row["enabled"] = json!(
                active && !off.contains(row["id"].as_str().unwrap().trim_start_matches("ext:"))
            );
        }
        items.push(summary)
    }
    let mut plugins = std::collections::BTreeMap::<String, Vec<Json>>::new();
    for (id, title, _) in crate::plugin::catalog(config.parent().unwrap_or(config)) {
        if let Some((slug, _)) = id.trim_start_matches("ext:").split_once('/') {
            plugins
                .entry(slug.into())
                .or_default()
                .push(json!({"id":id,"title":title,"target":"wasm","enabled":!off.contains(slug)&&!off.contains(id.trim_start_matches("ext:"))}));
        }
    }
    items.extend(
        plugins
            .into_iter()
            .map(|(slug, commands)| json!({"slug":slug,"schema":2,"commands":commands,"enabled":!off.contains(&slug)})),
    );
    items
}
fn active(config: &Path) -> Vec<(String, String, Command)> {
    let off = disabled(config);
    let mut rows = Vec::new();
    for p in registry(config) {
        if off.contains(&p.slug) {
            continue;
        }
        for command in p.commands {
            let id = format!("{}/{}", p.slug, command.name);
            if !off.contains(&id) {
                rows.push((format!("ext:{id}"), p.title.clone(), command));
            }
        }
    }
    rows
}
pub fn installed(config: &Path) -> Vec<(String, String, String)> {
    active(config)
        .into_iter()
        .map(|(id, pack, c)| (id, c.title, format!("{pack} {}", c.keywords)))
        .collect()
}
pub fn command(config: &Path, id: &str) -> Option<Command> {
    active(config)
        .into_iter()
        .find(|(key, _, _)| key == id)
        .map(|(_, _, c)| c)
}
pub(super) fn archive(config: &Path, id: &str) -> Result<String, String> {
    if !slug(id) {
        return Err("Invalid slug.".into());
    }
    let src = config.join("extensions").join(id);
    if !src.symlink_metadata().is_ok_and(|m| m.is_dir())
        || !src
            .parent()
            .unwrap()
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir())
    {
        return Err("Missing installed pack.".into());
    }
    let archive = config.join("extensions-removed");
    crate::private_dir(&archive).map_err(|_| "Cannot create archive.")?;
    if !archive.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Invalid archive.".into());
    }
    let previous = lifecycle::generation(config, id)?;
    let generation = getrandom::u64().map_err(|_| "Archive unavailable.")?;
    let dst = archive.join(format!("{id}-{generation:016x}"));
    if previous == Some(generation) || dst.symlink_metadata().is_ok() {
        return Err("Archive destination already exists.".into());
    }
    fs::rename(src, dst).map_err(|_| "Could not move installed pack to archive.")?;
    // Still under the lifecycle lock. Invalidate old sessions before allowing
    // purge to unlink any data, even when a fallback directory survives.
    crate::save(
        &config.join(format!(".extension-{id}.generation")),
        &format!("{generation:016x}"),
    )
    .map_err(|_| "Extension archived, but sessions could not be retired. Data retained.")?;
    Ok(json!({"removed":id,"archived":true}).to_string())
}

/// Generate a self-contained Rust guest without running a compiler or downloading crates.
pub(super) fn scaffold(parent: &Path, name: &str) -> Result<String, String> {
    if !slug(name) || name.len() > 64 {
        return Err("Invalid extension slug.".into());
    }
    crate::private_dir(parent).map_err(|_| "Cannot create parent directory.")?;
    let dest = parent.join(name);

    let manifest = format!(
        r#"schema = 2
abi = 1
slug = "{name}"
title = "{name}"
version = "0.1.0"
wasm = "plugin.wasm"

[capabilities]
notify = true

[[commands]]
name = "hello"
title = "Hello from {name}"
mode = "no-view"
"#
    );
    let package = r#"[package]
name = "plugin"
version = "0.1.0"
edition = "2024"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
silex-sdk = { path = "sdk" }

[profile.release]
opt-level = "s"
lto = true
strip = true
panic = "abort"

[workspace]
"#;
    let lock = r#"# This file is automatically @generated by Cargo.
# It is not intended for manual editing.
version = 4

[[package]]
name = "plugin"
version = "0.1.0"
dependencies = [
 "silex-sdk",
]

[[package]]
name = "silex-sdk"
version = "0.1.0"
"#;
    let sdk = r#"[package]
name = "silex-sdk"
version = "0.1.0"
edition = "2024"
license = "MIT"
publish = false
"#;
    let guest = r#"use silex_sdk::{Context, Result, instant, toast};

fn run(_: &Context) -> Result {
    toast("Hello from Rust")
}
instant!(run);
"#;
    let write = |dest: &Path| -> std::io::Result<()> {
        fs::create_dir(dest.join("src"))?;
        fs::create_dir(dest.join("sdk"))?;
        fs::create_dir(dest.join("sdk/src"))?;
        for (path, text) in [
            (MANIFEST, manifest.as_str()),
            ("Cargo.toml", package),
            ("Cargo.lock", lock),
            ("src/lib.rs", guest),
            ("sdk/Cargo.toml", sdk),
            ("sdk/src/lib.rs", include_str!("../../sdk/src/lib.rs")),
            ("sdk/src/view.rs", include_str!("../../sdk/src/view.rs")),
            ("sdk/LICENSE", include_str!("../../LICENSE")),
            (".gitignore", "/target\n/plugin.wasm\n"),
        ] {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dest.join(path))?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
        }
        Ok(())
    };
    lifecycle::stage(parent, &dest, write)?;
    Ok(json!({"slug":name,"language":"rust","wasm":"plugin.wasm","target":"wasm32-unknown-unknown"}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_rust_guest_contains_only_sources() {
        let root =
            std::env::temp_dir().join(format!("silex-scaffold-{}", getrandom::u64().unwrap()));
        assert!(scaffold(&root, "../outside").is_err());
        assert!(scaffold(&root, "hello").is_ok());
        assert!(scaffold(&root, "hello").is_err());
        let dir = root.join("hello");
        assert_eq!(
            fs::read_to_string(dir.join("sdk/src/lib.rs")).unwrap(),
            include_str!("../../sdk/src/lib.rs")
        );
        assert_eq!(
            fs::read_to_string(dir.join("sdk/src/view.rs")).unwrap(),
            include_str!("../../sdk/src/view.rs")
        );
        assert!(!dir.join("plugin.wasm").exists());
        let read = |path: &str| {
            toml::from_str::<Value>(&fs::read_to_string(dir.join(path)).unwrap()).unwrap()
        };
        let manifest = read("switchblade.toml");
        let package = read("Cargo.toml");
        let sdk = read("sdk/Cargo.toml");
        let lock = read("Cargo.lock");
        assert_eq!(manifest["wasm"].as_str(), Some("plugin.wasm"));
        assert_eq!(
            package["dependencies"]["silex-sdk"]["path"].as_str(),
            Some("sdk")
        );
        assert_eq!(lock["version"].as_integer(), Some(4));
        let packages = lock["package"].as_array().unwrap();
        assert_eq!(packages.len(), 2);
        for (entry, doc) in packages.iter().zip([&package, &sdk]) {
            assert_eq!(entry["name"], doc["package"]["name"]);
            assert_eq!(entry["version"], doc["package"]["version"]);
            assert!(entry.get("source").is_none());
        }
        assert_eq!(
            packages[0]["dependencies"].as_array().unwrap(),
            std::slice::from_ref(&sdk["package"]["name"])
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bundled_manifests_and_icons() {
        assert_eq!(
            BUNDLED.map(|raw| parse(raw).unwrap().commands.len()),
            [4, 7, 4, 2, 1, 3]
        );
        assert_eq!(include_str!("icons.txt").lines().count(), 230);
    }
}
