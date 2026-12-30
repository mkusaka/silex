//! Real curl on a private loopback listener. No credentials or public providers.
use serde_json::{Value, json};
use silex::services::{Cancel, Provider};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{atomic::Ordering, mpsc},
    thread,
    time::{Duration, Instant},
};

struct Server(TcpListener);
impl Server {
    fn start() -> Self {
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        socket.set_nonblocking(true).unwrap();
        Self(socket)
    }
    fn provider(&self) -> Provider {
        Provider {
            endpoint: format!("http://{}", self.0.local_addr().unwrap()),
            model: "local/mock#brief".into(),
            opencode: true,
        }
    }
    fn request(&self, method: &str, path: &str) -> (TcpStream, Value) {
        let at = Instant::now();
        let stream = loop {
            match self.0.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        at.elapsed() < Duration::from_secs(10),
                        "Missing {method} {path}"
                    );
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("Fixture error {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        assert_eq!(status.split_ascii_whitespace().next(), Some(method));
        let target = status.split_ascii_whitespace().nth(1).unwrap();
        if path == "/api/event" {
            assert!(target.starts_with("/api/event?types=session.text.delta"))
        } else {
            assert_eq!(target, path)
        }
        let mut length = 0;
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line.trim().is_empty() {
                break;
            }
            let lower = line.to_ascii_lowercase();
            assert!(!lower.starts_with("authorization:") && !lower.starts_with("cookie:"));
            if let Some(n) = lower.strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
        }
        assert!(length <= 65536);
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).unwrap();
        (
            reader.into_inner(),
            if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            },
        )
    }
    fn reply(&self, method: &str, path: &str, response: Value) -> Value {
        let (mut stream, input) = self.request(method, path);
        send(&mut stream, response);
        input
    }
    fn opencode(&self) -> (TcpStream, String) {
        let (mut events, _) = self.request("GET", "/api/event");
        events.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nConnection: close\r\n\r\n").unwrap();
        let (mut stream, create) = self.request("POST", "/api/session");
        let sid = create["id"].as_str().unwrap();
        assert!(sid.starts_with("ses_switchblade_quick_ai"));
        assert_eq!(
            create["permissions"],
            json!([{"action":"*","resource":"*","effect":"deny"}])
        );
        assert_eq!(
            create["model"],
            json!({"providerID":"local","id":"mock","variant":"brief"})
        );
        assert!(create.get("location").is_none());
        send(&mut stream, json!({"data":{"id":sid}}));
        let body = self.reply("POST", &format!("/api/session/{sid}/prompt"), json!({}));
        assert_eq!(
            body,
            json!({"text":"synthetic","delivery":"steer","resume":true})
        );
        (events, sid.into())
    }
}
fn send(stream: &mut TcpStream, v: Value) {
    let body = v.to_string();
    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap()
}

