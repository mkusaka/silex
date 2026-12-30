//! One metadata snapshot per live catalog. Inputs are already-discovered
//! bundles. The helper cannot supply paths, IDs or additional search rows.
use crate::search::{Field, Item};
use serde_json::Value;
use std::{collections::HashSet, path::Path};

const LIMIT: u64 = 1_048_576;

pub(super) fn bundle(path: &Path) -> Option<std::path::PathBuf> {
    if path.extension()?.to_str()? != "app" {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    if canonical.components().any(|c| c.as_os_str() == ".Trash") {
        return None;
    }
    let plist = canonical
        .join("Contents/Info.plist")
        .symlink_metadata()
        .ok()?;
    (plist.is_file() && plist.len() <= LIMIT).then_some(canonical)
}

fn fill(items: &mut [Item], indices: &[usize], raw: &str) {
    let Ok(rows) = serde_json::from_str::<Vec<Value>>(raw) else {
        return;
    };
    if rows.len() != indices.len() {
        return;
    }
    for (i, row) in indices.iter().zip(rows) {
        let Some(item) = items.get_mut(*i) else {
            continue;
        };
        if !item.id.starts_with("app:") || !row.is_object() {
            continue;
        }
        item.icon = row["icon"] == true;
        item.running = row["running"] == true;
        let mut known = HashSet::new();
        for (name, max, fields) in [
            ("names", 100, &mut item.alternatives),
            ("keywords", 160, &mut item.keywords),
        ] {
            for v in row[name].as_array().into_iter().flatten().take(32) {
                let Some(text) = v.as_str() else { continue };
                let cleaned = text.replace(char::is_control, " ");
                let clean = cleaned.trim();
                if clean.is_empty() || !known.insert(clean.to_lowercase()) {
                    continue;
                }
                fields.push(Field::new(&clean.chars().take(max).collect::<String>()));
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn enrich(items: &mut [Item]) {
    let (indices, paths): (Vec<_>, Vec<_>) = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let path = Path::new(item.id.strip_prefix("app:")?);
            let canonical = bundle(path)?;
            let stem = path.file_stem()?.to_str()?;
            Some((i, (canonical, stem)))
        })
        .take(4096)
        .unzip();
    if paths.is_empty() {
        return;
    }
    let Ok(input) = serde_json::to_vec(&paths) else {
        return;
    };
    if input.len() > LIMIT as usize {
        return;
    }
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args(["-l", "JavaScript", "-e", include_str!("macos.js")]);
    if let Ok(raw) = crate::native::execute_bounded::<4_194_304>(command, Some(&input), true, 6) {
        fill(items, &indices, &raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Index, Profile};
    #[test]
    fn metadata_changes_live_search_without_changing_the_id() {
        let mut items = Index(vec![
            Item::new("app:a.app", "Studio"),
            Item::new("file:doc", "Notes"),
            Item::new("app:b.app", "Studio"),
        ]);
        let initial = items.search("studio", &Profile::default(), 0, 10);
        assert_eq!(initial, [0, 2]);
        let raw = serde_json::json!([{},{"icon":true,"running":true,"keywords":["rendering","RENDERING",3],"names":["Designer","線画","designer",""]}]);
        fill(&mut items.0, &[0, 2], &raw.to_string());
        assert_eq!(items.0[2].id, "app:b.app");
        assert!(items.0[2].running && items.0[2].icon);
        assert_eq!(items.0[2].keywords.len(), 1);
        assert_eq!(items.0[2].alternatives.len(), 2);
        for query in ["designer", "rendering", "線画"] {
            assert_eq!(items.search(query, &Profile::default(), 0, 10), [2]);
        }
        assert_eq!(items.search("studio", &Profile::default(), 0, 10), [2, 0]);
    }
    #[test]
    fn incomplete_replies_and_file_rows_never_receive_bonus() {
        let mut items = [
            Item::new("app:a.app", "Studio"),
            Item::new("file:doc", "Notes"),
        ];
        fill(&mut items, &[0, 1], r#"[{"running":true}]"#);
        fill(&mut items, &[1], r#"[{"icon":true}]"#);
        assert!(!items[0].running && !items[1].icon);
    }
    #[test]
    fn bundle_probe_rejects_trash_and_oversized_plists() {
        let base = std::env::temp_dir().join(format!("silex-bundle-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        for (name, size, valid) in [
            ("Editor.app", 20, true),
            (".Trash/Hidden.app", 20, false),
            ("Oversize.app", LIMIT + 1, false),
        ] {
            let path = base.join(name);
            std::fs::create_dir_all(path.join("Contents")).unwrap();
            std::fs::File::create(path.join("Contents/Info.plist"))
                .unwrap()
                .set_len(size)
                .unwrap();
            assert_eq!(bundle(&path).is_some(), valid);
        }
        std::fs::remove_dir_all(base).unwrap();
    }
}
