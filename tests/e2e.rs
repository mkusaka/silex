use serde_json::Value;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("silex-test-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_silex"));
        c.env("SILEX_HOME", &self.0).args(args);
        c
    }
    fn run(&self, args: &[&str], input: &str) -> String {
        let mut child = self
            .cmd(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn quick_answers_and_demo_isolation() {
    let h = Home::new("demo");
    for (q, title, copy) in [
        ("20% off 150", "120", "120"),
        ("72 F to C", "22.2222 °C", "22.2222"),
        ("3pm pst in est", "6:00 PM EST", "6:00 PM EST"),
        ("oklch(55% 0.186 23)", "#C7313A", "#C7313A"),
    ] {
        let r: Value = serde_json::from_str(&h.run(&["--demo", "ctl", "search", q], "")).unwrap();
        assert_eq!(r["data"][0]["title"], title);
        assert_eq!(r["data"][0]["copy_text"], copy);
    }
    assert_eq!(std::fs::read_dir(&h.0).unwrap().count(), 0);
}
#[test]
fn mcp_keeps_framing_after_errors() {
    let h = Home::new("mcp");
    let lines=h.run(&["--demo","mcp"],r#"{
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_search","arguments":{"query":"Slack","limit":1}}}
"#);
    let replies: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32700);
    let result: Value =
        serde_json::from_str(replies[1]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(result["data"][0]["key"], "app:Slack.app");
}
#[test]
fn clipboard_roundtrip() {
    let h = Home::new("clip");
    h.run(&["clipboard", "add", "Notes"], "One");
    h.run(&["clipboard", "add", "Notes"], "Two");
    assert_eq!(
        h.run(&["clipboard", "deck", "lines", "1", "0"], "").trim(),
        "One\nTwo"
    );
    h.run(&["clipboard", "clear"], "");
    assert!(h.run(&["clipboard", "list"], "").trim().is_empty());
}
#[test]
fn query_arguments_are_encoded() {
    let h = Home::new("links");
    let out = h.run(&["--demo", "ctl", "search", "gh rust & 日本"], "");
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        r["data"][0]["url"],
        "https://github.com/search?q=rust%20%26%20%E6%97%A5%E6%9C%AC"
    );
}
#[cfg(unix)]
#[test]
#[ignore = "requires Unix socket support, run in CI"]
fn daemon_lifecycle() {
    let h = Home::new("sock");
    let sock = h.0.join("ctl");
    let p = sock.to_str().unwrap();
    let mut child = h
        .cmd(&["--demo", "--headless-daemon", "--socket", p])
        .env("XDG_RUNTIME_DIR", &h.0)
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if sock.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30))
    }
    assert!(
        h.run(&["ctl", "--socket", p, "mode", "emoji"], "")
            .contains("emoji")
    );
    assert!(
        h.run(&["ctl", "--socket", p, "search", "rocket"], "")
            .contains("Rocket")
    );
    let status = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_status","arguments":{}}}
