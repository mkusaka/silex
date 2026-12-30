pub mod ai_cli;
mod config;
pub mod ext_cli;
mod offline;
mod protocol;
pub use protocol::rpc;
mod results;
use crate::Launcher;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
fn typed(cmd: &str, rest: &[String]) -> bool {
    cmd == "config"
        || matches!(
            cmd,
            "config.set" | "config.reset" | "config.list" | "config.get" | "config.set-json"
        ) && !rest.first().is_some_and(|k| k == "hotkey")
}
fn collection(cmd: &str) -> bool {
    matches!(
        cmd,
        "quicklinks.add"
            | "quicklinks.remove"
            | "quicklinks.list"
            | "snippets.add"
            | "snippets.remove"
            | "snippets.list"
    )
}

fn configuration(
    config: &std::path::Path,
    demo: bool,
    cmd: &str,
    rest: &[String],
) -> Result<Value, String> {
    let rest = match rest {
        [fields @ .., flag]
            if flag == "--json"
                && (matches!(cmd, "config.get" | "config.list")
                    || (cmd == "config"
                        && fields
                            .first()
                            .is_some_and(|s| matches!(s.as_str(), "get" | "list")))) =>
        {
            fields
        }
        _ => rest,
    };
    let (op, fields) = if cmd == "config" {
        rest.split_first()
            .map_or(("list", &[][..]), |(op, args)| (op.as_str(), args))
    } else {
        (&cmd[7..], rest)
    };
    config::command(config, demo, op, fields)
}

/// Plain offline control calls do not need an application or file catalog.
/// Socket and MCP callers keep their session-specific visibility and state.
pub fn offline(home: &std::path::Path, args: &[String]) -> Option<Result<Value, String>> {
    let (cmd, rest) = args.split_first()?;
    #[cfg(any(unix, windows))]
    if cmd.trim_start().starts_with('{') {
        if !rest.is_empty() {
            return Some(Err("expected a single JSON request".into()));
        }
        return Some(offline_object(home, cmd));
    }
    let config = home.join("config");
    if cmd == "commands" && (rest.is_empty() || rest == ["--json"]) {
        return Some(Ok(offline::discovery::describe()));
    }
    if cmd == "import" {
        return Some(crate::migration::import(rest, &config));
    }
    if cmd == "opencode-url" {
        return Some(config::opencode_url(&config, rest));
    }
    if cmd == "search" {
        return Some(offline::search(home, rest));
    }
    if typed(cmd, rest) {
        return Some(configuration(&config, false, cmd, rest));
    }
    if collection(cmd) {
        return Some(crate::productivity::control(&config, false, cmd, rest));
    }
    if matches!(cmd.as_str(), "state" | "status") && (rest.is_empty() || rest == ["--json"]) {
        let count = |command| {
            crate::productivity::control(&config, false, command, &[])
                .ok()
                .and_then(|v| v.as_array().map(Vec::len))
        };
        return Some(Ok(
            json!({"running":false,"version":env!("CARGO_PKG_VERSION"),"channel":"stable","visible":false,"mode":"root","quicklinks":count("quicklinks.list"),"snippets":count("snippets.list")}),
        ));
    }
    None
}

/// A raw offline request must never fall through to desktop command dispatch.
#[cfg(any(unix, windows))]
fn offline_object(home: &std::path::Path, raw: &str) -> Result<Value, String> {
    let args = socket::decode_object(raw).map_err(|error| match error.as_str() {
        "invalid request" => "invalid json request".to_owned(),
        _ => error,
    })?;
    let (cmd, fields) = args.split_first().ok_or("missing operation")?;
    if matches!(cmd.as_str(), "status" | "commands" | "search")
        || typed(cmd, fields)
        || collection(cmd)
    {
        return offline(home, &args).ok_or("unsupported offline request")?;
    }
    Err("unsupported offline request".into())
}

fn query(args: &[String], default: usize) -> (String, usize) {
    // Upstream joins all search words. Only consume a valid trailing
    // Silex limit, so a literal option-like phrase remains searchable.
    if let [words @ .., flag, n] = args
        && flag == "--limit"
        && let Ok(limit) = n.parse()
    {
        (words.join(" "), limit)
    } else {
        (args.join(" "), default)
    }
}

