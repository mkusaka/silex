//! Only the two installer-owned values are writable. Windows controls approval.
use super::{CHANGED, Entry, INVALID, Install, Status, Store};
use winsafe::{HKEY, RegistryValue, co};

const ACCESS: &str = "Could not access your startup settings.";
const OWNER: &str = r"Software\mkusaka\Silex\Setup";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

struct CurrentUser;

fn value(key: &str, name: &str) -> Result<Option<RegistryValue>, &'static str> {
    match HKEY::CURRENT_USER
        .RegOpenKeyEx(Some(key), co::REG_OPTION::default(), co::KEY::QUERY_VALUE)
        .and_then(|key| key.RegQueryValueEx(Some(name)))
    {
        Ok(value) => Ok(Some(value)),
        Err(co::ERROR::FILE_NOT_FOUND | co::ERROR::PATH_NOT_FOUND) => Ok(None),
        Err(_) => Err(ACCESS),
    }
}

fn location(entry: Entry) -> (&'static str, &'static str) {
    match entry {
        Entry::Owner => (OWNER, "Startup"),
        Entry::Command => (RUN, "Silex"),
    }
}

impl Store for CurrentUser {
    fn get(&self, entry: Entry) -> Result<Option<String>, &'static str> {
        let (key, name) = location(entry);
        match value(key, name)? {
            None => Ok(None),
            Some(RegistryValue::Sz(text)) => Ok(Some(text)),
            _ => Err(ACCESS),
        }
    }

    fn disabled(&self) -> Result<bool, &'static str> {
        match value(APPROVED, "Silex")? {
            None => Ok(false),
            Some(RegistryValue::Binary(bytes)) if !bytes.is_empty() => Ok(bytes[0] & 1 != 0),
            _ => Err(ACCESS),
        }
    }

    fn replace(
        &mut self,
        entry: Entry,
        expected: Option<&str>,
        data: Option<&str>,
    ) -> Result<(), &'static str> {
        let (path, name) = location(entry);
        let key = if data.is_some() {
            HKEY::CURRENT_USER
                .RegCreateKeyEx(
                    path,
                    None,
                    co::REG_OPTION::NON_VOLATILE,
                    co::KEY::SET_VALUE,
                    None,
                )
                .map_err(|_| ACCESS)?
                .0
        } else {
            HKEY::CURRENT_USER
                .RegOpenKeyEx(Some(path), co::REG_OPTION::default(), co::KEY::SET_VALUE)
                .map_err(|_| ACCESS)?
        };
        if self.get(entry)?.as_deref() != expected {
            return Err(CHANGED);
        }
        match data {
            Some(text) => key.RegSetValueEx(Some(name), RegistryValue::Sz(text.to_owned())),
            None => key.RegDeleteValue(Some(name)),
        }
        .map_err(|_| ACCESS)
    }
}

pub(in crate::preferences::login) fn check(
    reviewed: Option<Status>,
) -> Result<Status, &'static str> {
    if cfg!(test) {
        return Err("Startup registration disabled during tests.");
    }
    let exe = std::env::current_exe().map_err(|_| INVALID)?;
    let install = Install::new(exe.to_str().ok_or(INVALID)?)?;
    match reviewed {
        Some(status) => install.apply(&mut CurrentUser, status),
        None => install.status(&CurrentUser),
    }
}
