//! Windows AF_UNIX regression tests. Only demo profiles and local fixtures.
#![cfg(windows)]
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Demo {
    root: PathBuf,
    child: Option<Child>,
}
impl Demo {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("sx-{:x}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        Self { root, child: None }
    }
    fn path(&self) -> PathBuf {
        self.root.join("ipc").join("ctl")
    }
    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_silex"));
        c.env("SILEX_HOME", &self.root).stdin(Stdio::null());
        c
    }
    fn start(&mut self) {
        let child = self
            .command()
            .args(["--demo", "--headless-daemon", "--socket"])
            .arg(self.path())
            .spawn()
            .unwrap();
        self.child = Some(child);
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            assert!(
                self.child.as_mut().unwrap().try_wait().unwrap().is_none(),
                "daemon exited before binding"
            );
            if self.path().symlink_metadata().is_ok() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for the AF_UNIX endpoint"
            );
            thread::sleep(Duration::from_millis(40));
        }
    }
    fn ctl(&self, args: &[&str]) -> Value {
        let output = self
            .command()
            .args(["ctl", "--socket"])
            .arg(self.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
    fn stop(&mut self) {
        assert_eq!(self.ctl(&["quit"])["data"]["quitting"], true);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait().unwrap() {
                assert!(status.success());
                self.child = None;
                break;
            }
            assert!(Instant::now() < deadline, "daemon failed to exit");
            thread::sleep(Duration::from_millis(40));
        }
        assert!(self.path().symlink_metadata().is_err());
    }
}
impl Drop for Demo {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn windows_daemon_shares_session_and_recovers_from_invalid_requests() {
    let mut demo = Demo::new();
    demo.start();
    for (request, error) in [
        ("{}", "missing operation"),
        (r#"{"op":"quit""#, "invalid json request"),
        (r#"["quit","extra"]"#, "invalid request"),
        (r#"{"op":"fixture.unknown"}"#, "unknown op: fixture.unknown"),
        (
            r#"{"op":"config.reset","all":1}"#,
            "invalid 'all' field: expected boolean",
        ),
        (
            r#"{"op":"config.reset","key":null,"all":true}"#,
            "profile writes disabled in demo",
        ),
    ] {
        let mut raw = uds_windows::UnixStream::connect(demo.path()).unwrap();
        raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        writeln!(raw, "{request}").unwrap();
        let mut line = String::new();
        BufReader::new(raw).read_line(&mut line).unwrap();
        let reply = serde_json::from_str::<Value>(&line).unwrap();
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["error"], error);
    }
    let status = demo.ctl(&[r#"{"op":"state"}"#]);
    for key in ["demo", "headless", "running"] {
        assert_eq!(status["data"][key], true);
    }
    for key in ["apps", "files", "quicklinks", "snippets", "clipboard_count"] {
        assert!(status["data"][key].is_u64());
    }
    assert!(status["data"]["socket"].as_str() == demo.path().to_str());
    let setting = demo.ctl(&[r#"{"op":"config.get","key":" appearance "}"#]);
    assert_eq!(setting["data"]["key"], "appearance");
    assert_eq!(demo.ctl(&["mode", "emoji"])["ok"], true);
    assert_eq!(demo.ctl(&["status"])["data"]["mode"], "emoji");
    assert!(
        demo.ctl(&["search", "rocket"])
            .to_string()
            .contains("Rocket")
    );
    let mut mcp = demo
        .command()
        .arg("--socket")
        .arg(demo.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(mcp.stdin.take().unwrap(),"{}",serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"switchblade_status","arguments":{}}})).unwrap();
    let out = mcp.wait_with_output().unwrap();
    assert!(out.status.success());
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["result"]["isError"], false);
    assert!(
        result["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("emoji")
    );
    demo.stop();
    demo.start();
    assert_eq!(demo.ctl(&["status"])["data"]["mode"], "root");
    demo.stop();
}

#[test]
fn windows_daemon_refuses_existing_files() {
    let demo = Demo::new();
    fs::create_dir(demo.path().parent().unwrap()).unwrap();
    fs::write(demo.path(), "keep").unwrap();
    let out = demo
        .command()
        .args(["--demo", "--headless-daemon", "--socket"])
        .arg(demo.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(fs::read_to_string(demo.path()).unwrap(), "keep");
}