/// Select a built-in panel. Never dispatch an arbitrary command by its name.
pub fn enter_navigation(
    app: &mut Launcher,
    target: &crate::links::Navigation,
) -> Result<(), String> {
    let mode = target.mode.as_str();
    app.set_mode(match mode {
        _ if target.opens_overlay() => "root",
        "new-snippet" => "snippets",
        "deck" => "clipboard",
        other => other,
    })?;
    app.options.remove("_device_navigation");
    app.options.remove("_navigation_shortcut");
    match mode {
        _ if target.opens_overlay() => {
            app.options.insert("_device_navigation".into(), mode.into());
        }
        "new-snippet" | "deck" => {
            app.options
                .insert("_navigation_shortcut".into(), mode.into());
        }
        _ => {}
    }
    Ok(())
}

/// Return only a navigation receipt to the caller. The separate query is
/// consumed by the live desktop and never becomes a result list or a log entry.
pub(crate) fn open_url(app: &mut Launcher, args: &[String]) -> Result<(Value, String), String> {
    let [url] = args else {
        return Err("expected exactly one navigation link".into());
    };
    if !app.demo {
        crate::links::check_platform(url)?;
    }
    let target = crate::links::navigation(url)?;
    if matches!(target.mode.as_str(), "clipboard" | "deck") {
        return Err("private view requires desktop".into());
    }
    if target.settings_tab.as_deref() == Some("permissions")
        && !cfg!(any(target_os = "macos", windows))
    {
        return Err("settings tab unavailable on this platform".into());
    }
    enter_navigation(app, &target)?;
    // Never revive a startup overlay through the link path.
    app.options.remove("_overlay");
    if let Some(tab) = target.settings_tab {
        app.options.insert("_settings_tab".into(), tab.into());
    } else {
        app.options.remove("_settings_tab");
    }
    let mode = match target.mode.as_str() {
        "new-snippet" => "snippets",
        "history" => "calc-history",
        "menus" => "menu_items",
        "ai" => "chat",
        "shell" => "studio3d",
        "tour" => "onboarding",
        other => other,
    };
    Ok((
        json!({"outcome":"opened", "mode":mode, "visible":true}),
        target.query,
    ))
}

