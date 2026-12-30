//! Normalize the two AF_UNIX encodings before dispatching either to the same session.
use serde_json::{Value, json};

// Object requests use the reference registry. Validate before translating
// into CLI arguments so that a key cannot select a CLI-only alias or flag.
fn normalize_config(op: &str, value: &mut Value) -> Result<(), String> {
    use crate::settings::registry::requested_spec;
    match op {
        "config.get" | "config.set" => {
            let key = value["key"].as_str().unwrap_or_default().trim();
            requested_spec(key)?;
            if op == "config.set" && value["value"].is_null() {
                return Err("value is required".into());
            }
            value["key"] = json!(key);
        }
        "config.reset" => {
            let all = match &value["all"] {
                Value::Null => false,
                Value::Bool(all) => *all,
                _ => return Err("invalid 'all' field: expected boolean".into()),
            };
            let key = match &value["key"] {
                Value::Null => "",
                Value::String(key) => key.trim(),
                _ => return Err("invalid 'key' field: expected string".into()),
            };
            match (all, key.is_empty()) {
                (true, false) => return Err("specify either 'key' or 'all: true', not both".into()),
                (false, true) => return Err("specify a config 'key' or pass 'all: true'".into()),
                (true, true) => {
                    value.as_object_mut().unwrap().remove("key");
                }
                (false, false) => {
                    requested_spec(key)?;
                    value["key"] = json!(key);
                    value.as_object_mut().unwrap().remove("all");
                }
            }
        }
        _ => {}
    }
    Ok(())
}

// A reference client sends an empty mode even when --mode was omitted.
// Remove it before the session checks whether the current view is private.
fn session_defaults(mut args: Vec<String>) -> Vec<String> {
    match args.as_mut_slice() {
        [cmd, mode] if cmd == "inspect" || cmd == "tree" => {
            if mode.trim().is_empty() {
                args.truncate(1);
            } else if mode.trim().len() != mode.len() {
                *mode = mode.trim().to_owned();
            }
        }
        [cmd, limit, ..] if cmd == "logs.tail" && limit == "0" => {
            *limit = "50".into();
        }
        _ => {}
    }
    args
}

