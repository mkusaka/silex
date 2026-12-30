//! Shared ownership contract with the per-user Inno Setup installer.
//! Only Settings can request this operation. Loading a profile never applies it.
#[cfg(windows)]
pub(super) mod registry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Off,
    On,
    DisabledByWindows,
    OtherInstall,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Owner,
    Command,
}

trait Store {
    fn get(&self, entry: Entry) -> Result<Option<String>, &'static str>;
    fn disabled(&self) -> Result<bool, &'static str>;
    fn replace(
        &mut self,
        entry: Entry,
        expected: Option<&str>,
        value: Option<&str>,
    ) -> Result<(), &'static str>;
}

const CHANGED: &str = "Startup changed. Refresh and review it again.";
const INVALID: &str = "Use Silex from a local installation folder.";
const FAILED: &str = "Could not verify the startup change. Check Startup Apps.";

struct Install<'a> {
    exe: &'a str,
    command: String,
}

impl<'a> Install<'a> {
    fn new(exe: &'a str) -> Result<Self, &'static str> {
        let command = format!(r#""{exe}" --background"#);
        if !exe.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            || !exe[1..].starts_with(":\\")
            || exe.contains(['"', '/', '%'])
            || exe.chars().any(char::is_control)
            || exe.split('\\').any(|p| matches!(p, "" | "." | ".."))
            || !exe
                .rsplit('\\')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("silex.exe"))
            || command.encode_utf16().count() >= 260
        {
            return Err(INVALID);
        }
        Ok(Self { exe, command })
    }

    fn status(&self, store: &impl Store) -> Result<Status, &'static str> {
        let owner = store.get(Entry::Owner)?;
        let command = store.get(Entry::Command)?;
        match (owner.as_deref(), command.as_deref()) {
            (None, None) => Ok(Status::Off),
            (Some(owner), Some(command)) if owner == self.exe && command == self.command => {
                Ok(if store.disabled()? {
                    Status::DisabledByWindows
                } else {
                    Status::On
                })
            }
            _ => Ok(Status::OtherInstall),
        }
    }

    fn apply(&self, store: &mut impl Store, reviewed: Status) -> Result<Status, &'static str> {
        if reviewed == Status::OtherInstall || self.status(store)? != reviewed {
            return Err(CHANGED);
        }
        let enable = reviewed == Status::Off;
        if enable {
            store.replace(Entry::Owner, None, Some(self.exe))?;
            if let Err(error) = store.replace(Entry::Command, None, Some(&self.command)) {
                // Only roll back the marker just created for this executable.
                store.replace(Entry::Owner, Some(self.exe), None)?;
                return Err(error);
            }
        } else {
            store.replace(Entry::Command, Some(&self.command), None)?;
            store.replace(Entry::Owner, Some(self.exe), None)?;
        }
        let status = self.status(store)?;
        match (enable, status) {
            (true, Status::On | Status::DisabledByWindows) | (false, Status::Off) => Ok(status),
            _ => Err(FAILED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        owner: Option<String>,
        command: Option<String>,
        disabled: bool,
        writes: usize,
        fail_command: bool,
    }

    impl Store for Mock {
        fn get(&self, entry: Entry) -> Result<Option<String>, &'static str> {
            Ok(match entry {
                Entry::Owner => self.owner.clone(),
                Entry::Command => self.command.clone(),
            })
        }
        fn disabled(&self) -> Result<bool, &'static str> {
            Ok(self.disabled)
        }
        fn replace(
            &mut self,
            entry: Entry,
            expected: Option<&str>,
            value: Option<&str>,
        ) -> Result<(), &'static str> {
            if self.get(entry)?.as_deref() != expected {
                return Err(CHANGED);
            }
            if entry == Entry::Command && self.fail_command {
                return Err(FAILED);
            }
            self.writes += 1;
            let slot = match entry {
                Entry::Owner => &mut self.owner,
                Entry::Command => &mut self.command,
            };
            *slot = value.map(str::to_owned);
            Ok(())
        }
    }

    const EXE: &str = r"C:\Example Apps\Silex\silex.exe";

    #[test]
    fn startup_contract_matches_the_packaged_uninstaller() {
        let installer = include_str!("../../../packaging/windows/silex.iss");
        let adapter = include_str!("windows/registry.rs");
        for path in [
            r"Software\mkusaka\Silex\Setup",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
        ] {
            assert!(adapter.contains(path) && installer.contains(path));
        }
        assert!(installer.contains("ClearValue(StartupKey, 'Silex', Command)"));
        assert!(installer.contains("Owned('Startup', Exe)"));
        assert!(installer.contains("--background"));
    }

    #[test]
    fn explicit_startup_matches_setup_and_preserves_windows_approval() {
        let install = Install::new(EXE).unwrap();
        let mut store = Mock::default();
        assert_eq!(install.status(&store), Ok(Status::Off));
        assert_eq!(store.writes, 0);
        assert_eq!(install.apply(&mut store, Status::Off), Ok(Status::On));
        assert_eq!(store.owner.as_deref(), Some(EXE));
        assert_eq!(
            store.command.as_deref(),
            Some(r#""C:\Example Apps\Silex\silex.exe" --background"#)
        );
        store.disabled = true;
        assert_eq!(install.apply(&mut store, Status::On), Err(CHANGED));
        assert_eq!(install.status(&store), Ok(Status::DisabledByWindows));
        assert_eq!(
            install.apply(&mut store, Status::DisabledByWindows),
            Ok(Status::Off)
        );
        assert!(store.disabled);
        assert_eq!(
            install.apply(&mut store, Status::Off),
            Ok(Status::DisabledByWindows)
        );
    }

    #[test]
    fn reject_stale_unowned_and_modified_login_entries() {
        let install = Install::new(EXE).unwrap();
        for (owner, command) in [
            (None, Some(install.command.clone())),
            (Some(EXE.into()), None),
            (Some("other".into()), Some(install.command.clone())),
            (
                Some(EXE.into()),
                Some(format!("{} --show", install.command)),
            ),
        ] {
            let mut store = Mock {
                owner,
                command,
                ..Default::default()
            };
            assert_eq!(install.status(&store), Ok(Status::OtherInstall));
            for reviewed in [Status::Off, Status::On, Status::OtherInstall] {
                assert_eq!(install.apply(&mut store, reviewed), Err(CHANGED));
            }
            assert_eq!(store.writes, 0);
        }
    }

    #[test]
    fn failed_registration_releases_only_our_receipt_and_invalid_paths_are_rejected() {
        let install = Install::new(EXE).unwrap();
        let mut store = Mock {
            fail_command: true,
            ..Default::default()
        };
        assert_eq!(install.apply(&mut store, Status::Off), Err(FAILED));
        assert_eq!(install.status(&store), Ok(Status::Off));
        for path in [
            "",
            "界",
            "silex.exe",
            r"\\network\silex.exe",
            r"C:\other.exe",
            r#"C:\x"\silex.exe"#,
            r"C:\%ENV%\silex.exe",
            r"C:\..\silex.exe",
        ] {
            assert!(Install::new(path).is_err());
        }
        assert!(Install::new(r"C:\アプリ\silex.exe").is_ok());
    }
}
