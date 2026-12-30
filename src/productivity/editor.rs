//! Compare the exact selected row under the collection lock before saving.
use super::*;
pub mod browser;

pub(super) fn read_collection(path: &Path) -> Result<String, String> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() <= 8 << 20 => {
            fs::read_to_string(path).map_err(|_| "Cannot read collection".into())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        _ => Err("Cannot read collection".into()),
    }
}

fn snapshot(
    config: &Path,
    mode: &str,
    original: Option<&Entry>,
) -> Result<(String, Vec<Entry>), String> {
    let links = match mode {
        "quicklinks" => true,
        "snippets" => false,
        _ => return Err("Unknown collection".into()),
    };
    let raw = read_collection(&config.join(format!("{mode}.tsv")))?;
    let rows = if links {
        merged(&raw)
    } else {
        raw.lines().filter_map(snippet).collect()
    };
    if let Some(selected) = original {
        let mut matches = rows.iter().filter(|row| {
            if selected.0.is_empty() {
                *row == selected
            } else {
                same_keyword(&row.0, &selected.0)
            }
        });
        if matches.next() != Some(selected) || matches.next().is_some() {
            return Err("Collection changed or entry is ambiguous. Refresh and retry.".into());
        }
    }
    Ok((raw, rows))
}

/// Create, edit or remove one saved entry. Missing revisions indicate creation or deletion.
pub fn commit(
    config: &Path,
    mode: &str,
    original: Option<&Entry>,
    draft: Option<&Entry>,
) -> Result<(), String> {
    commit_with_browser(config, mode, original, draft, None)
}

/// A picker edit carries the previously displayed application as a revision
/// check. Other callers retain the existing application and symbol verbatim.
pub fn commit_with_browser(
    config: &Path,
    mode: &str,
    original: Option<&Entry>,
    draft: Option<&Entry>,
    browser: Option<(&str, &str)>,
) -> Result<(), String> {
    let _lock = lock(config)?;
    let (raw, rows) = snapshot(config, mode, original)?;
    if let Some((previous, selected)) = browser {
        if mode != "quicklinks" || !browser::valid(selected) {
            return Err("Invalid Quicklink application".into());
        }
        if let Some((keyword, _, _)) = original
            && browser::from_records(&raw, keyword) != previous
        {
            return Err("Quicklink application changed. Reopen the editor.".into());
        }
    }
    let links = mode == "quicklinks";
    let updated = if let Some((key, title, body)) = draft {
        let key = key.trim();
        let title = title.trim();
        if title.is_empty() || body.trim().is_empty() {
            return Err("Enter a title and value".into());
        }
        if rows.iter().any(|row| {
            Some(row) != original
                && if key.is_empty() {
                    row.0.is_empty() && row.1 == title && row.2 == *body
                } else {
                    same_keyword(&row.0, key)
                }
        }) {
            return Err("Keyword or entry already in use".into());
        }
        if links && let Some((old, _, _)) = original {
            let metadata = records(&raw, true);
            let prior = metadata
                .iter()
                .find(|row| row["keyword"] == *old)
                .ok_or("Unknown Quicklink")?;
            customize_link(
                &raw,
                key,
                title,
                body,
                prior["symbol"].as_str().unwrap_or_default(),
                browser
                    .map(|(_, app)| app)
                    .unwrap_or_else(|| prior["app"].as_str().unwrap_or_default()),
                old,
            )?
        } else {
            edit_metadata(
                &raw,
                links,
                key,
                Some((title, body)),
                browser.map(|(_, app)| ("globe", app)),
                original.filter(|_| !links),
            )?
        }
    } else {
        let selected = original.ok_or("No saved item selected")?;
        edit_metadata(
            &raw,
            links,
            &selected.0,
            None,
            None,
            original.filter(|_| !links),
        )?
    };
    let path = config.join(format!("{mode}.tsv"));
    if updated.len() > 8 << 20 {
        return Err("Collection too large".into());
    }
    if read_collection(&path)? != raw {
        return Err("Collection changed. Refresh and retry.".into());
    }
    crate::save(&path, &updated).map_err(|_| "Could not save collection".into())
}

/// A shortcut refers to a saved keyword, never a stored copy of its body.
/// Reject ambiguous or renamed owners. Render time fields at the keypress,
/// retaining argument templates verbatim for the interactive form.
pub(crate) fn shortcut_snippet(config: &Path, key: &str, title: &str) -> Option<String> {
    if key.trim().is_empty() {
        return None;
    }
    let raw = read_collection(&config.join("snippets.tsv")).ok()?;
    let mut hits = raw
        .lines()
        .filter_map(snippet)
        .filter(|(kw, _, _)| same_keyword(kw, key));
    let (kw, name, body) = hits.next()?;
    if kw != key || name != title || hits.next().is_some() {
        return None;
    }
    if forms::collect(&body).fields.is_empty() {
        expand_input(&body, None, &[]).ok()
    } else {
        Some(body)
    }
}

/// Resolve only the selected, unchanged row, including a snippet with no trigger.
pub fn resolve(
    config: &Path,
    mode: &str,
    original: &Entry,
    query: &str,
    fields: &[String],
) -> Result<String, String> {
    snapshot(config, mode, Some(original))?;
    expand_input(&original.2, (mode == "quicklinks").then_some(query), fields)
}