"#;
    for transport in [
        &["mcp", "--socket", p][..],
        &["ctl", "mcp", "--socket", p],
        &["--socket", p, "mcp"],
    ] {
        let response = h.run(transport, status);
        assert!(
            response.contains("emoji"),
            "MCP did not reach the existing daemon"
        );
    }
    for (cmd, expected) in [("on", true), ("toggle", false), ("1", true), ("off", false)] {
        let data: Value =
            serde_json::from_str(&h.run(&["ctl", "--socket", p, "pin", cmd], "")).unwrap();
        assert_eq!(data["data"]["pinned"], expected);
    }
    for (flag, visible) in [("--show", true), ("--toggle", false), ("--toggle", true)] {
        let data: Value = serde_json::from_str(&h.run(&["--socket", p, flag], "")).unwrap();
        assert_eq!(data["data"]["visible"], visible);
    }
    #[cfg(all(feature = "capture", target_os = "linux"))]
    {
        let path = h.0.join("demo.png");
        let args = ["ctl", "--socket", p, "screenshot", path.to_str().unwrap()];
        let reply: Value = serde_json::from_str(&h.run(&args, "")).unwrap();
        assert_eq!(reply["data"]["width"], 1500);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&bytes[16..20], &1500_u32.to_be_bytes());
        assert_eq!(&bytes[20..24], &920_u32.to_be_bytes());
        assert!(!h.cmd(&args).output().unwrap().status.success());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        let set = r#"{"op":"dev.set","mode":"root","query":"[1,2,3]","dev_inspect":true,"dev_inspect_selected":1}"#;
        let state: Value = serde_json::from_str(&h.run(&["ctl", "--socket", p, set], "")).unwrap();
        assert_eq!(state["data"]["query"], "[1,2,3]");
        let mut previous = Vec::new();
        for (i, open) in [true, false].into_iter().enumerate() {
            let update = serde_json::json!({"op":"dev.set","dev_inspect":open}).to_string();
            h.run(&["ctl", "--socket", p, &update], "");
            let target = h.0.join(format!("inspector-{i}.png"));
            let command = serde_json::json!({"op":"screenshot","path":target}).to_string();
            h.run(&["ctl", "--socket", p, &command], "");
            let frame = std::fs::read(target).unwrap();
            assert!(frame.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(frame != previous && frame != bytes);
            previous = frame;
        }
    }
    // Exercise both URL transports in the same session. A link must reveal
    // the panel, return a receipt only, and leave prior state intact on error.
    h.run(&["ctl", "--socket", p, "hide"], "");
    for (url, expected) in [
        ("switchblade://search?q=2+2", "root"),
        ("switchblade://command/emoji", "emoji"),
        ("SILEX://mode/emoji/?q=private%20draft", "emoji"),
        ("silex://mode/settings?tab=hotkeys", "settings"),
    ] {
        let raw = serde_json::json!({"op":"open_url","url":url}).to_string();
        for args in [&["open_url", url][..], &[raw.as_str()][..]] {
            let mut call = vec!["ctl", "--socket", p];
            call.extend_from_slice(args);
            let response = h.run(&call, "");
            let data: Value = serde_json::from_str(&response).unwrap();
            assert_eq!(
                data["data"],
                serde_json::json!({
                    "outcome":"opened", "mode":expected, "visible":true
                })
            );
            assert!(!response.contains("private"));
        }
    }
    let rejected = h
        .cmd(&["ctl", "--socket", p, "open_url", "silex://search?q=%FF"])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    let state: Value = serde_json::from_str(&h.run(&["ctl", "--socket", p, "status"], "")).unwrap();
    assert_eq!(state["data"]["mode"], "settings");
    assert_eq!(state["data"]["visible"], true);
    let quit: Value =
        serde_json::from_str(&h.run(&["ctl", "--socket", p, r#"{"op":"quit"}"#], "")).unwrap();
    assert_eq!(quit["data"]["quitting"], true);
    assert!(child.wait().unwrap().success());
    assert!(!sock.exists());
}
#[test]
fn saved_productivity_entries_survive_relaunch() {
    let h = Home::new("productivity");
    h.run(
        &[
            "snippets",
            "set",
            ";salute",
            "Friendly salutation",
            "Hello there",
        ],
        "",
    );
    h.run(
        &[
            "quicklinks",
            "set",
            "xdocs",
            "Project documentation",
            "https://example.org/?q={query}",
        ],
        "",
    );
    for (query, copy) in [
        (";salute", "Hello there"),
        ("xdocs a&b", "https://example.org/?q=a%26b"),
    ] {
        let r: Value = serde_json::from_str(&h.run(&["ctl", "search", query], "")).unwrap();
        assert_eq!(r["data"][0]["copy_text"], copy);
    }
}

#[test]
fn collection_tools_refresh_the_current_session() {
    use serde_json::json;
    let home = Home::new("mcp-edits");
    for (name, add) in [
        (
            "quicklinks",
            json!({"keyword":"qdemo","url":"https://example.test","name":"Sample entry"}),
        ),
        (
            "snippets",
            json!({"keyword":"qdemo","name":"Sample entry","content":"hello"}),
        ),
    ] {
        let mut stream = String::new();
        for (id, (op, args)) in [
            ("add", add),
            ("list", json!({})),
            ("remove", json!({"keyword":"qdemo"})),
            ("list", json!({})),
        ]
        .into_iter()
        .enumerate()
        {
            stream+=&json!({"jsonrpc":"2.0","method":"tools/call","id":id,"params":{"name":format!("switchblade_{name}_{op}"),"arguments":args}}).to_string();
            stream.push('\n');
        }
        let preview = home.run(&["--demo", "mcp"], &stream);
        assert!(preview.contains("profile writes disabled"));
        let results = home.run(&["mcp"], &stream);
        let rows = results
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter().all(|r| r["result"]["isError"] == false),
            "{results}"
        );
        assert!(rows[1].to_string().contains("Sample entry"));
        assert!(!rows[3].to_string().contains("Sample entry"));
    }
}

#[test]
fn typed_config_crosses_mcp_and_cli_and_controls_retention() {
    use serde_json::json;
    let home = Home::new("typed-registry");
    let request = |id, key: &str, value: Value| {
        format!(
            "{}\n",
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"switchblade_config_set","arguments":{"key":key,"value":value}}})
        )
    };
    let stream = request(1, "clipboard.ignored_apps", json!(["DemoWriter"]))
        + &request(2, "window_gaps", json!(18))
        + &request(3, "window_gaps", json!(65))
        + &request(4, "search.files", json!(false));
    let run = home.run(&["mcp"], &stream);
    let replies = run
        .lines()
        .map(|line| {
            serde_json::from_str::<Value>(line).unwrap()["result"]["isError"]
                .as_bool()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(replies, [false, false, true, false]);
    let read = |k: &str| {
        serde_json::from_str::<Value>(&home.run(&["ctl", "config", "get", k, "--json"], ""))
            .unwrap()["data"]["value"]
            .clone()
    };
    assert_eq!(read("window_gaps"), 18);
    assert_eq!(read("search.files"), false);
    let mut child = home
        .cmd(&["clipboard", "add", "DemoWriter"])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"synthetic row")
        .unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(home.run(&["clipboard", "list"], "").trim().is_empty());
    home.run(&["ctl", "config", "reset", "--all"], "");
    assert_eq!(read("window_gaps"), 0);
    assert_eq!(read("search.files"), true);
    home.run(&["clipboard", "add", "DemoWriter"], "synthetic row");
    assert!(
        home.run(&["clipboard", "list"], "")
            .contains("synthetic row")
    );
}

