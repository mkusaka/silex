//! Discover only explicitly installed profile scripts. No execution during indexing.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[derive(Clone, Debug)]
pub struct Script {
    pub title: String,
    pub file: String,
    pub aliases: String,
    pub description: String,
    pub argument: Option<String>,
    pub mode: String,
    // The demo catalog has metadata only. It cannot bind to a real script,
    // even if a user happens to have a file with the same name.
    source: Option<(PathBuf, [u8; 32])>,
}
fn read(file: &Path) -> Option<Vec<u8>> {
    let meta = file.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 262144 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(file)
        .ok()?
        .take(262145)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= 262144 && !bytes.contains(&0)).then_some(bytes)
}
fn parse(path: PathBuf, bytes: &[u8]) -> Option<Script> {
    let file = path.file_name()?.to_str()?.to_owned();
    if file.starts_with('.') || file.chars().any(char::is_control) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.starts_with("#!")
        && !matches!(
            path.extension()?.to_str()?,
            "sh" | "py" | "js" | "ps1" | "rb" | "bash" | "zsh"
        )
    {
        return None;
    }
    let title = path.file_stem()?.to_str()?.replace(['-', '_'], " ");
    let mut cmd = Script {
        title,
        file,
        aliases: String::new(),
        argument: None,
        description: String::new(),
        mode: "compact".into(),
        source: Some((path, Sha256::digest(bytes).into())),
    };
    for line in text.lines().take(64) {
        let line = line.trim().trim_start_matches(['#', '/']).trim();
        let Some(kv) = line
            .strip_prefix("@switchblade.")
            .or_else(|| line.strip_prefix("@raycast."))
        else {
            continue;
        };
        let Some((k, v)) = kv.split_once(char::is_whitespace) else {
            continue;
        };
        let v = v.trim();
        if v.is_empty() || v.len() > 512 {
            continue;
        }
        match k.to_ascii_lowercase().as_str() {
            "title" => cmd.title = v.into(),
            "alias" | "packagename" | "keywords" => {
                cmd.aliases.push_str(v);
                cmd.aliases.push(' ')
            }
            "description" | "subtitle" => cmd.description = v.into(),
            "mode" => cmd.mode = v.into(),
            "argument1" | "argument" => {
                cmd.argument = Some(
                    serde_json::from_str::<serde_json::Value>(v)
                        .ok()
                        .and_then(|s| s["placeholder"].as_str().map(str::to_owned))
                        .unwrap_or_else(|| "Argument".into()),
                )
            }
            _ => {}
        }
    }
    Some(cmd)
}
pub(crate) fn demo() -> Vec<Script> {
    [
        (
            "flush-dns.sh",
            "Flush DNS Cache",
            "silent",
            "dns cache network",
            "Reset the macOS resolver cache",
            None,
        ),
        (
            "git-status.sh",
            "Git Status Summary",
            "fullOutput",
            "Developer",
            "",
            None,
        ),
        (
            "local-ip.js",
            "Copy Local IP",
            "compact",
            "ip address",
            "",
            None,
        ),
        (
            "jq-filter.sh",
            "Filter JSON with jq",
            "paste",
            "jq json filter transform",
            "Pipe selection or clipboard JSON through jq",
            Some("jq expression"),
        ),
    ]
    .into_iter()
    .map(
        |(file, title, mode, aliases, description, argument)| Script {
            file: file.into(),
            title: title.into(),
            mode: mode.into(),
            aliases: aliases.into(),
            description: description.into(),
            argument: argument.map(str::to_owned),
            source: None,
        },
    )
    .collect()
}

pub fn catalog(home: &Path) -> Vec<Script> {
    let dir = home.join("config/scripts");
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return vec![];
    }
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .take(8192)
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let bytes = read(&path)?;
            parse(path, &bytes)
        })
        .collect()
}
impl Script {
    pub fn run(&self, arg: &str) -> Result<String, String> {
        if arg.len() > 4096 || arg.contains('\0') {
            return Err("Invalid argument".into());
        }
        let (path, digest) = self.source.as_ref().ok_or("Demo scripts cannot run")?;
        let bytes = read(path).ok_or("Script unavailable")?;
        if Sha256::digest(&bytes)[..] != *digest {
            return Err("Script changed. Reload Scripts and review it again.".into());
        }
        let full = path.canonicalize().map_err(|_| "Cannot locate script")?;
        let mut child = if !cfg!(windows) && bytes.starts_with(b"#!") {
            Command::new(&full)
        } else {
            let exe = match path.extension().and_then(|e| e.to_str()) {
                Some("py") => "python3",
                Some("sh") => "sh",
                Some("bash") => "bash",
                Some("zsh") => "zsh",
                Some("js") => "node",
                Some("rb") => "ruby",
                Some("ps1") => "pwsh",
                _ => return Err("No supported interpreter".into()),
            };
            let mut c = Command::new(exe);
            if exe == "pwsh" {
                c.args(["-NoProfile", "-NonInteractive", "-File"]);
            }
            c.arg(&full);
            c
        };
        if self.argument.is_some() {
            child.arg(arg);
        }
        let mut process = child
            .current_dir(full.parent().ok_or("Missing directory")?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start script. Check permissions and interpreter.")?;
        let pipe = process.stdout.take().ok_or("Missing stdout")?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let read = pipe.take(65537).read_to_end(&mut out);
            let _ = tx.send(read.map(|_| out));
        });
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            match process.try_wait() {
                Ok(Some(s)) if s.success() => break,
                Ok(Some(_)) => return Err("Script exited unsuccessfully".into()),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = process.kill();
                    let _ = process.wait();
                    return Err("Script timed out".into());
                }
            }
        }
        let bytes = rx
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| "No output")?
            .map_err(|_| "Cannot read output")?;
        if bytes.len() > 65536 {
            return Err("Output exceeds 64 KiB".into());
        }
        Ok(if self.mode == "silent" || bytes.is_empty() {
            "Script completed".into()
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_commands_cannot_resolve_a_local_file() {
        let commands = demo();
        assert_eq!(commands.len(), 4);
        assert_eq!(commands[3].argument.as_deref(), Some("jq expression"));
        for item in commands {
            assert!(item.source.is_none());
            assert_eq!(item.run("").unwrap_err(), "Demo scripts cannot run");
        }
    }
    #[test]
    fn parse_raycast_header() {
        let s = parse(
            "demo.sh".into(),
            br#"# @raycast.title Print
# @switchblade.alias echo
# @raycast.argument1 {"placeholder":"Text"}"#,
        )
        .unwrap();
        assert_eq!(s.argument.as_deref(), Some("Text"));
        assert_eq!(s.title, "Print");
        assert_eq!(s.aliases.trim(), "echo");
    }
    #[cfg(unix)]
    #[test]
    fn literal_argument_and_changed_script() {
        let dir = std::env::temp_dir().join(format!("silex-scripts-{}", std::process::id()));
        let folder = dir.join("config/scripts");
        crate::private_dir(&folder).unwrap();
        let file = folder.join("show.sh");
        fs::write(&file, "# @switchblade.argument1 {}\nprintf '%s' \"$1\"").unwrap();
        let cmd = catalog(&dir).pop().unwrap();
        let literal = "space $HOME * and 'quotes'";
        assert_eq!(cmd.run(literal).unwrap(), literal);
        fs::write(file, "different").unwrap();
        assert!(cmd.run(literal).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
