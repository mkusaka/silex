//! Inspect local receipts without invoking Homebrew. A matching link with an
//! unverifiable receipt blocks manual removal.
use super::{Result, execute, identity};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
const AMBIGUOUS: &str = "Cannot verify Homebrew ownership. Review the cask in Homebrew.";
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Cask {
    pub(super) token: String,
    pub(super) zap: bool,
    brew: PathBuf,
    receipt: Value,
    definition: Value,
    config: Value,
}
fn json(path: &Path) -> Result<Value> {
    if identity(path)?.len > 2_097_152 || !path.is_file() {
        return Err(AMBIGUOUS.into());
    }
    let bytes = fs::read(path).map_err(|_| AMBIGUOUS)?;
    serde_json::from_slice(&bytes).map_err(|_| AMBIGUOUS.into())
}
fn token_valid(s: &str) -> bool {
    s.len() < 128
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+_.@-".contains(&b))
}
impl Cask {
    fn valid(&self, version: &str, source: &str, app: &Path, home: &Path) -> Option<bool> {
        if !token_valid(&self.token)
            || self.receipt["source"]["tap"] != "homebrew/cask"
            || self.receipt["source"]["version"] != version
            || self
                .definition
                .get("token")
                .is_some_and(|v| v != &self.token)
            || self.definition.get("version").is_some_and(|v| v != version)
            || !self.config.is_object()
            || !self.definition.is_object()
        {
            return None;
        }
        let mut dir = PathBuf::from("/Applications");
        for key in ["default", "env", "explicit"] {
            if let Some(options) = self.config.get(key)
                && let Some(value) = options.as_object()?.get("appdir")
            {
                let path = value.as_str()?;
                dir = path
                    .strip_prefix("~/")
                    .map(|p| home.join(p))
                    .unwrap_or_else(|| path.into());
            }
        }
        if app.parent()? != dir {
            return None;
        }
        let mut found = false;
        let mut zap = false;
        let artifacts = self
            .receipt
            .get("uninstall_artifacts")
            .unwrap_or(&self.definition["artifacts"])
            .as_array()?;
        for artifact in artifacts {
            let obj = artifact.as_object()?;
            zap |= obj.contains_key("zap");
            if let Some(args) = obj.get("app") {
                let args = args.as_array()?;
                if found || args.first()? != source || args.len() > 2 {
                    return None;
                }
                let target = if let Some(options) = args.get(1) {
                    if let Some(target) = options.as_object()?.get("target") {
                        target.as_str()?
                    } else {
                        source
                    }
                } else {
                    source
                };
                if app.file_name()?.to_str()? != target
                    || obj
                        .get("target")
                        .is_some_and(|s| s.as_str() != app.to_str())
                {
                    return None;
                }
                found = true;
            }
        }
        found.then_some(zap)
    }
    fn command(&self, zap: bool) -> Result<Command> {
        if !token_valid(&self.token) || (zap && !self.zap) {
            return Err(AMBIGUOUS.into());
        }
        let mut command = Command::new(&self.brew);
        command.args(["uninstall", "--cask"]);
        if zap {
            command.arg("--zap");
        }
        command
            .arg(&self.token)
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ANALYTICS", "1");
        Ok(command)
    }
    pub(super) fn uninstall(&self, zap: bool) -> Result<()> {
        execute(self.command(zap)?, None, false, 120).map_err(|_| {
            "Homebrew failed or timed out. Check installation status before retrying.".to_string()
        })?;
        Ok(())
    }
}
fn entries(dir: &Path) -> Result<Vec<PathBuf>> {
    identity(dir)?;
    fs::read_dir(dir)
        .map_err(|_| AMBIGUOUS)?
        .filter(|e| {
            !e.as_ref()
                .is_ok_and(|f| f.file_name().to_string_lossy().starts_with('.'))
        })
        .map(|e| e.map(|f| f.path()).map_err(|_| AMBIGUOUS.into()))
        .collect()
}
fn name(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AMBIGUOUS.into())
}
pub(super) fn detect(app: &Path, home: &Path) -> Result<Option<Cask>> {
    let mut matched = None;
    for prefix in ["/opt/homebrew", "/usr/local"].map(PathBuf::from) {
        let room = prefix.join("Caskroom");
        if !room.try_exists().map_err(|_| AMBIGUOUS)? {
            continue;
        }
        for root in entries(&room)?.into_iter().filter(|p| p.is_dir()) {
            let token = name(&root)?;
            for stage in entries(&root)?.into_iter().filter(|p| p.is_dir()) {
                let version = name(&stage)?;
                for link in entries(&stage)?.into_iter().filter(|p| {
                    p.is_symlink() && p.extension().is_some_and(|v| v.eq_ignore_ascii_case("app"))
                }) {
                    if !link.canonicalize().is_ok_and(|v| v == app) {
                        continue;
                    }
                    let brew = prefix.join("bin/brew");
                    if matched.is_some()
                        || fs::read_link(&link).map_err(|_| AMBIGUOUS)? != app
                        || !brew.is_file()
                    {
                        return Err(AMBIGUOUS.into());
                    }
                    let meta = root.join(".metadata");
                    if entries(&meta)?
                        .iter()
                        .any(|p| p.is_dir() && p != &meta.join(version))
                    {
                        return Err(AMBIGUOUS.into());
                    }
                    let stamps = entries(&meta.join(version))?;
                    let [stamp] = stamps.as_slice() else {
                        return Err(AMBIGUOUS.into());
                    };
                    let config = meta.join("config.json");
                    let mut cask = Cask {
                        token: token.into(),
                        zap: false,
                        brew,
                        receipt: json(&meta.join("INSTALL_RECEIPT.json"))?,
                        definition: json(&stamp.join("Casks").join(format!("{token}.json")))?,
                        config: if config.try_exists().map_err(|_| AMBIGUOUS)? {
                            json(&config)?
                        } else {
                            serde_json::json!({})
                        },
                    };
                    cask.zap = cask
                        .valid(version, name(&link)?, app, home)
                        .ok_or(AMBIGUOUS)?;
                    matched = Some(cask);
                }
            }
        }
    }
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn receipt_requires_unique_artifact_and_trusted_source() {
        let mut c = Cask {
            token: "sample".into(),
            zap: false,
            brew: "brew".into(),
            receipt: json!({"source":{"tap":"homebrew/cask","version":"1"}}),
            definition: json!({"token":"sample","artifacts":[{"app":["Test.app"]},{"zap":[]}]}),
            config: json!({}),
        };
        let app = Path::new("/Applications/Test.app");
        let check = |c: &Cask| c.valid("1", "Test.app", app, Path::new("/home"));
        assert_eq!(check(&c), Some(true));
        assert!(c.command(true).is_err());
        c.zap = true;
        assert_eq!(
            c.command(true).unwrap().get_args().collect::<Vec<_>>(),
            ["uninstall", "--cask", "--zap", "sample"]
        );
        c.receipt["source"]["tap"] = json!("other/tap");
        assert_eq!(check(&c), None);
        c.receipt["source"]["tap"] = json!("homebrew/cask");
        c.definition["artifacts"] = json!([{"app":["Test.app"]},{"app":["Other.app"]}]);
        assert_eq!(check(&c), None);
        for bad in ["", "--help", "a/b", "a;brew", "A"] {
            assert!(!token_valid(bad));
        }
    }
}