#[test]
fn desktop_aliases_and_invalid_modes() {
    let home = Home::new("modes");
    for (flag, alias, mode) in [
        ("--mode", " Preferences ", "settings"),
        ("--headless-mode", "CAL", "schedule"),
        ("--mode", "thesaurus", "dictionary"),
        ("--headless-mode", "sysmon", "monitor"),
        ("--mode", "menu-items", "menus"),
    ] {
        let output = home.run(&["--demo", flag, alias, "ctl", "status"], "");
        let result: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(result["data"]["mode"], mode);
    }
    for args in [
        &["--demo", "--mode", "unsupported-view", "ctl", "status"][..],
        &["--demo", "--headless-mode", " ", "ctl", "status"],
        &["--demo", "ctl", "mode", "clip"],
    ] {
        assert!(!home.cmd(args).output().unwrap().status.success());
    }
    assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0);
}

#[test]
fn socket_privacy_is_a_server_choice_and_demo_never_reads_saved_clips() {
    use silex::{Launcher, automation::Session, clipboard};
    let h = Home::new("private-control");
    let mut app = Launcher::new(h.0.clone(), true);
    let sample = "synthetic clipboard row";
    clipboard::add_copy(&h.0.join("share"), sample.into(), "Fixture".into(), false).unwrap();
    let mut session = Session {
        socket_policy: Some(false),
        ..Default::default()
    };
    let inspect = ["inspect".into(), "clipboard".into()];
    let status = ["status".into()];
    app.seed_benchmark_files(["fixture-a.txt".into(), "fixture-b.txt".into()]);
    let demo = session.execute(&mut app, &status).unwrap();
    assert_eq!(demo["channel"], "stable");
    assert_eq!(demo["files"], 2);
    assert_eq!(
        demo["clipboard_count"],
        clipboard::demo::samples(0).items.len()
    );
    assert!(!demo.to_string().contains(sample));
    assert!(
        !session
            .execute(&mut app, &inspect)
            .unwrap()
            .to_string()
            .contains(sample)
    );
    app.demo = false;
    assert!(session.execute(&mut app, &status).unwrap()["clipboard_count"].is_null());
    assert!(session.execute(&mut app, &inspect).is_err());
    assert!(
        session
            .execute(&mut app, &["snippets.list".into()])
            .is_err()
    );
    assert!(
        session
            .execute(&mut app, &["--allow-private".into()])
            .is_err()
    );
    assert!(session.execute(&mut app, &inspect).is_err());
    session.socket_policy = Some(true);
    let live = session.execute(&mut app, &status).unwrap();
    assert_eq!(live["clipboard_count"], 1);
    assert!(!live.to_string().contains(sample));
    assert_eq!(
        session.execute(&mut app, &inspect).unwrap()["rows"][0]["title"],
        sample
    );
    app.options.insert("clipboard.enabled".into(), false.into());
    assert_eq!(
        session.execute(&mut app, &status).unwrap()["clipboard_count"],
        0
    );
    assert_eq!(
        session.execute(&mut app, &inspect).unwrap()["rows"],
        serde_json::json!([])
    );
    assert!(!session.log.iter().any(|line| line.contains(sample)));
}

