//! Passive ranking preferences for the scoped legacy IDs declared in the
//! bundled v0.1.3 manifests. Never scan installed packs or execute commands.
use super::Result;
use crate::search::Profile;

const PAIRS: &[(&str, &str)] = &[
    ("ext:hex-voice/toggle-dictation", "ext:hex/toggle-dictation"),
    ("ext:hex-voice/record-meeting", "ext:hex/record-meeting"),
    ("ext:hex-voice/stop-recording", "ext:hex/stop-recording"),
    (
        "ext:hex-voice/latest-transcript",
        "ext:hex/latest-transcript",
    ),
    ("ext:cleanshot-x/capture-area", "ext:cleanshot/capture-area"),
    (
        "ext:cleanshot-x/capture-window",
        "ext:cleanshot/capture-window",
    ),
    (
        "ext:cleanshot-x/capture-fullscreen",
        "ext:cleanshot/capture-fullscreen",
    ),
    (
        "ext:cleanshot-x/record-screen",
        "ext:cleanshot/record-screen",
    ),
    ("ext:cleanshot-x/capture-text", "ext:cleanshot/capture-text"),
    (
        "ext:cleanshot-x/scrolling-capture",
        "ext:cleanshot/scrolling-capture",
    ),
    ("ext:cleanshot-x/all-in-one", "ext:cleanshot/all-in-one"),
];

pub(super) fn key(id: &str) -> &str {
    if id.starts_with("ext:") {
        for &(old, new) in PAIRS {
            if id == old {
                return new;
            }
        }
    }
    id
}

// Alias assignment and removal happen in source order first. An existing
// canonical alias then wins over a different legacy alias in either order.
pub(super) fn aliases(raw: String) -> Result<String> {
    if !raw.lines().any(|line| {
        line.strip_prefix("A\t")
            .and_then(|row| row.split_once('\t'))
            .is_some_and(|(_, id)| key(id) != id)
    }) {
        return Ok(raw);
    }
    let mut profile = Profile::from_tsv("", &raw);
    for &(old, new) in PAIRS {
        if let Some(alias) = profile.aliases().get(old).cloned() {
            profile.set_alias(old, "")?;
            if !profile.aliases().contains_key(new) {
                profile.set_alias(new, &alias)?;
            }
        }
    }
    Ok(profile.overrides_tsv())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_migration::{convert, hotkeys};

    #[test]
    fn legacy_ids_are_exactly_the_scoped_bundled_commands() {
        let mut count = 0;
        for raw in [
            include_str!("../extensions/hex.toml"),
            include_str!("../extensions/cleanshot.toml"),
        ] {
            let pack: toml::Value = toml::from_str(raw).unwrap();
            let slug = pack["slug"].as_str().unwrap();
            for old in pack["legacy_ids"].as_array().unwrap() {
                for command in pack["commands"].as_array().unwrap() {
                    let name = command["name"].as_str().unwrap();
                    let source = format!("{}/{name}", old.as_str().unwrap());
                    assert_eq!(key(&source), format!("ext:{slug}/{name}"));
                    count += 1;
                }
            }
        }
        assert_eq!(count, PAIRS.len());
        for id in [
            "ext:hex-voice",
            "ext:hex-voice/new",
            "script:record-meeting.sh",
            "ext:cleanshot-x/capture-area-extra",
        ] {
            assert_eq!(key(id), id);
        }
    }

    #[test]
    fn canonical_alias_wins_and_shortcuts_stay_inert() {
        let legacy = "ext:hex-voice/record-meeting";
        let current = "ext:hex/record-meeting";
        for rows in [
            format!("A\tnew\t{current}\nA\told\t{legacy}\n"),
            format!("A\told\t{legacy}\nA\tnew\t{current}\n"),
        ] {
            let raw = format!(
                "# switchblade-overrides v2\nP\t{legacy}\nP\tcmd:emoji\nP\t{current}\n{rows}X\t{legacy}\nH\t{legacy}\t4\t40\tK\n"
            );
            let mut bindings = hotkeys::Import::default();
            let output = convert::Settings::default()
                .overrides(&raw, Some(&mut bindings))
                .unwrap();
            let profile = Profile::from_tsv("", &output);
            assert_eq!(profile.pins(), [current, "command:emoji"]);
            assert!(profile.hidden().contains(current));
            assert_eq!(profile.aliases().len(), 1);
            assert_eq!(profile.aliases()[current], "new");
            assert_eq!(bindings.unsupported, 1);
            assert!(output.contains(&format!("H\t{legacy}\t")));
        }
        let renamed = aliases(format!("A\told\t{legacy}\n")).unwrap();
        assert_eq!(Profile::from_tsv("", &renamed).aliases()[current], "old");
        let usage = convert::usage(&format!("A\t{legacy}\t{legacy}\t17\nU\t{legacy}\t19\n"));
        assert_eq!(
            usage,
            format!("A\t{legacy}\t{current}\t17\nU\t{current}\t19\n")
        );
    }
}