/// Validate the unchanged source before applying interactive argument values.
pub fn resolve_form(
    config: &Path,
    mode: &str,
    original: &Entry,
    query: &str,
    values: &[String],
) -> Result<String, String> {
    snapshot(config, mode, Some(original))?;
    forms::render(&original.2, (mode == "quicklinks").then_some(query), values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_template_cannot_submit_even_if_the_replacement_has_the_same_keyword() {
        let dir = std::env::temp_dir().join(format!("silex-field-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("snippets.tsv");
        let original = (
            ";hi".into(),
            "Greeting".into(),
            r#"Hi {argument name="Who"}"#.into(),
        );
        fs::write(&file, format!(";hi\tGreeting\tstar\t{}\n", original.2)).unwrap();
        let values = ["Sam".into()];
        assert_eq!(
            resolve_form(&dir, "snippets", &original, "", &values).unwrap(),
            "Hi Sam"
        );
        fs::write(&file, ";hi\tGreeting\tstar\tother\n").unwrap();
        assert!(resolve_form(&dir, "snippets", &original, "", &values).is_err());
        fs::remove_file(&file).unwrap();
        assert!(resolve_form(&dir, "snippets", &original, "", &values).is_err());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn preserve_manual_rows_reject_stale_edits_and_detect_unicode_collisions() {
        let dir = std::env::temp_dir().join(format!("silex-editor-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("snippets.tsv");
        let raw =
            "# Before\r\n\tManual\tcup\tExample\r\n\tOther\tstar\tText\r\n;É\tNamed\tbook\tHi\r\n";
        fs::write(&path, raw).unwrap();
        let selected = (String::new(), "Other".into(), "Text".into());
        assert_eq!(
            resolve(&dir, "snippets", &selected, "", &[]).unwrap(),
            "Text"
        );
        let comment = (String::new(), "#hidden".into(), "Body".into());
        assert!(commit(&dir, "snippets", None, Some(&comment)).is_err());
        let conflict = (";é".into(), "Clash".into(), "Override".into());
        assert!(commit(&dir, "snippets", Some(&selected), Some(&conflict)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        let renamed = ("🙂".repeat(20), "New".into(), "Body".into());
        commit(&dir, "snippets", Some(&selected), Some(&renamed)).unwrap();
        assert!(commit(&dir, "snippets", Some(&selected), None).is_err());
        assert!(resolve(&dir, "snippets", &selected, "", &[]).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            raw.replace(
                "\tOther\tstar\tText",
                &format!("{}\tNew\tstar\tBody", renamed.0)
            )
        );
        commit(&dir, "snippets", Some(&renamed), None).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            raw.replace("\tOther\tstar\tText\r\n", "")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_choice_checks_the_rendered_preference_and_preserves_the_symbol() {
        let dir =
            std::env::temp_dir().join(format!("silex-link-picker-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("quicklinks.tsv");
        let row = (
            "guide".into(),
            "Docs".into(),
            "https://example.test/".into(),
        );
        let raw = "guide\tDocs\thttps://example.test/\tbook\tBrowser\n";
        fs::write(&path, raw).unwrap();
        assert_eq!(browser::saved(&dir, "GUIDE").unwrap(), "Browser");
        let change = |prior: &str, selected: &str| {
            commit_with_browser(
                &dir,
                "quicklinks",
                Some(&row),
                Some(&row),
                Some((prior, selected)),
            )
        };
        assert!(change("Other", "Orbit").is_err());
        assert!(change("Browser", "X\tY").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        change("Browser", "Orbit").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            raw.replace("Browser", "Orbit")
        );
        assert!(change("Browser", "").is_err());
        change("Orbit", "").unwrap();
        assert_eq!(browser::saved(&dir, "guide").unwrap(), "");
        assert!(fs::read_to_string(&path).unwrap().contains("\tbook"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn quicklink_rename_preserves_app_and_rejects_duplicate_targets() {
        let dir =
            std::env::temp_dir().join(format!("silex-link-editor-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("quicklinks.tsv");
        let raw = "DÖcs\tDocs\thttps://example.invalid/\tbook\tBrowser\n";
        fs::write(&path, raw).unwrap();
        let initial = (
            "DÖcs".into(),
            "Docs".into(),
            "https://example.invalid/".into(),
        );
        let mut draft = (
            "döcs".into(),
            "Manual".into(),
            "https://example.invalid/{query}".into(),
        );
        assert!(commit(&dir, "quicklinks", None, Some(&draft)).is_err());
        draft.0 = "gh".into();
        assert!(commit(&dir, "quicklinks", Some(&initial), Some(&draft)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        draft.0 = "guide".into();
        commit(&dir, "quicklinks", Some(&initial), Some(&draft)).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "guide\tManual\thttps://example.invalid/{query}\tbook\tBrowser\n"
        );
        assert_eq!(
            resolve(&dir, "quicklinks", &draft, "A B", &[]).unwrap(),
            "https://example.invalid/A%20B"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