#[test]
fn explicit_background_links_resolve_only_known_demo_actions() {
    let h = Home::new("background-link");
    for (id, expected) in [
        ("window_left_half", "window_left-half"),
        ("audio_vol_up", "volume-up"),
        ("media_prev", "previous-track"),
        ("confetti", "confetti"),
        ("reload_apps", "reload-apps"),
        ("dark_mode", "dark-mode"),
    ] {
        let out = h.run(
            &["--demo", "run-link", &format!("switchblade://command/{id}")],
            "",
        );
        assert_eq!(out.trim(), format!("command:{expected}"));
    }
    for target in [
        "command/quit-all-apps",
        "command/restart",
        "command/emoji",
        "command/media_prev?q=1",
        "mode/windows",
    ] {
        assert!(
            !h.cmd(&["--demo", "run-link", &format!("silex://{target}")])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[path = "../src/plugin/test_guest.rs"]
mod selection_fixture;

#[test]
fn only_explicit_granted_selection_reaches_a_guest_launch() {
    let home = Home::new("selection");
    let dir = home.0.join("fixture");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("plugin.wasm"), selection_fixture::GUEST_WASM).unwrap();
    let manifest = dir.join("switchblade.toml");
    let contents = r#"schema=2
abi=1
slug="selection-fixture"
version="1"
wasm="plugin.wasm"
[capabilities]
notify=true
selection=false
[[commands]]
name="show"
mode="no-view"
"#;
    let path = dir.to_str().unwrap();
    let args = ["plugin", "run", "--selection-stdin", path, "show"];
    std::fs::write(&manifest, contents).unwrap();
    let denied = home.cmd(&args).output().unwrap();
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("selection permission"));
    std::fs::write(
        &manifest,
        contents.replace("selection=false", "selection=true"),
    )
    .unwrap();
    let fixture = "selected 文本";
    let output = home.run(&args, fixture);
    assert!(!output.contains(fixture));
    let _: Value = serde_json::from_str(&output).unwrap();
    let rejected = home
        .cmd(&["ctl", "plugin", "run", "--selection-stdin", path, "show"])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
}