pub fn dispatch(app: &mut Launcher, args: &[String]) -> Result<Value, String> {
    let (cmd, rest) = args.split_first().ok_or("expected a command")?;
    match cmd.as_str() {
        "ai-model" | "ai_model" => crate::services::ai_model(app, rest),
        "status" | "state" => {
            Ok(json!({"version":env!("CARGO_PKG_VERSION"),"mode":app.mode,"demo":app.demo}))
        }
        "inspect" | "tree" => Ok(
            json!({"mode":app.mode,"rows":app.search("",10).iter().map(crate::Row::wire).collect::<Vec<_>>()}),
        ),
        "commands" => Ok(Value::Array(
            app.preference_rows()
                .iter()
                .filter(|r| r.kind == "command")
                .map(crate::Row::wire)
                .collect(),
        )),
        "open" | "open-url" | "open_url" => open_url(app, rest).map(|(receipt, _)| receipt),
        _ if typed(cmd, rest) => {
            let report = configuration(&app.home.join("config"), app.demo, cmd, rest)?;
            if report["changed"] == true {
                let mode = app.mode.clone();
                *app = Launcher::new(app.home.clone(), app.demo);
                app.set_mode(&mode)?;
            }
            Ok(report)
        }
        "config.set" | "config.reset" => {
            if app.demo {
                return Err("profile writes disabled in demo".into());
            }
            let spec = match (cmd.as_str(), rest) {
                ("config.set", [key, value]) if key == "hotkey" => value.as_str(),
                ("config.reset", [key]) if key == "hotkey" => "default",
                _ => return Err("expected hotkey setting".into()),
            };
            let read = |app: &mut Launcher| dispatch(app, &["config.get".into(), "hotkey".into()]);
            let previous = read(app)?;
            crate::settings::cli(&["hotkey".into(), spec.into()], &app.home)?;
            let value = read(app)?;
            Ok(json!({"key":"hotkey","previous":previous,"value":value,"changed":previous!=value}))
        }
        "import" => {
            if app.demo {
                return Err("profile writes disabled in demo".into());
            }
            let report = crate::migration::import(rest, &app.home.join("config"))?;
            if report["dry_run"] == false && report["imported"] != 0 {
                let mode = app.mode.clone();
                *app = Launcher::new(app.home.clone(), false);
                app.set_mode(&mode)?;
            }
            Ok(report)
        }
        "config.list" | "config.get" => {
            let settings = if app.demo {
                json!({"hotkey":"Ctrl+Alt+Space","pins":[],"aliases":{},"hidden":[]})
            } else {
                let result = crate::settings::cli(&[], &app.home)?;
                serde_json::from_str(&result).map_err(|_| "invalid settings")?
            };
            if cmd == "config.list" {
                Ok(settings)
            } else {
                settings
                    .get(rest.first().ok_or("expected key")?)
                    .cloned()
                    .ok_or("unknown key".into())
            }
        }
        _ if collection(cmd) => {
            let response =
                crate::productivity::control(&app.home.join("config"), app.demo, cmd, rest)?;
            if !cmd.ends_with(".list") {
                let mode = app.mode.clone();
                *app = Launcher::new(app.home.clone(), false);
                app.set_mode(&mode)?;
            }
            Ok(response)
        }
        "search" => {
            let (text, limit) = query(rest, 10);
            Ok(Value::Array(results::search(app, &text, limit)))
        }
        "mode" => {
            if rest.first().is_some_and(|m| m == "clipboard") {
                return Err("private view requires desktop".into());
            }
            app.set_mode(rest.first().ok_or("expected a view")?)?;
            Ok(json!({"mode":app.mode}))
        }
        "pin" | "unpin" => {
            let row = app
                .search(&rest.join(" "), 1)
                .pop()
                .ok_or("no matching result")?;
            app.pin(&row.key, cmd == "pin")?;
            Ok(json!(row.key))
        }
        _ => Err("unknown command".into()),
    }
}
pub fn wrap(r: Result<Value, String>) -> Value {
    match r {
        Ok(data) => json!({"ok":true,"data":data}),
        Err(e) => json!({"ok":false,"error":e}),
    }
}
fn tool_specs() -> &'static Value {
    static TOOLS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TOOLS.get_or_init(|| serde_json::from_str(include_str!("mcp.json")).expect("valid MCP schema"))
}
fn accepts(spec: &Value, value: &Value) -> bool {
    if let Some(choices) = spec["oneOf"].as_array() {
        return choices.iter().any(|c| accepts(c, value));
    }
    if let Some(choices) = spec["enum"].as_array() {
        return choices.contains(value);
    }
    match spec["type"].as_str() {
        Some("string") => value.is_string(),
        Some("boolean") => value.is_boolean(),
        Some("array") => value
            .as_array()
            .is_some_and(|a| a.iter().all(|v| accepts(&spec["items"], v))),
        Some("integer") if spec.get("maximum").is_some() => {
            value.as_u64().is_some_and(|n| u32::try_from(n).is_ok())
        }
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("object") => value.as_object().is_some_and(|a| {
            a.iter().all(|(k, v)| accepts(&spec["properties"][k], v))
                && spec["required"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .all(|k| k.as_str().is_some_and(|k| a.contains_key(k)))
        }),
        _ => false,
    }
}
fn dispatch_rpc(
    execute: &mut impl FnMut(&[String]) -> Result<Value, String>,
    msg: Value,
) -> Option<Value> {
    let id = msg.get("id")?;
    let error = |code: i32, message: &str| {
        Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
    };
    if msg["jsonrpc"] != "2.0" {
        return error(-32600, "Invalid Request");
    }
    let result = match msg["method"].as_str()? {
        "initialize" => {
            json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"silex","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tool_specs().clone(),
        "tools/call" => {
            let empty = json!({});
            let a = msg["params"].get("arguments").unwrap_or(&empty);
            let Some(spec) = tool_specs()["tools"]
                .as_array()?
                .iter()
                .find(|t| t["name"] == msg["params"]["name"])
            else {
                return error(-32602, "Unknown tool");
            };
            if !accepts(&spec["inputSchema"], a) {
                return error(-32602, "Invalid tool arguments");
            }
            let args = match msg["params"]["name"].as_str() {
                Some("switchblade_search") => {
                    let Some(q) = a["query"].as_str() else {
                        return error(-32602, "Expected query");
                    };
                    let limit = match a.get("limit") {
                        None => 10,
                        Some(v) => match v.as_u64() {
                            Some(n) if n <= u32::MAX as u64 => n,
                            _ => return error(-32602, "Invalid limit"),
                        },
                    };
                    vec![
                        "search".into(),
                        q.into(),
                        "--limit".into(),
                        limit.to_string(),
                    ]
                }
                Some(
                    name @ ("switchblade_snippets_add"
                    | "switchblade_snippets_remove"
                    | "switchblade_quicklinks_add"
                    | "switchblade_quicklinks_remove"),
                ) => {
                    let Some(fields) = a.as_object() else {
                        return error(-32602, "Expected object");
                    };
                    let keyword = a["keyword"].as_str().unwrap_or_default();
                    let op = name.trim_start_matches("switchblade_").replace('_', ".");
                    let mut values = vec![op, keyword.into()];
                    let mut allowed = vec!["keyword"];
                    if name.ends_with("_add") {
                        let link = name.contains("quicklinks");
                        let field = if link { "url" } else { "content" };
                        let Some(body) = a[field].as_str() else {
                            return error(-32602, "Expected text");
                        };
                        allowed.extend(["name", field]);
                        if link {
                            values.push(body.into());
                            for key in ["name", "symbol", "app", "orig_keyword"] {
                                allowed.push(key);
                                if let Some(value) = a[key].as_str() {
                                    values.push(format!("--{}", key.replace('_', "-")));
                                    values.push(value.into());
                                }
                            }
                        } else {
                            let Some(title) = a["name"].as_str() else {
                                return error(-32602, "Expected name");
                            };
                            values.extend([title.into(), body.into()]);
                        }
                    }
                    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
                        return error(-32602, "Unsupported field");
                    }
                    values
                }
                Some("switchblade_import") => {
                    let path = a["path"].as_str()?;
                    let preview = a["dry_run"].as_bool().unwrap_or(false);
                    if !std::path::Path::new(path).is_absolute()
                        || a.as_object()?
                            .keys()
                            .any(|k| !matches!(k.as_str(), "path" | "dry_run" | "format"))
                    {
                        return error(
                            -32602,
                            "Expected an absolute path, dry_run and optional format",
                        );
                    }
                    let mut args = vec!["import".into(), path.into()];
                    if let Some(fmt) = a.get("format") {
                        let Some(fmt) = fmt.as_str() else {
                            return error(-32602, "Expected format name");
                        };
                        args.extend(["--format".into(), fmt.into()]);
                    }
                    args.push(if preview { "--dry-run" } else { "--apply" }.into());
                    args
                }
                Some("switchblade_config_set")
                    if a["key"] == "hotkey" && a.as_object()?.len() == 2 =>
                {
                    let Some(spec) = a["value"].as_str() else {
                        return error(-32602, "Expected hotkey string");
                    };
                    vec!["config.set".into(), "hotkey".into(), spec.into()]
                }
                Some("switchblade_config_set") => vec![
                    "config.set-json".into(),
                    a["key"].as_str()?.into(),
                    a["value"].to_string(),
                ],
                Some("switchblade_config_reset") => {
                    match (a["key"].as_str(), a["all"].as_bool().unwrap_or(false)) {
                        (Some(k), false) if k != "--all" => vec!["config.reset".into(), k.into()],
                        (None, true) => vec!["config.reset".into(), "--all".into()],
                        _ => return error(-32602, "Expected key or all"),
                    }
                }
                Some("switchblade_inspect") => match a.get("mode") {
                    None => vec!["inspect".into()],
                    Some(Value::String(mode)) => vec!["inspect".into(), mode.clone()],
                    _ => return error(-32602, "Expected mode"),
                },
                Some("switchblade_active_tab") => vec!["active_tab".into()],
                Some("switchblade_quicklinks_save_active_tab") => {
                    if ["keyword", "name"]
                        .iter()
                        .any(|&k| a.get(k).is_some_and(|v| !v.is_string()))
                    {
                        return error(-32602, "Expected strings");
                    }
                    vec![
                        "quicklinks.save_tab".into(),
                        a["keyword"].as_str().unwrap_or_default().into(),
                        a["name"].as_str().unwrap_or_default().into(),
                    ]
                }
                Some("switchblade_logs_tail") => {
                    if a.get("limit").is_some_and(|v| !v.is_u64())
                        || a.get("clear").is_some_and(|v| !v.is_boolean())
                    {
                        return error(-32602, "Invalid log options");
                    }
                    vec![
                        "logs.tail".into(),
                        a["limit"].as_u64().unwrap_or(50).to_string(),
                        a["clear"].as_bool().unwrap_or(false).to_string(),
                    ]
                }
                Some("switchblade_screenshot") => match a["path"].as_str() {
                    Some(path) => vec!["screenshot".into(), path.into()],
                    _ => return error(-32602, "Expected path"),
                },
                Some(name @ ("switchblade_show" | "switchblade_hide" | "switchblade_quit")) => {
                    vec![name.trim_start_matches("switchblade_").into()]
                }
                Some(name @ ("switchblade_run" | "switchblade_toast")) => {
                    let op = name.trim_start_matches("switchblade_");
                    let Some(text) = a[if op == "run" { "command" } else { "message" }].as_str()
                    else {
                        return error(-32602, "Expected text");
                    };
                    vec![
                        op.into(),
                        text.into(),
                        a["reveal"].as_bool().unwrap_or(false).to_string(),
                    ]
                }
                Some("switchblade_config_list") => vec!["config.list".into()],
                Some("switchblade_snippets_list") => vec!["snippets.list".into()],
                Some("switchblade_quicklinks_list") => vec!["quicklinks.list".into()],
                Some("switchblade_config_get") => match a["key"].as_str() {
                    Some(key) => vec!["config.get".into(), key.into()],
                    None => return error(-32602, "Expected key"),
                },
                Some("switchblade_switch_mode") => match a["mode"].as_str() {
                    Some(mode) => vec![
                        "mode".into(),
                        mode.into(),
                        a["reveal"].as_bool().unwrap_or(false).to_string(),
                    ],
                    None => return error(-32602, "Expected mode"),
                },
                Some("switchblade_status") => vec!["status".into()],
                _ => return error(-32602, "Unknown tool"),
            };
            let data = wrap(execute(&args));
            json!({"content":[{"type":"text","text":data.to_string()}],"isError":data["ok"]!=true})
        }
        _ => return error(-32601, "Method not found"),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn mcp(app: &mut Launcher, session: &mut crate::automation::Session) -> std::io::Result<()> {
    stdio(|args| session.execute(app, args))
}
pub fn stdio(mut execute: impl FnMut(&[String]) -> Result<Value, String>) -> std::io::Result<()> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    while let Some(frame) = protocol::read_frame(&mut input, 16 * 1024 * 1024)? {
        let mut quit = false;
        let reply = match frame {
            Ok(msg) => rpc(
                &mut |args| {
                    let result = execute(args);
                    quit = result.is_ok() && args[0] == "quit";
                    result
                },
                msg,
            ),
            Err(error) => Some(error),
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?
        }
        if quit {
            break;
        }
    }
    Ok(())
}
fn read_line(input: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    let n = input.take(1048577).read_line(&mut line)?;
    if n > 1048576 {
        return Err(std::io::Error::other("message too large"));
    }
    Ok((n != 0).then_some(line))
}
#[cfg(any(unix, windows))]
pub mod socket;
