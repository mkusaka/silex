//! One explicitly requested OpenCode quick session, isolated from existing sessions.
use super::*;
use std::{
    io::{BufRead, BufReader},
    process::Child,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
};
const EVENTS: &str = "session.text.delta&types=session.text.ended&types=session.execution.succeeded&types=session.execution.failed&types=session.execution.interrupted&types=session.idle&types=permission.asked";
fn model(raw: &str) -> Res<Value> {
    let invalid = "Use provider/model or provider/model#variant.";
    let (provider, rest) = raw.split_once('/').ok_or(invalid)?;
    let (name, variant) = rest
        .split_once('#')
        .map_or((rest, None), |(n, v)| (n, Some(v)));
    if raw.len() > 200
        || raw.starts_with('-')
        || raw.contains("//")
        || raw.contains(['"', '\\'])
        || name.ends_with('/')
        || !model_id(raw)
        || provider.is_empty()
        || provider.contains('#')
        || name.is_empty()
        || variant.is_some_and(|v| v.is_empty() || v.contains(['#', '/']))
    {
        return Err(invalid.into());
    }
    let mut value = json!({"providerID":provider,"id":name});
    if let Some(v) = variant {
        value["variant"] = json!(v)
    }
    Ok(value)
}
pub(super) fn check_model(raw: &str) -> Res<()> {
    if !raw.is_empty() {
        model(raw)?;
    }
    Ok(())
}
pub(super) fn models(base: &str, stop: &Cancel) -> Res<Vec<String>> {
    let reply = http(&format!("{base}/api/model"), None, stop)?;
    let mut ids = std::collections::BTreeSet::new();
    for item in reply["data"]
        .as_array()
        .ok_or("Missing OpenCode model list.")?
    {
        if item["enabled"] == false
            || item["status"] == "deprecated"
            || item["type"].as_str().is_some_and(|s| s != "chat")
        {
            continue;
        }
        let (Some(provider), Some(name)) = (item["providerID"].as_str(), item["id"].as_str())
        else {
            continue;
        };
        let id = format!("{provider}/{name}");
        if model(&id).is_err() {
            continue;
        }
        ids.insert(id.clone());
        for variant in item["variants"].as_array().into_iter().flatten().take(64) {
            if let Some(v) = variant["id"].as_str() {
                let key = format!("{id}#{v}");
                if model(&key).is_ok() {
                    ids.insert(key);
                }
            }
        }
        if ids.len() >= 1024 {
            break;
        }
    }
    Ok(ids.into_iter().take(1024).collect())
}
struct Feed {
    child: Child,
    lines: Receiver<String>,
    started: Instant,
}
impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Feed {
    fn connect(base: &str, stop: &Cancel) -> Res<Self> {
        let url = format!("{base}/api/event?types={EVENTS}");
        let mut child = transport(&url)?
            .args([
                "--no-buffer",
                // Flush headers before the server emits its first event. With
                // --include, some curl builds buffer headers until data arrives.
                "--dump-header",
                "-",
                "--output",
                "-",
                "--header",
                "Accept: text/event-stream",
                "--url",
                &url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start OpenCode event stream.")?;
        let source = child.stdout.take().ok_or("Missing OpenCode stream.")?;
        let (tx, lines) = mpsc::sync_channel(64);
        std::thread::spawn(move || {
            for line in BufReader::new(source.take(MAX_JSON as u64))
                .lines()
                .map_while(Result::ok)
            {
                if line.len() > 262144 || tx.send(line).is_err() {
                    break;
                }
            }
        });
        let feed = Self {
            child,
            lines,
            started: Instant::now(),
        };
        let status = feed.line(stop)?;
        if !status.starts_with("HTTP/") || status.split_whitespace().nth(1) != Some("200") {
            return Err("OpenCode event stream unavailable.".into());
        }
        let mut sse = false;
        loop {
            let line = feed.line(stop)?;
            if line.is_empty() {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && key.eq_ignore_ascii_case("content-type")
            {
                sse = value
                    .trim()
                    .split(';')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("text/event-stream"));
            }
        }
        if !sse {
            return Err("Expected an OpenCode event stream.".into());
        }
        Ok(feed)
    }
    fn line(&self, stop: &Cancel) -> Res<String> {
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(STOP.into());
            }
            if self.started.elapsed() > Duration::from_secs(45) {
                return Err("OpenCode event stream timed out.".into());
            }
            match self.lines.recv_timeout(Duration::from_millis(35)) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("OpenCode stream closed before completion.".into());
                }
            }
        }
    }
    fn answer(&self, sid: &str, stop: &Cancel) -> Res<String> {
        let mut parts = BTreeMap::<u64, String>::new();
        loop {
            let line = self.line(stop)?;
            let Some(text) = line.strip_prefix("data:") else {
                continue;
            };
            let Ok(event) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            let data = &event["data"];
            if data["sessionID"] != sid {
                continue;
            }
            let ordinal = data["ordinal"].as_u64().unwrap_or_default();
            match event["type"].as_str() {
                Some("session.text.delta") => parts
                    .entry(ordinal)
                    .or_default()
                    .push_str(data["delta"].as_str().unwrap_or_default()),
                Some("session.text.ended") => {
                    if let Some(full) = data["text"].as_str().filter(|s| !s.is_empty()) {
                        parts.insert(ordinal, full.into());
                    }
                }
                Some("session.idle" | "session.execution.succeeded") => {
                    let answer = parts.values().map(String::as_str).collect::<String>();
                    if answer.len() > 65536 {
                        return Err("OpenCode answer exceeds 64 KiB.".into());
                    }
                    if !answer.trim().is_empty() {
                        return Ok(answer);
                    }
                }
                Some(
                    "session.execution.failed"
                    | "session.execution.interrupted"
                    | "permission.asked",
                ) => return Err("OpenCode could not finish this restricted request.".into()),
                _ => (),
            }
        }
    }
}
pub(super) fn ask(
    provider: &Provider,
    history: &[(String, String)],
    prompt: &str,
    stop: &Cancel,
    desktop: bool,
) -> Res<(String, Option<QuickSession>)> {
    let base = provider.normalized()?;
    if prompt.trim().is_empty() || prompt.len() > 16384 || prompt.contains('\0') {
        return Err("Enter a message up to 16 KiB.".into());
    }
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    let sid = format!(
        "ses_switchblade_quick_ai{:016x}{:016x}",
        getrandom::u64().map_err(|_| "Missing randomness.")?,
        getrandom::u64().map_err(|_| "Missing randomness.")?
    );
    let mut init = json!({"id":sid,"title":"Silex Chat","permissions":[{"action":"*","resource":"*","effect":"deny"}]});
    if !provider.model.is_empty() {
        init["model"] = model(&provider.model)?
    }
    let mut text = prompt.to_owned();
    let mut used = prompt.len();
    for (question, answer) in history.iter().rev().take(8) {
        used += question.len() + answer.len() + 32;
        if used > 65536 {
            break;
        }
        text = format!("User: {question}\nAssistant: {answer}\n\n{text}")
    }
    let session_url = format!("{base}/api/session/{sid}");
    let feed = Feed::connect(&base, stop)?;
    let reply = request(&format!("{base}/api/session"), Some(init), stop, "POST", 8)?;
    let actual = reply["data"]["id"]
        .as_str()
        .or_else(|| reply["id"].as_str());
    if actual.is_some_and(|value| value != sid) {
        return Err("Unexpected session identifier.".into());
    }
    let result = request(
        &format!("{session_url}/prompt"),
        Some(json!({"text":text,"delivery":"steer","resume":true})),
        stop,
        "POST",
        15,
    )
    .and_then(|_| feed.answer(&sid, stop));
    drop(feed);
    // Only clean up the fresh, randomly named session that this request created.
    let cleanup = Cancel::default();
    if result.is_err() {
        let _ = request(
            &format!("{session_url}/interrupt?resume=false"),
            Some(json!({})),
            &cleanup,
            "POST",
            3,
        );
    }
    if desktop
        && actual == Some(sid.as_str())
        && Url::parse(&base).is_ok_and(|url| loopback(&url))
        && let Ok(answer) = result
    {
        return Ok((answer, Some(QuickSession::new(sid, session_url))));
    }
    let _ = request(&session_url, None, &cleanup, "DELETE", 3);
    result.map(|answer| (answer, None))
}