pub(super) fn decode(line: &str) -> Result<Vec<String>, String> {
    let mut value: Value = serde_json::from_str(line).map_err(|_| "invalid request")?;
    if value.is_array() {
        return serde_json::from_value(value)
            .map(session_defaults)
            .map_err(|_| "invalid arguments".into());
    }
    let op = value
        .as_object_mut()
        .and_then(|obj| obj.remove("op"))
        .ok_or("missing operation")?;
    let op = op.as_str().ok_or("invalid operation")?;
    normalize_config(op, &mut value)?;
    let fields = value.as_object().ok_or("expected object")?;
    let only = |field: &str| fields.keys().all(|key| key == field);
    let name = match op {
        "ai_model" | "ai-model" => {
            let action = match fields.get("action") {
                None => "get",
                Some(value) => value.as_str().ok_or("invalid model action")?,
            };
            let mut args = vec!["ai-model".to_owned(), action.to_owned()];
            match action {
                "get" | "reset" if only("action") => {}
                "set" if fields.len() == 2 => {
                    let model = value["model"].as_str().ok_or("expected model")?;
                    args.push(model.trim().to_owned());
                }
                _ => return Err("invalid model arguments".into()),
            }
            // This operation has no MCP tool. Use the same CLI validation,
            // then keep the session's normal demo and persistence checks.
            super::super::ai_cli::parse(&args[1..])?;
            return Ok(args);
        }
        "reload-shaders" | "reload_shaders" if only("dir") => {
            let mut args = vec!["reload-shaders".to_string()];
            if let Some(path) = value.get("dir") {
                let path = path.as_str().ok_or("invalid directory")?;
                if !path.is_empty() {
                    args.extend(["--dir".into(), path.into()]);
                }
            }
            return Ok(args);
        }
        "dev.set" => return Ok(vec!["dev.set".into(), value.to_string()]),
        "state" => "status".into(),
        "tree" => "inspect".into(),
        "mode" => "switch_mode".into(),
        "logs" => "logs_tail".into(),
        "quicklinks.save_tab" => "quicklinks_save_active_tab".into(),
        "pin" if only("mode") && value.get("mode").is_none_or(Value::is_string) => {
            return Ok(vec![
                "pin".into(),
                value["mode"].as_str().unwrap_or("toggle").into(),
            ]);
        }
        "open_url" | "open-url" | "open" if only("url") => {
            return Ok(vec![
                "open_url".into(),
                value["url"].as_str().ok_or("missing url")?.into(),
            ]);
        }
        "commands" if fields.is_empty() => return Ok(vec!["commands".into()]),
        "run" if value.get("command").is_none() => {
            value["command"] = value
                .as_object_mut()
                .and_then(|obj| obj.remove("query"))
                .ok_or("missing command")?;
            "run".into()
        }
        "logs.tail" | "quicklinks.list" | "quicklinks.add" | "quicklinks.remove"
        | "snippets.list" | "snippets.add" | "snippets.remove" | "config.list" | "config.get"
        | "config.set" | "config.reset" => op.replace('.', "_"),
        "status" | "inspect" | "show" | "hide" | "quit" | "screenshot" | "search" | "run"
        | "toast" | "active_tab" | "import" => op.into(),
        "reload" => return Err("reload requires the resident dev host".into()),
        _ if op.len() <= 64
            && op
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) =>
        {
            return Err(format!("unknown op: {op}"));
        }
        _ => return Err("unsupported operation".into()),
    };
    let mut decoded = None;
    // Use the same schema and argument mapping as stdio. The adapter has no side effects.
    super::super::dispatch_rpc(
        &mut |args| {
            decoded = Some(args.to_vec());
            Ok(Value::Null)
        },
        json!({"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":format!("switchblade_{name}"),"arguments":value}}),
    );
    decoded
        .map(session_defaults)
        .ok_or_else(|| "invalid control arguments".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_transports_preserve_arguments() {
        for (object, expected) in [
            (
                json!({"op":"search","query":"a b","limit":12}),
                vec!["search", "a b", "--limit", "12"],
            ),
            (
                json!({"op":"mode","mode":"emoji","reveal":true}),
                vec!["mode", "emoji", "true"],
            ),
            (
                json!({"op":"config.get","key":"appearance"}),
                vec!["config.get", "appearance"],
            ),
            (
                json!({"op":"logs.tail","clear":true}),
                vec!["logs.tail", "50", "true"],
            ),
            (json!({"op":"ai_model"}), vec!["ai-model", "get"]),
            (
                json!({"op":"ai-model","action":"get"}),
                vec!["ai-model", "get"],
            ),
            (
                json!({"op":"ai_model","action":"reset"}),
                vec!["ai-model", "reset"],
            ),
            (
                json!({"op":"ai-model","action":"set","model":" demo/test#fast "}),
                vec!["ai-model", "set", "demo/test#fast"],
            ),
            (json!({"op":"pin","mode":"off"}), vec!["pin", "off"]),
            (json!({"op":"quit"}), vec!["quit"]),
            (json!({"op":"state"}), vec!["status"]),
            (json!({"op":"inspect","mode":""}), vec!["inspect"]),
            (json!({"op":"tree","mode":"  "}), vec!["inspect"]),
            (
                json!({"op":"tree","mode":"emoji"}),
                vec!["inspect", "emoji"],
            ),
            (json!({"op":"logs"}), vec!["logs.tail", "50", "false"]),
            (
                json!({"op":"logs.tail","limit":0,"clear":true}),
                vec!["logs.tail", "50", "true"],
            ),
            (
                json!({"op":"config.set","key":"search.files","value":false}),
                vec!["config.set-json", "search.files", "false"],
            ),
            (
                json!({"op":"config.set","key":"search.fallbacks","value":["g","ai"]}),
                vec!["config.set-json", "search.fallbacks", r#"["g","ai"]"#],
            ),
            (
                json!({"op":"config.reset","key":" accent ","all":null}),
                vec!["config.reset", "accent"],
            ),
            (
                json!({"op":"config.reset","key":null,"all":true}),
                vec!["config.reset", "--all"],
            ),
        ] {
            assert_eq!(decode(&object.to_string()).unwrap(), expected);
            assert_eq!(decode(&json!(expected).to_string()).unwrap(), expected);
        }
    }
    #[test]
    fn socket_defaults_retain_private_view_checks_and_log_history() {
        let mut session = crate::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        let mut app = crate::Launcher::new(Default::default(), true);
        app.demo = false;
        app.mode = "clipboard".into();
        for line in [r#"{"op":"inspect","mode":""}"#, r#"["inspect","  "]"#] {
            let args = decode(line).unwrap();
            let error = session.execute(&mut app, &args).unwrap_err();
            assert!(error.starts_with("privacy_gate"));
        }
        for line in [r#"{"op":"logs","limit":0}"#, r#"["logs.tail","0","false"]"#] {
            let args = decode(line).unwrap();
            let logs = session.execute(&mut app, &args).unwrap();
            assert_eq!(logs["lines"].as_array().unwrap().len(), 2);
        }
    }
    #[test]
    fn navigate_without_echoing_the_query_or_leaking_search_rows() {
        let mut session = crate::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        let mut app = crate::Launcher::new(Default::default(), true);
        for op in ["open", "open_url", "open-url"] {
            let line = json!({"op":op, "url":"silex://mode/calc-history?q=c++"}).to_string();
            let args = decode(&line).unwrap();
            let (receipt, query) = session.execute_with_navigation(&mut app, &args).unwrap();
            assert_eq!(
                receipt,
                json!({"outcome":"opened","mode":"calc-history","visible":true})
            );
            assert_eq!(query.as_deref(), Some("c++"));
            assert!(session.visible);
            assert_eq!(app.mode, "history");
        }
        assert!(session.log.iter().all(|line| !line.contains("c++")));
        let link = decode(r#"["open_url","silex://mode/settings?tab=APPEARANCE"]"#).unwrap();
        session.execute(&mut app, &link).unwrap();
        assert_eq!(app.options["_settings_tab"], "appearance");
        session.visible = false;
        for raw in [
            r#"["open_url"]"#,
            r#"["open-url","silex://search","silex://mode/emoji"]"#,
            r#"["open","silex://command/restart"]"#,
            r#"{"op":"open","url":"silex://mode/clipboard"}"#,
            r#"{"op":"open_url","url":"silex://search?q=%ff"}"#,
        ] {
            assert!(session.execute(&mut app, &decode(raw).unwrap()).is_err());
            assert!(!session.visible);
            assert_eq!(app.mode, "settings");
            assert_eq!(app.options["_settings_tab"], "appearance");
        }
        session
            .execute(&mut app, &["open_url".into(), "silex://search".into()])
            .unwrap();
        assert!(!app.options.contains_key("_settings_tab"));
    }

    #[test]
    fn device_links_open_filtered_lists_only_and_forget_stale_overlays() {
        let mut session = crate::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        let mut app = crate::Launcher::new(Default::default(), true);
        app.options.insert("_overlay".into(), "camera".into());
        for (alias, mode, filter) in [
            ("bt", "bluetooth", "bt:connect:abcdef"),
            ("volume", "audio", "mute"),
        ] {
            let line = json!({"op":"open_url","url":format!("silex://mode/{alias}?q={filter}")})
                .to_string();
            let args = decode(&line).unwrap();
            let (receipt, query) = session.execute_with_navigation(&mut app, &args).unwrap();
            assert_eq!(app.mode, "root");
            assert_eq!(
                receipt,
                json!({"outcome":"opened","mode":mode,"visible":true})
            );
            assert_eq!(query.as_deref(), Some(filter));
            assert!(!app.options.contains_key("_overlay"));
            assert_eq!(app.options["_device_navigation"], mode);
        }
        for (alias, mode) in [("mirror", "camera"), ("speedtest", "speedtest")] {
            let line = json!({"op":"open_url","url":format!("silex://mode/{alias}")}).to_string();
            let (receipt, query) = session
                .execute_with_navigation(&mut app, &decode(&line).unwrap())
                .unwrap();
            assert_eq!(
                receipt,
                json!({"outcome":"opened","mode":mode,"visible":true})
            );
            assert_eq!(app.mode, "root");
            assert_eq!(query.as_deref(), Some(""));
            assert_eq!(app.options["_device_navigation"], mode);
            assert!(!app.options.contains_key("_speed_demo"));
            assert!(!app.options.contains_key("_overlay"));
        }
        session
            .execute(&mut app, &["open_url".into(), "silex://mode/emoji".into()])
            .unwrap();
        assert!(!app.options.contains_key("_device_navigation"));
    }

    #[test]
    fn reject_non_protocol_input() {
        for value in [
            json!("show"),
            json!({"op":"pin","mode":true}),
            json!({"op":"ai_model","action":"set"}),
            json!({"op":"ai_model","action":"set","model":false}),
            json!({"op":"ai_model","action":"set","model":"  "}),
            json!({"op":"ai_model","action":"set","model":"demo//test"}),
            json!({"op":"ai_model","action":"set","model":"demo/test","extra":1}),
            json!({"op":"ai-model","action":"reset","model":""}),
            json!({"op":"ai-model","action":"get","model":"demo/test"}),
            json!({"op":"ai-model","model":"demo/test"}),
            json!({"op":"ai-model","action":null}),
            json!({"op":"ai-model","action":"help"}),
            json!({"op":"commands","allow_private":true}),
            json!({"op":"open_url","url":"invalid","extra":true}),
            json!({"op":"--allow-private"}),
            json!({"op":"search","limit":-1,"query":"a"}),
            json!({"op":"quit","extra":true}),
            json!({"op":"config.reset","key":"--all"}),
            json!({"op":"config.reset","key":"hotkey"}),
            json!({"op":"config.reset","all":"true"}),
            json!({"op":"config.reset","all":true,"key":1}),
            json!({"op":"config.reset","all":true,"key":"accent"}),
            json!({"op":"config.reset","all":true,"extra":true}),
            json!({"op":"config.set","key":"window_gaps","value":null}),
            json!({"op":"config.set","key":"search.fallbacks","value":["g",false]}),
            json!(["search", 0]),
            json!({"op":"mode","mode":true}),
        ] {
            assert!(decode(&value.to_string()).is_err());
        }
    }

    #[test]
    fn ai_model_objects_share_session_policy_and_persist_only_explicit_changes() {
        let home = std::env::temp_dir().join(format!("silex-wire-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&home).unwrap();
        let mut app = crate::Launcher::new(home.clone(), true);
        let mut session = crate::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        let get = decode(r#"{"op":"ai_model"}"#).unwrap();
        let set = decode(r#"{"op":"ai-model","action":"set","model":"demo/provider/test#fast"}"#)
            .unwrap();
        let reset = decode(r#"{"op":"ai_model","action":"reset"}"#).unwrap();
        let initial = session.execute(&mut app, &get).unwrap();
        assert_eq!(initial["is_default"], true);
        assert!(session.execute(&mut app, &set).is_err());
        assert!(session.execute(&mut app, &reset).is_err());
        assert!(!home.join("config").exists());

        // Keep the synthetic catalog while allowing writes to the temporary home.
        app.demo = false;
        let updated = session.execute(&mut app, &set).unwrap();
        assert_eq!(updated["configured"], "demo/provider/test#fast");
        assert_eq!(updated["is_default"], false);
        assert_eq!(updated["builtin_model"], updated["configured"]);
        assert_eq!(updated["file_pack_model"], updated["configured"]);
        let saved = || crate::settings::registry::overrides(&home.join("config")).unwrap();
        assert_eq!(saved()["opencode.ai_model"], updated["configured"]);
        assert_eq!(session.execute(&mut app, &get).unwrap(), updated);
        assert_eq!(session.execute(&mut app, &reset).unwrap(), initial);
        assert!(!saved().contains_key("opencode.ai_model"));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn reference_session_sequence_without_native_socket() {
        let mut session = crate::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        let mut launcher = crate::Launcher::new(Default::default(), true);
        let mut execute = |request: Value| {
            let args = decode(&request.to_string()).unwrap();
            session.execute(&mut launcher, &args).unwrap()
        };
        assert_eq!(execute(json!({"op":"status"}))["running"], true);
        assert_eq!(execute(json!({"op":"show"}))["visible"], true);
        assert_eq!(execute(json!({"op":"pin","mode":"on"}))["pinned"], true);
        assert_eq!(
            execute(json!({"op":"mode","mode":"emoji","reveal":false}))["mode"],
            "emoji"
        );
        let rows = execute(json!({"op":"search","query":"rocket","limit":12}));
        assert!(
            rows.as_array()
                .unwrap()
                .iter()
                .any(|row| row["title"].as_str().is_some_and(|s| s.contains("Rocket")))
        );
        assert_eq!(execute(json!({"op":"hide"}))["visible"], false);
        let state = execute(json!({"op":"status"}));
        assert_eq!(state["pinned"], true);
        assert_eq!(state["visible"], false);
        assert_eq!(execute(json!({"op":"quit"}))["running"], false);
    }
}
