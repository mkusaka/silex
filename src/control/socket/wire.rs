//! Normalize the two AF_UNIX encodings before dispatching either to the same session.
use serde_json::{Value, json};

pub(super) fn decode(line: &str) -> Result<Vec<String>, String> {
    let mut value: Value = serde_json::from_str(line).map_err(|_| "invalid request")?;
    if value.is_array() {
        return serde_json::from_value(value).map_err(|_| "invalid arguments".into());
    }
    let op = value
        .as_object_mut()
        .and_then(|obj| obj.remove("op"))
        .ok_or("missing operation")?;
    let op = op.as_str().ok_or("invalid operation")?;
    let fields = value.as_object().ok_or("expected object")?;
    let only = |field: &str| fields.keys().all(|key| key == field);
    let name = match op {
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
        _ => return Err("unsupported operation".into()),
    };
    let mut decoded = None;
    // Use the same schema and argument mapping as stdio. The adapter has no side effects.
    super::super::rpc(
        &mut |args| {
            decoded = Some(args.to_vec());
            Ok(Value::Null)
        },
        json!({"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":format!("switchblade_{name}"),"arguments":value}}),
    );
    decoded.ok_or_else(|| "invalid control arguments".into())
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
            (json!({"op":"pin","mode":"off"}), vec!["pin", "off"]),
            (json!({"op":"quit"}), vec!["quit"]),
        ] {
            assert_eq!(decode(&object.to_string()).unwrap(), expected);
            assert_eq!(decode(&json!(expected).to_string()).unwrap(), expected);
        }
    }
    #[test]
    fn reject_non_protocol_input() {
        for value in [
            json!("show"),
            json!({"op":"pin","mode":true}),
            json!({"op":"commands","allow_private":true}),
            json!({"op":"open_url","url":"invalid","extra":true}),
            json!({"op":"--allow-private"}),
            json!({"op":"search","limit":-1,"query":"a"}),
            json!({"op":"quit","extra":true}),
            json!(["search", 0]),
            json!({"op":"mode","mode":true}),
        ] {
            assert!(decode(&value.to_string()).is_err());
        }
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
