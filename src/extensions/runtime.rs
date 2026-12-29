//! Expand inputs exactly once. A plan runs only when confirmed in the desktop.
use super::*;
use crate::services::{Cancel, Provider, checked};
use std::process::Command as Process;

#[derive(Default)]
pub struct Inputs {
    pub argument: String,
    pub selection: String,
    pub clipboard: String,
}
pub enum Plan {
    Url(String),
    Program(Vec<String>),
    Prompt(Provider, String),
}
pub(super) fn direct(argv: &[String]) -> bool {
    let Some(program) = argv.first() else {
        return false;
    };
    let exe = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let exe = exe.trim_end_matches(".exe");
    !exe.is_empty()
        && !program.starts_with('-')
        && !program.contains(['{', '}'])
        && !matches!(
            exe,
            "env"
                | "sh"
                | "zsh"
                | "dash"
                | "bash"
                | "fish"
                | "ksh"
                | "tcsh"
                | "csh"
                | "cmd"
                | "pwsh"
                | "powershell"
                | "wscript"
                | "cscript"
                | "osascript"
        )
        && !exe.ends_with(".bat")
        && !exe.ends_with(".cmd")
        && !argv.iter().any(|s| s.contains('\0'))
}
fn percent(raw: &str) -> String {
    let mut out = String::new();
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'~' | b'.') {
            out.push(b as char)
        } else {
            use std::fmt::Write;
            write!(out, "%{b:02X}").unwrap()
        }
    }
    out
}
fn applescript(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
impl Command {
    fn argument_token(&self, word: &str) -> bool {
        matches!(word, "arg" | "query") || self.argument.as_deref() == Some(word)
    }
    pub fn requires(&self, key: &str) -> bool {
        self.input == key
            || self
                .parts
                .iter()
                .any(|part| part.contains(&format!("{{{key}}}")))
    }
    pub fn plan(&self, home: &Path, input: &Inputs) -> Result<Plan, String> {
        if self.argument.is_some() && !self.optional && input.argument.trim().is_empty() {
            return Err("Enter the required argument.".into());
        }
        for (k, v) in [
            ("selection", &input.selection),
            ("clipboard", &input.clipboard),
            ("argument", &input.argument),
        ] {
            if v.len() > 16384 || v.contains('\0') {
                return Err("Use at most 16 KiB per field.".into());
            }
            if self.requires(k) && v.is_empty() {
                return Err(format!("Provide the {k} text first."));
            }
        }
        let mut out: Vec<String> = Vec::new();
        let mut total = 0;
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        for raw in &self.parts {
            if self.target == "argv"
                && self.optional
                && input.argument.is_empty()
                && raw
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                    .is_some_and(|s| self.argument_token(s))
            {
                if out.len() > 1 && out.last().is_some_and(|s| s.starts_with("--")) {
                    out.pop();
                }
                continue;
            }
            let mut rest = raw.as_str();
            let mut result = String::new();
            while let Some((prefix, tail)) = rest.split_once('{') {
                result.push_str(prefix);
                let Some((token, after)) = tail.split_once('}') else {
                    result.push('{');
                    rest = tail;
                    break;
                };
                let value = match token {
                    k if self.argument_token(k) => {
                        if self.argument.is_some() {
                            input.argument.as_str()
                        } else {
                            ""
                        }
                    }
                    "selection" => input.selection.as_str(),
                    "clipboard" => input.clipboard.as_str(),
                    "date" if self.target == "prompt" => date.as_str(),
                    _ => {
                        result.push('{');
                        rest = tail;
                        continue;
                    }
                };
                match self.target.as_str() {
                    "url" => result.push_str(&percent(value)),
                    "applescript" => result.push_str(&applescript(value)),
                    _ => result.push_str(value),
                }
                if result.len() > 262144 {
                    return Err("Expanded command too large.".into());
                }
                rest = after;
            }
            result.push_str(rest);
            total += result.len();
            if total > 262144 {
                return Err("Expanded command too large.".into());
            }
            out.push(result);
        }
        match self.target.as_str() {
            "argv" if direct(&out) => Ok(Plan::Program(out)),
            "applescript" if cfg!(target_os = "macos") => Ok(Plan::Program(vec![
                "/usr/bin/osascript".into(),
                "-e".into(),
                out.remove(0),
            ])),
            "applescript" => Err("AppleScript requires macOS.".into()),
            "url" => {
                let url = out.remove(0);
                template(&url, None)?;
                Ok(Plan::Url(url))
            }
            "prompt" => {
                let mut provider = Provider::load(home)?;
                if !self.model.is_empty() {
                    provider.model = self.model.clone()
                }
                if !provider.opencode && provider.model.is_empty() {
                    return Err("Set the default AI command model before sending.".into());
                }
                let mut prompt = out.remove(0);
                if !matches!(self.input.as_str(), "" | "none")
                    && !self.parts[0].contains(&format!("{{{}}}", self.input))
                {
                    prompt.push_str("\n\n");
                    prompt.push_str(if self.input == "selection" {
                        &input.selection
                    } else {
                        &input.clipboard
                    });
                }
                Ok(Plan::Prompt(provider, prompt))
            }
            _ => Err("Unsupported target.".into()),
        }
    }
}
impl Plan {
    pub fn preview(&self) -> String {
        match self {
            Self::Program(parts) => serde_json::to_string_pretty(parts).unwrap(),
            Self::Url(url) => url.clone(),
            Self::Prompt(provider, prompt) => {
                format!("{} · {}\n\n{prompt}", provider.endpoint, provider.model)
            }
        }
    }
    pub fn run(self, stop: &Cancel) -> Result<String, String> {
        match self {
            Self::Url(url) => {
                if url.starts_with("https://") || url.starts_with("http://") {
                    crate::platform::open(&url)?;
                } else if cfg!(target_os = "macos")
                    && (url.starts_with("cleanshot://") || url.starts_with("hex://"))
                {
                    checked(Process::new("/usr/bin/open").arg(url), None, 8192, stop, 10)?;
                } else {
                    return Err("This app URL requires macOS.".into());
                }
                Ok("Opened".into())
            }
            Self::Program(args) => {
                let mut cmd = Process::new(&args[0]);
                cmd.args(&args[1..]).env_clear();
                for name in [
                    "PATH",
                    "HOME",
                    "USERPROFILE",
                    "LANG",
                    "TEMP",
                    "TMPDIR",
                    "SystemRoot",
                    "DISPLAY",
                    "WAYLAND_DISPLAY",
                    "XDG_RUNTIME_DIR",
                ] {
                    if let Some(v) = std::env::var_os(name) {
                        cmd.env(name, v);
                    }
                }
                let bytes = checked(&mut cmd, None, 1048576, stop, 120)?;
                Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
            }
            Self::Prompt(p, text) => p.ask(&[], &text, stop),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(target: &str) -> Command {
        parse(&format!(
            "schema=1\nslug='test'\n[[commands]]\nname='one'\ntitle='One'\n{target}"
        ))
        .unwrap()
        .commands
        .remove(0)
    }
    #[test]
    fn single_pass_substitution_and_optional_flags() {
        let cmd = fixture(
            "argv=['demo','--topic','{topic}','{selection}']\n[[commands.arguments]]\nname='topic'\noptional=true",
        );
        let input = Inputs {
            selection: "{topic}".into(),
            ..Inputs::default()
        };
        let Plan::Program(args) = cmd.plan(Path::new("."), &input).unwrap() else {
            panic!()
        };
        assert_eq!(args, ["demo", "{topic}"]);
        let input = Inputs {
            argument: "two words".into(),
            ..input
        };
        let Plan::Program(args) = cmd.plan(Path::new("."), &input).unwrap() else {
            panic!()
        };
        assert_eq!(args, ["demo", "--topic", "two words", "{topic}"]);
        let url = fixture("url='https://example.org/?v={arg}&s={selection}'\narg='Query'");
        let Plan::Url(url) = url.plan(Path::new("."), &input).unwrap() else {
            panic!()
        };
        assert_eq!(url, "https://example.org/?v=two%20words&s=%7Btopic%7D");
        assert_eq!(applescript("a\n\"b"), "a\\n\\\"b");
    }
    #[test]
    fn prompt_inputs_are_explicit_and_model_overrides_are_local() {
        let home = std::env::temp_dir().join(format!("silex-prompt-{}", getrandom::u64().unwrap()));
        let cmd = fixture("prompt='Rewrite {date}'\ninput='selection'\nmodel='local/test'");
        assert!(cmd.plan(&home, &Inputs::default()).is_err());
        let Plan::Prompt(provider, text) = cmd
            .plan(
                &home,
                &Inputs {
                    selection: "{clipboard}".into(),
                    ..Inputs::default()
                },
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(provider.model, "local/test");
        assert!(text.starts_with("Rewrite ") && text.ends_with("\n\n{clipboard}"));
        assert!(!text.contains("{date}"));
        assert!(!home.exists());
    }
    #[test]
    fn explicit_program_invocation_only() {
        assert!(!direct(&["sh".into(), "-c".into(), "echo blocked".into()]));
        assert!(!direct(&["{query}".into()]));
        #[cfg(unix)]
        {
            let cmd = fixture("command=['printf','%s','{query}']\narg='Value'");
            let input = Inputs {
                argument: "one two; $value".into(),
                ..Inputs::default()
            };
            let result = cmd
                .plan(Path::new("."), &input)
                .unwrap()
                .run(&Cancel::default())
                .unwrap();
            assert_eq!(result, "one two; $value");
        }
    }
}
