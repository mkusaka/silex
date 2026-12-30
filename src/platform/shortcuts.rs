//! Filter Start Menu shortcut titles without opening the shortcut or its
//! target. File-search roots deliberately do not use this application policy.
const ANYWHERE: &[&str] = &[
    "uninstall",
    "uninstaller",
    "readme",
    "read me",
    "documentation",
    "release notes",
    "what's new",
    "whats new",
    "changelog",
    "change log",
    "license",
    "licence",
    "website",
    "homepage",
    "home page",
    "check for updates",
    "check for update",
    "user manual",
    "reference manual",
    "user guide",
    "quick start guide",
    "getting started",
    "online support",
    "visit website",
    "eula",
    "legal notices",
    "third-party notices",
];
const START: &[&str] = &["repair", "remove", "modify or repair"];
const END: &[&str] = &[
    "help",
    "manual",
    "manuals",
    "updater",
    "support",
    "docs",
    "on the web",
    "web site",
];

fn boundary(c: Option<char>) -> bool {
    !c.is_some_and(char::is_alphanumeric)
}

pub(super) fn title(filename: &str) -> Option<&str> {
    let (title, ext) = filename.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("lnk")
        || title.trim().is_empty()
        || title.chars().any(char::is_control)
    {
        return None;
    }
    let name = title.trim().to_ascii_lowercase();
    let skip = ANYWHERE.iter().any(|&phrase| {
        name.match_indices(phrase).any(|(offset, _)| {
            boundary(name[..offset].chars().next_back())
                && boundary(name[offset + phrase.len()..].chars().next())
        })
    }) || START.iter().any(|&phrase| {
        name.strip_prefix(phrase)
            .is_some_and(|rest| boundary(rest.chars().next()))
    }) || END.iter().any(|&phrase| {
        name.strip_suffix(phrase)
            .is_some_and(|rest| boundary(rest.chars().next_back()))
    });
    (!skip).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_and_documentation_links_are_not_apps() {
        for filename in [
            "Uninstall Fixture.lnk",
            "README.LNK",
            "Fixture (Release Notes).lnk",
            "Documentation.lnk",
            "License.lnk",
            "Fixture Website.lnk",
            "Check for Updates.lnk",
            "User Manual.lnk",
            "Fixture Help.lnk",
            "Repair Fixture.lnk",
            "Fixture Updater.lnk",
            "Modify or Repair - Fixture.lnk",
            "Fixture: What's New.lnk",
            "Widget_Manuals.lnk",
            "Fixture.lnk.txt",
            ".lnk",
        ] {
            assert_eq!(title(filename), None, "{filename}");
        }
    }

    #[test]
    fn partial_words_and_position_sensitive_phrases_preserve_app_names() {
        for label in [
            "SupportAssist",
            "Driver Helper",
            "ManualMap",
            "Docs Explorer",
            "Tool Repair",
            "RemoveIt",
            "RepairKit",
            "Uninstallable",
            "資料Help",
            "A.B.C",
        ] {
            assert_eq!(title(&format!("{label}.LnK")), Some(label));
        }
    }
}
