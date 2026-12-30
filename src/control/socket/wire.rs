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
    let name = match op {
        "state" => "status".into(),
        "tree" => "inspect".into(),
        "mode" => "switch_mode".into(),
        "logs" => "logs_tail".into(),
        "quicklinks.save_tab" => "quicklinks_save_active_tab".into(),
        "pin" => {
            return Ok(vec![
                "pin".into(),
                value["mode"].as_str().unwrap_or("toggle").into(),
            ]);
        }
        "open_url" | "open-url" | "open" => {
            return Ok(vec![
                "open_url".into(),
                value["url"].as_str().ok_or("missing url")?.into(),
            ]);
        }
        "commands" => return Ok(vec!["commands".into()]),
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
            json!({"op":"--allow-private"}),
            json!({"op":"search","limit":-1,"query":"a"}),
            json!({"op":"quit","extra":true}),
            json!(["search", 0]),
            json!({"op":"mode","mode":true}),
        ] {
            assert!(decode(&value.to_string()).is_err());
        }
    }
}
