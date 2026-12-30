//! MCP framing and request semantics. Raw control sockets keep their own
//! size limit, argument validation and one-request lifetime.
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::HashMap,
    io::{self, BufRead, Read},
};

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn label(name: &str) -> &str {
    if name.len() <= 128
        && !name.starts_with('/')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
    {
        name
    } else {
        "<invalid>"
    }
}

pub fn rpc(
    execute: &mut impl FnMut(&[String]) -> Result<Value, String>,
    mut msg: Value,
) -> Option<Value> {
    let id = match msg.get("id")? {
        id @ (Value::Number(_) | Value::String(_)) => id.clone(),
        _ => Value::Null,
    };
    msg["id"] = id.clone();
    if msg.get("jsonrpc").is_none() || msg["method"] == "ping" {
        msg["jsonrpc"] = json!("2.0");
    }
    let method = msg["method"].as_str().unwrap_or_default();
    if method != "tools/call" {
        if matches!(method, "tools/list" | "initialize" | "ping") {
            return super::dispatch_rpc(execute, msg);
        }
        return Some(error(
            &id,
            -32601,
            &format!("Method not found: {}", label(method)),
        ));
    }
    let name = msg["params"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let invalid = || {
        error(
            &id,
            -32602,
            &format!("Invalid arguments for {}", label(&name)),
        )
    };
    let Some(tool) = super::tool_specs()["tools"]
        .as_array()?
        .iter()
        .find(|t| t["name"] == name)
    else {
        return Some(error(
            &id,
            -32602,
            &format!("Unknown tool: {}", label(&name)),
        ));
    };
    let args = &mut msg["params"]["arguments"];
    if args.is_null() {
        *args = json!({});
    }
    if let Some(fields) = args.as_object_mut() {
        let properties = &tool["inputSchema"]["properties"];
        // Null only omits a recognized optional argument. Keep unknown
        // keys so strict schema validation still rejects them.
        fields.retain(|key, value| !value.is_null() || properties.get(key.as_str()).is_none());
    }
    if matches!(
        name.as_str(),
        "switchblade_config_reset" | "switchblade_config_set" | "switchblade_config_get"
    ) {
        let blank = args["key"].as_str().is_some_and(|s| s.trim().is_empty());
        if blank && name == "switchblade_config_reset" && args["all"] == true {
            args.as_object_mut()?.remove("key");
        } else if blank
            || (args["value"].is_number()
                && !args["value"]
                    .as_u64()
                    .is_some_and(|n| u32::try_from(n).is_ok()))
        {
            return Some(invalid());
        }
    }
    let response = super::dispatch_rpc(execute, msg)?;
    if response["error"]["code"] == -32602 {
        Some(invalid())
    } else {
        Some(response)
    }
}

// The input has already passed the JSON parser. Count the decimal places
// directly, so a value just above an integer cannot round into an edit.
fn exact_u32(token: &str) -> Option<u32> {
    let (base, exponent) = token.split_once(['e', 'E']).unwrap_or((token, "0"));
    let unsigned = base.trim_start_matches('-');
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = [whole, fraction].concat();
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Some(0);
    }
    if base.starts_with('-') {
        return None;
    }
    let core = significant.trim_end_matches('0');
    let zeros = significant.len() - core.len();
    let shift = exponent
        .parse::<i64>()
        .ok()?
        .checked_sub(fraction.len() as i64)?
        .checked_add(zeros as i64)?;
    if !(0..=9).contains(&shift) || core.len() > 10 {
        return None;
    }
    core.parse::<u32>()
        .ok()?
        .checked_mul(10u32.pow(shift as u32))
}

fn raw_field<'a>(mut raw: &'a [u8], path: &[&str]) -> Option<&'a str> {
    for &key in path {
        let object: HashMap<String, &'a RawValue> = serde_json::from_slice(raw).ok()?;
        let &token = object.get(key)?;
        raw = token.get().as_bytes();
    }
    std::str::from_utf8(raw).ok()
}

fn numeric_field(name: &str) -> Option<&'static str> {
    match name {
        "switchblade_search" | "switchblade_logs_tail" => Some("limit"),
        "switchblade_config_set" => Some("value"),
        _ => None,
    }
}