#[test]
fn opencode_catalog_and_isolated_session() {
    let server = Server::start();
    let provider = server.provider();
    let worker = thread::spawn(move || {
        server.reply(
            "GET",
            "/api/model",
            json!({"data":[
                {"providerID":"local","id":"mock","type":"chat","variants":[{"id":"brief"}]},
                {"providerID":"local","id":"off","enabled":false},
                {"providerID":"local","id":"embedding","type":"embedding"},
                {"providerID":"local","id":"old","status":"deprecated"}
            ]}),
        );
        let (mut events, sid) = server.opencode();
        for evt in [
            json!({"type":"session.text.delta","data":{"sessionID":"ses_unrelated","delta":"ignore"}}),
            json!({"type":"session.text.delta","data":{"sessionID":sid,"delta":"part"}}),
            json!({"type":"session.text.ended","data":{"sessionID":sid,"text":"finished"}}),
            json!({"type":"session.idle","data":{"sessionID":sid}}),
        ] {
            write!(events, "data: {evt}\n\n").unwrap();
        }
        server.reply("DELETE", &format!("/api/session/{sid}"), json!({}));
    });
    let stop = Cancel::default();
    assert_eq!(
        provider.models(&stop).unwrap(),
        ["local/mock", "local/mock#brief"]
    );
    assert_eq!(provider.ask(&[], "synthetic", &stop).unwrap(), "finished");
    worker.join().unwrap();
}
#[test]
fn cancellation_interrupts_only_our_new_session() {
    let server = Server::start();
    let provider = server.provider();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let (_events, sid) = server.opencode();
        tx.send(()).unwrap();
        server.reply(
            "POST",
            &format!("/api/session/{sid}/interrupt?resume=false"),
            json!({}),
        );
        server.reply("DELETE", &format!("/api/session/{sid}"), json!({}));
    });
    let flag = Cancel::default();
    let stop = flag.clone();
    let client = thread::spawn(move || provider.ask(&[], "synthetic", &stop));
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    flag.store(true, Ordering::Relaxed);
    assert!(client.join().unwrap().unwrap_err().contains("cancelled"));
    worker.join().unwrap();
}
#[test]
fn cancel_while_waiting_for_http_response() {
    let server = Server::start();
    let provider = Provider {
        opencode: false,
        ..server.provider()
    };
    let flag = Cancel::default();
    let stop = flag.clone();
    let client = thread::spawn(move || provider.models(&stop));
    let (mut held, _) = server.request("GET", "/models");
    let start = Instant::now();
    flag.store(true, Ordering::Relaxed);
    assert!(client.join().unwrap().unwrap_err().contains("cancelled"));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(matches!(held.read(&mut [0]), Ok(0) | Err(_)));
}

#[test]
fn control_model_round_trip_and_rejected_values() {
    let home = std::env::temp_dir().join(format!("silex-model-{}", getrandom::u64().unwrap()));
    let mut app = silex::Launcher::new(home.clone(), true);
    let set = |app: &mut silex::Launcher, value: &str| {
        silex::services::ai_model(app, &["set".into(), value.into()])
    };
    assert!(set(&mut app, "test/model").is_err());
    app.demo = false;
    assert!(
        silex::services::ai_model(&mut app, &[]).unwrap()["is_default"]
            .as_bool()
            .unwrap()
    );
    let id = "sample/provider/model#variant";
    assert_eq!(set(&mut app, id).unwrap()["configured"], id);
    for invalid in [
        "",
        "bad",
        "-vendor/model",
        "vendor//model",
        "vendor/model#a/b",
        "vendor/model/#tag",
        "vendor/model#",
    ] {
        assert!(set(&mut app, invalid).is_err());
        assert_eq!(
            silex::services::ai_model(&mut app, &[]).unwrap()["file_pack_model"],
            id
        );
    }
    assert_eq!(
        silex::services::ai_model(&mut app, &["reset".into()]).unwrap()["builtin_model"],
        "server default"
    );
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn desktop_keeps_only_the_latest_local_session_until_released() {
    let server = Server::start();
    let provider = server.provider();
    let (tx, rx) = mpsc::channel();
    let (ack, ready) = mpsc::channel();
    let worker = thread::spawn(move || {
        let (mut events, sid) = server.opencode();
        for evt in [
            json!({"type":"session.text.ended","data":{"sessionID":sid,"text":"finished"}}),
            json!({"type":"session.idle","data":{"sessionID":sid}}),
        ] {
            write!(events, "data: {evt}\n\n").unwrap();
        }
        rx.recv_timeout(Duration::from_secs(8)).unwrap();
        assert!(server.0.accept().is_err());
        ack.send(()).unwrap();
        server.reply("DELETE", &format!("/api/session/{sid}"), json!({}));
    });
    let (text, session) = provider
        .ask_desktop(&[], "synthetic", &Cancel::default())
        .unwrap();
    assert_eq!(text, "finished");
    let mut session = session.unwrap();
    let stop = Cancel::default();
    stop.store(true, Ordering::Relaxed);
    assert!(session.open(&stop).is_err());
    tx.send(()).unwrap();
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(session);
    worker.join().unwrap();
}
