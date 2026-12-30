//! Resolve help before opening a launcher, profile or control transport.
use crate::config_cli;

const CONTROL: &str = "usage: silex [ctl] [--socket PATH] <command> [args...]

commands:
  status                        session state or offline profile counts
  inspect [--mode MODE]                view the current mode and rows
  mode <name> [--reveal]        switch the session to another view
  search <query> [--limit N]    ranked launcher results
  commands                      view, command and settings tab identifiers
  run <command|app> [--reveal]  invoke a supported action
  toast <message> [--reveal]    set the status message
  logs [--limit N] [--clear]    read recent messages and optionally clear them
  show | hide | quit            control the connected session
  pin [toggle|on|off]           change panel pinning over a socket
  reload-shaders [--dir DIR]    reload desktop shaders over a socket
  config list|get|set|reset     see config --help
  ai-model [get|set ID|reset]   see ai-model --help
  opencode-url [get|set URL|reset]
  snippets list|add|remove
  quicklinks list|add|remove|save-tab
  active-tab                    read the active browser tab
  open <silex://...>            resolve a launcher link
  import <path> [--format FMT] [--dry-run]
  ext new|install|remove|validate|inspect
  ext logs <slug>               read the redacted plugin snapshot
  ext list [--demo] [--json] | ext icons [--json]
  mcp [--socket PATH]           serve JSON-RPC over standard input and output

Use --socket PATH to control a running session. Add --demo before ctl for synthetic data.";

const SOCKET: &str = "silex: --socket needs a value (try --help)";
const SCREENSHOT: &str = "usage: silex screenshot <path.png>";
const ENDPOINT: &str = "usage: silex ctl opencode-url [get | set <url> | <url> | reset]";
const IMPORT: &str = "usage: silex [ctl] import <path> [--format auto|raycast|alfred|espanso|csv|macos-plist|textexpander|json] [--dry-run]";
const SNIPPETS: &str =
    "usage: silex snippets list | add <keyword> <name> <content> | remove <keyword>";
const QUICKLINKS: &str = "usage: silex quicklinks list | add <keyword> <url> [--name N] [--symbol S] [--app A] | remove <keyword> | save-tab [--keyword K] [--name N]";

const IMPORT_VALUE: &str = "silex: --format needs a value";
const IMPORT_UNKNOWN: &str = "silex: unknown import format (see silex ctl import --help)";
const NAME: &str = "silex: --name needs a value";
const SYMBOL: &str = "silex: --symbol needs a value";
const APP: &str = "silex: --app needs a value";

// Empty metadata can mean "clear" in MCP. A named CLI option always needs a value.
fn check_options(options: &[String]) -> Result<(), String> {
    let mut original = false;
    for pair in options.chunks(2) {
        let error = match pair[0].as_str() {
            "--name" => NAME,
            "--symbol" => SYMBOL,
            "--app" => APP,
            "--orig-keyword" if !original => {
                original = true;
                QUICKLINKS
            }
            _ => return Err(QUICKLINKS.into()),
        };
        if pair
            .get(1)
            .is_none_or(|value| value.trim().is_empty() || value.starts_with("--"))
        {
            return Err(error.into());
        }
    }
    Ok(())
}

fn check_control(args: &[String]) -> Result<(), String> {
    let Some((command, tail)) = args.split_first() else {
        return Ok(());
    };
    if matches!(tail, [flag] if help(flag)) {
        return Ok(());
    }
    match command.as_str() {
        "import" => silex::migration::check_control_args(tail).map_err(|e| match e.as_str() {
            "missing format" => IMPORT_VALUE.into(),
            "unknown import format" => IMPORT_UNKNOWN.into(),
            _ => IMPORT.into(),
        }),
        "quicklinks" | "snippets" => {
            let links = command == "quicklinks";
            match tail {
                [] => Ok(()),
                [op, ..] if op == "list" => Ok(()),
                [op, _] if op == "remove" => Ok(()),
                [op, _, _, options @ ..] if links && op == "add" => check_options(options),
                [op, ..] if links && op == "save-tab" => Ok(()),
                [op, _, _, _, ..] if !links && op == "add" => Ok(()),
                _ => Err(if links { QUICKLINKS } else { SNIPPETS }.into()),
            }
        }
        _ => Ok(()),
    }
}

pub fn is_usage_error(message: &str) -> bool {
    matches!(
        message,
        SOCKET
            | SCREENSHOT
            | IMPORT
            | SNIPPETS
            | QUICKLINKS
            | ENDPOINT
            | IMPORT_VALUE
            | IMPORT_UNKNOWN
            | NAME
            | SYMBOL
            | APP
    )
}

fn help(arg: &str) -> bool {
    matches!(arg, "help" | "--help" | "-h")
}

pub fn topic(ctl: bool, args: &[String]) -> Result<Option<String>, String> {
    if args == ["--socket"] || args == ["mcp", "--socket"] {
        return Err(SOCKET.into());
    }
    if args == ["screenshot"] {
        return Err(SCREENSHOT.into());
    }
    if ctl && args.first().is_none_or(|first| help(first)) {
        return Ok(Some(CONTROL.into()));
    }
    if ctl {
        check_control(args)?;
    }
    if let [verb, tail @ ..] = args
        && verb == "opencode-url"
    {
        return match tail {
            [op] if help(op) => Ok(Some(ENDPOINT.into())),
            [] => Ok(None),
            [op] if op != "set" && !op.starts_with('-') => Ok(None),
            [op, _] if op == "set" => Ok(None),
            _ => Err(ENDPOINT.into()),
        };
    }
    if args == ["import"] {
        return Err(IMPORT.into());
    }
    let [verb, flag] = args else { return Ok(None) };
    if !help(flag) {
        return Ok(None);
    }
    match verb.as_str() {
        "ext" | "extensions" => Ok(Some("usage: silex ext <new <slug> [--dir <parent>] | install <source> [--yes] | remove <slug> [--purge] | validate <path> [--json] | list [--demo] [--json] | icons [--json] | logs <slug> | inspect <slug> | enable <id> | disable <id>>".into())),
        "config" => Ok(Some(format!("{}

Commands:
  list [--json]         inspect types, defaults and allowed values
  get <key> [--json]    read one setting
  set <key> <value>     validate a value before saving it
  reset <key>           remove a setting override
  reset --all           restore setting defaults and keep item customizations

List values accept comma-separated entries or a JSON array.
The opencode.password_set flag is read-only. Passwords are never displayed.",
            config_cli::USAGE.replace("switchblade", "silex")))),
        "import" => Ok(Some(format!("{IMPORT}

Formats:
  auto           detect the format from the file and its contents
  raycast        snippet and quicklink JSON exports
  alfred         snippet archives or JSON
  espanso        YAML matches with static text
  csv            CSV or TSV rows
  macos-plist    text replacement XML or JSON
  textexpander   plain text snippets from XML exports
  json           snippet and quicklink arrays or collections

Options:
  --format FMT   select a format explicitly
  --dry-run      preview counts and warnings without saving

With ctl, import saves by default. Standalone import previews by default and accepts --apply to save."))),
        "snippets" => Err(SNIPPETS.into()),
        "quicklinks" => Err(QUICKLINKS.into()),
        _ => Ok(None),
    }
}