// serde_json cannot store e.g. 1e309 in Value. RawValue still distinguishes
// this valid JSON number from a syntax error, without executing anything.
fn overflow_reply(frame: &[u8]) -> Option<Result<Value, Value>> {
    let method: String = serde_json::from_str(raw_field(frame, &["method"])?).ok()?;
    if method != "tools/call" {
        return None;
    }
    let name: String = serde_json::from_str(raw_field(frame, &["params", "name"])?).ok()?;
    let field = numeric_field(&name)?;
    let token = raw_field(frame, &["params", "arguments", field])?;
    if !token.parse::<f64>().ok()?.is_infinite() {
        return None;
    }
    let Some(id) = raw_field(frame, &["id"]) else {
        return Some(Ok(Value::Null));
    };
    let id = match serde_json::from_str(id).ok()? {
        id @ (Value::String(_) | Value::Number(_)) => id,
        _ => Value::Null,
    };
    Some(Err(error(
        &id,
        -32602,
        &format!("Invalid arguments for {name}"),
    )))
}

fn normalize_numbers(raw: &[u8], msg: &mut Value) {
    let Some(field) = msg["params"]["name"].as_str().and_then(numeric_field) else {
        return;
    };
    if msg["params"]["arguments"][field].is_f64()
        && let Some(n) = raw_field(raw, &["params", "arguments", field]).and_then(exact_u32)
    {
        msg["params"]["arguments"][field] = json!(n);
    }
}

pub(super) fn read_frame(
    input: &mut impl BufRead,
    limit: usize,
) -> io::Result<Option<Result<Value, Value>>> {
    let mut frame = Vec::new();
    loop {
        frame.clear();
        if input
            .by_ref()
            .take(limit as u64 + 2)
            .read_until(b'\n', &mut frame)?
            == 0
        {
            return Ok(None);
        }
        if frame.last() == Some(&b'\n') {
            frame.pop();
        } else if frame.len() == limit + 2 {
            input.skip_until(b'\n')?;
        }
        if frame.last() == Some(&b'\r') {
            frame.pop();
        }
        if frame.len() > limit {
            return Ok(Some(Err(error(
                &Value::Null,
                -32600,
                "Request exceeds 16 MiB limit",
            ))));
        }
        if frame.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(mut msg) = serde_json::from_slice(&frame) else {
            return Ok(Some(overflow_reply(&frame).unwrap_or_else(|| {
                Err(error(&Value::Null, -32700, "Parse error"))
            })));
        };
        normalize_numbers(&frame, &mut msg);
        return Ok(Some(Ok(msg)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_recovers_at_the_next_frame_without_consuming_the_next_request() {
        let mut input = &b"\r\n   \ntrue\r\n123456789\n\xff\nnull\n0"[..];
        let mut next = || read_frame(&mut input, 4).unwrap();
        assert_eq!(next().unwrap().unwrap(), true);
        assert_eq!(next().unwrap().unwrap_err()["error"]["code"], -32600);
        assert_eq!(next().unwrap().unwrap_err()["error"]["code"], -32700);
        assert_eq!(next().unwrap().unwrap(), Value::Null);
        assert_eq!(next().unwrap().unwrap(), 0);
        assert!(next().is_none());
    }

    #[test]
    fn oversized_numeric_arguments_are_valid_json_but_invalid_tool_calls() {
        let mut frame = &br#"{"id":"limit","method":"tools/call","params":{"name":"switchblade_search","arguments":{"query":"sample","limit":1e309}}}"#[..];
        let reply = read_frame(&mut frame, 1024).unwrap().unwrap().unwrap_err();
        assert_eq!(reply["id"], "limit");
        assert_eq!(reply["error"]["code"], -32602);
    }

    #[test]
    fn only_exact_json_integers_reach_the_control_handler() {
        for (raw, expected) in [
            ("1e2", Some(100)),
            ("-0.00", Some(0)),
            ("42949672950e-1", Some(u32::MAX)),
            ("1.00000000000000001", None),
            ("-0.001", None),
            ("-1", None),
            ("4294967296", None),
            ("1e-20", None),
        ] {
            let frame = r#"{"id":7,"method":"tools/call","params":{"name":"switchblade_search","arguments":{"query":"synthetic","limit":N}}}"#.replace(":N", &format!(":{raw}"));
            let msg = read_frame(&mut frame.as_bytes(), 1024)
                .unwrap()
                .unwrap()
                .unwrap();
            let mut received = None;
            let reply = rpc(
                &mut |args| {
                    received = Some(args[3].parse::<u32>().unwrap());
                    Ok(Value::Null)
                },
                msg,
            )
            .unwrap();
            assert_eq!(received, expected);
            assert_eq!(reply.get("error").is_some(), expected.is_none());
        }
    }
}
