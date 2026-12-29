use crate::Launcher;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
pub fn dispatch(app: &mut Launcher, args: &[String]) -> Result<Value, String> {
    let (cmd, rest) = args.split_first().ok_or("expected a command")?;
    match cmd.as_str() {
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
        "open-url" | "open_url" => {
            let (mode, query) = crate::links::parse(rest.first().ok_or("expected link")?)?;
            if mode == "clipboard" {
                return Err("private view requires desktop".into());
            }
            app.set_mode(&mode)?;
            dispatch(app, &["search".into(), query])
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
            let report: Value =
                serde_json::from_str(&crate::migration::cli(rest, &app.home.join("config"))?)
                    .map_err(|_| "invalid import report")?;
            if report["applied"] == true {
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
        "quicklinks.add" | "snippets.add" | "quicklinks.remove" | "snippets.remove" => {
            if app.demo {
                return Err("profile writes disabled in demo".into());
            }
            let (collection, verb) = cmd.split_once('.').ok_or("invalid operation")?;
            let mut fields = vec![
                collection.into(),
                if verb == "add" { "set" } else { "remove" }.into(),
            ];
            fields.extend_from_slice(rest);
            crate::productivity::cli(&fields, &app.home.join("config"))?;
            let mode = app.mode.clone();
            *app = Launcher::new(app.home.clone(), false);
            app.set_mode(&mode)?;
            Ok(json!({"updated":true}))
        }
        "quicklinks.list" | "snippets.list" => {
            let kind = if cmd.starts_with("quick") {
                "quicklink"
            } else {
                "snippet"
            };
            Ok(Value::Array(
                app.preference_rows()
                    .iter()
                    .filter(|r| r.kind == kind)
                    .map(crate::Row::wire)
                    .collect(),
            ))
        }
        "search" => {
            let (words, limit) = if let [words @ .., flag, n] = rest
                && flag == "--limit"
            {
                (words, n.parse().map_err(|_| "invalid limit")?)
            } else {
                (rest, 10)
            };
            Ok(Value::Array(
                app.search(&words.join(" "), limit)
                    .iter()
                    .map(crate::Row::wire)
                    .collect(),
            ))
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
pub fn rpc(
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
            json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"silex","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":[
            {"name":"switchblade_switch_mode","description":"Change the search view","inputSchema":{"type":"object","properties":{"mode":{"type":"string"},"reveal":{"type":"boolean"}},"required":["mode"],"additionalProperties":false}},
            {"name":"switchblade_config_get","description":"Read a setting","inputSchema":{"type":"object","properties":{"key":{"type":"string"}},"required":["key"],"additionalProperties":false}},
            {"name":"switchblade_config_list","description":"List settings","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_quicklinks_list","description":"List quicklinks","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_snippets_list","description":"List snippets","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_inspect","description":"Inspect current results","inputSchema":{"type":"object","properties":{"mode":{"type":"string"}},"additionalProperties":false}},
            {"name":"switchblade_search","description":"Search the launcher","inputSchema":{"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer","minimum":0}},"required":["query"],"additionalProperties":false}},
            {"name":"switchblade_snippets_add","description":"Add a local snippet by keyword","inputSchema":{"type":"object","properties":{"keyword":{"type":"string"},"name":{"type":"string"},"content":{"type":"string"}},"required":["keyword","name","content"],"additionalProperties":false}},
            {"name":"switchblade_snippets_remove","description":"Remove a local snippet by keyword","inputSchema":{"type":"object","properties":{"keyword":{"type":"string"}},"required":["keyword"],"additionalProperties":false}},
            {"name":"switchblade_quicklinks_add","description":"Add a local quicklink by keyword","inputSchema":{"type":"object","properties":{"keyword":{"type":"string"},"name":{"type":"string"},"url":{"type":"string"}},"required":["keyword","url"],"additionalProperties":false}},
            {"name":"switchblade_quicklinks_remove","description":"Remove a local quicklink by keyword","inputSchema":{"type":"object","properties":{"keyword":{"type":"string"}},"required":["keyword"],"additionalProperties":false}},
            {"name":"switchblade_import","description":"Preview or apply a local collection import","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"dry_run":{"type":"boolean"},"format":{"type":"string"}},"required":["path","dry_run"],"additionalProperties":false}},
            {"name":"switchblade_config_set","description":"Set the global hotkey for next launch","inputSchema":{"type":"object","properties":{"key":{"type":"string","enum":["hotkey"]},"value":{"type":"string"}},"required":["key","value"],"additionalProperties":false}},
            {"name":"switchblade_config_reset","description":"Restore the default hotkey","inputSchema":{"type":"object","properties":{"key":{"type":"string","enum":["hotkey"]}},"required":["key"],"additionalProperties":false}},
            {"name":"switchblade_active_tab","description":"Read the active browser tab","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_quicklinks_save_active_tab","description":"Save the active tab as a Quicklink","inputSchema":{"type":"object","properties":{"keyword":{"type":"string"},"name":{"type":"string"}},"additionalProperties":false}},
            {"name":"switchblade_screenshot","description":"Render a launcher PNG at a new path","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"additionalProperties":false,"required":["path"]}},
            {"name":"switchblade_show","description":"Reveal the launcher","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_hide","description":"Hide the launcher","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_quit","description":"Stop this launcher session","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"switchblade_logs_tail","description":"Read operation names and outcomes from this session","inputSchema":{"type":"object","properties":{"limit":{"type":"integer"},"clear":{"type":"boolean"}},"additionalProperties":false}},
            {"name":"switchblade_toast","description":"Display a short message","inputSchema":{"type":"object","properties":{"message":{"type":"string"},"reveal":{"type":"boolean"}},"additionalProperties":false,"required":["message"]}},
            {"name":"switchblade_run","description":"Open a launcher view or launch an application or Quicklink","inputSchema":{"type":"object","properties":{"command":{"type":"string"},"reveal":{"type":"boolean"}},"additionalProperties":false,"required":["command"]}},
            {"name":"switchblade_status","description":"Read status","inputSchema":{"type":"object","properties":{},"additionalProperties":false}}
        ]}),
        "tools/call" => {
            let a = &msg["params"]["arguments"];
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
                    let Some(keyword) = a["keyword"].as_str() else {
                        return error(-32602, "Expected keyword");
                    };
                    let op = name.trim_start_matches("switchblade_").replace('_', ".");
                    let mut values = vec![op, keyword.into()];
                    let mut allowed = vec!["keyword"];
                    if name.ends_with("_add") {
                        let link = name.contains("quicklinks");
                        let field = if link { "url" } else { "content" };
                        let Some(body) = a[field].as_str() else {
                            return error(-32602, "Expected text");
                        };
                        let title = match a.get("name") {
                            Some(Value::String(s)) => s,
                            None if link => keyword,
                            _ => return error(-32602, "Expected name"),
                        };
                        allowed.extend(["name", field]);
                        values.extend([title.into(), body.into()]);
                    }
                    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
                        return error(-32602, "Unsupported field");
                    }
                    values
                }
                Some("switchblade_import") => {
                    let (Some(path), Some(preview)) = (a["path"].as_str(), a["dry_run"].as_bool())
                    else {
                        return error(-32602, "Expected path and dry_run");
                    };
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
                Some("switchblade_config_reset")
                    if a["key"] == "hotkey" && a.as_object()?.len() == 1 =>
                {
                    vec!["config.reset".into(), "hotkey".into()]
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
    while let Some(line) = read_line(&mut input)? {
        let mut quit = false;
        let reply = match serde_json::from_str(&line) {
            Ok(msg) => rpc(
                &mut |args| {
                    let result = execute(args);
                    quit = result.is_ok() && args[0] == "quit";
                    result
                },
                msg,
            ),
            Err(_) => Some(
                json!({"id":null,"jsonrpc":"2.0","error":{"code":-32700,"message":"Parse error"}}),
            ),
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
#[cfg(unix)]
pub mod socket {
    use super::*;
    use std::{
        io::{self, BufReader},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        path::Path,
        time::Duration,
    };
    pub fn serve(app: &mut Launcher, path: &Path) -> io::Result<()> {
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let mut session = crate::automation::Session::default();
        for conn in listener.incoming() {
            let mut stream = conn?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            stream.set_write_timeout(Some(Duration::from_secs(2)))?;
            let Ok(Some(line)) = read_line(&mut BufReader::new(&stream)) else {
                continue;
            };
            let args = serde_json::from_str::<Vec<String>>(&line);
            let quit = args.as_ref().is_ok_and(|a| a == &["quit"]);
            let reply = if quit {
                wrap(Ok(Value::Null))
            } else {
                wrap(
                    args.map_err(|_| "invalid request".to_string())
                        .and_then(|a| session.execute(app, &a)),
                )
            };
            let _ = writeln!(stream, "{reply}");
            if quit {
                break;
            }
        }
        std::fs::remove_file(path)
    }
    pub fn request(path: &Path, args: &[String]) -> io::Result<Value> {
        let mut stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(Duration::from_secs(4)))?;
        writeln!(stream, "{}", json!(args))?;
        let line = read_line(&mut BufReader::new(stream))?.ok_or(io::ErrorKind::UnexpectedEof)?;
        Ok(serde_json::from_str(&line)?)
    }
}
