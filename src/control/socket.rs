//! AF_UNIX only. A listener owns its endpoint and its launcher session.
mod wire;

pub(super) fn decode_object(raw: &str) -> Result<Vec<String>, String> {
    wire::decode(raw)
}
use super::{Launcher, Value, read_line, wrap};
#[cfg(unix)]
use std::os::unix::{
    fs::{FileTypeExt, MetadataExt, PermissionsExt},
    net::{UnixListener, UnixStream},
};
use std::{
    fs,
    io::{self, BufReader, Write},
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(unix)]
mod platform {
    use super::*;
    pub(super) fn path(path: &Path, _create: bool) -> io::Result<PathBuf> {
        Ok(path.to_owned())
    }
    pub(super) fn identity(path: &Path) -> io::Result<(u64, u64)> {
        let meta = path.symlink_metadata()?;
        if !meta.file_type().is_socket() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok((meta.dev(), meta.ino()))
    }
}

/// Keep this guard with the launcher so closing the UI unlinks the endpoint
/// even while the transport thread is waiting for a client.
pub struct Endpoint {
    path: PathBuf,
    stamp: (u64, u64),
}
impl Endpoint {
    fn bind(path: &Path) -> io::Result<(Self, UnixListener)> {
        let path = platform::path(path, true)?;
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "control endpoint already exists",
                ));
            }
        }
        let listener = UnixListener::bind(&path)?;
        let stamp = platform::identity(&path)?;
        let endpoint = Self { path, stamp };
        #[cfg(unix)]
        fs::set_permissions(&endpoint.path, fs::Permissions::from_mode(0o600))?;
        Ok((endpoint, listener))
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        if platform::identity(&self.path).is_ok_and(|stamp| stamp == self.stamp) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub fn serve(app: &mut Launcher, path: &Path) -> io::Result<()> {
    serve_session(app, path, crate::automation::Session::default())
}

/// The binary supplies renderer callbacks when built with capture support.
pub fn serve_session(
    app: &mut Launcher,
    path: &Path,
    mut session: crate::automation::Session,
) -> io::Result<()> {
    session.socket_policy.get_or_insert(false);
    let (_endpoint, server) = listen(path)?;
    server.run_session(true, |args| session.execute(app, args))
}

pub struct Server(UnixListener, PathBuf);

pub fn listen(path: &Path) -> io::Result<(Endpoint, Server)> {
    let (owner, listener) = Endpoint::bind(path)?;
    Ok((owner, Server(listener, path.to_owned())))
}

impl Server {
    /// Run a serial connection loop. A quit reply is written before returning.
    pub fn run(self, execute: impl FnMut(&[String]) -> Result<Value, String>) -> io::Result<()> {
        self.run_session(false, execute)
    }

    fn run_session(
        self,
        headless: bool,
        mut execute: impl FnMut(&[String]) -> Result<Value, String>,
    ) -> io::Result<()> {
        let Self(listener, path) = self;
        // Only the connected client sees the endpoint, never the session
        // event log or an unrelated standalone status call.
        let mut dispatch = |args: &[String]| {
            let mut data = execute(args)?;
            if args
                .first()
                .is_some_and(|op| matches!(op.as_str(), "status" | "state"))
                && let Some(fields) = data.as_object_mut()
            {
                fields.insert(
                    "socket".into(),
                    Value::String(path.to_string_lossy().into_owned()),
                );
                fields.insert("headless".into(), Value::Bool(headless));
            }
            Ok(data)
        };
        for conn in listener.incoming() {
            let mut stream = match conn {
                Ok(stream) => stream,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            };
            let timeout = Some(Duration::from_secs(2));
            if stream.set_read_timeout(timeout).is_err()
                || stream.set_write_timeout(timeout).is_err()
            {
                continue;
            }
            let Ok(Some(line)) = read_line(&mut BufReader::new(&stream)) else {
                continue;
            };
            if !line.ends_with('\n') {
                continue;
            }
            let (reply, quit) = respond(&line, &mut dispatch);
            let _ = writeln!(stream, "{reply}");
            if quit {
                break;
            }
        }
        drop(listener);
        Ok(())
    }
}
// A quit acknowledgement must reach the client before the endpoint closes.
// Never dispatch a malformed quit into the session and leave the loop alive.
fn respond(
    line: &str,
    execute: &mut impl FnMut(&[String]) -> Result<Value, String>,
) -> (Value, bool) {
    let result = match wire::decode(line) {
        Ok(args) if args == ["quit"] => {
            return (wrap(Ok(serde_json::json!({"quitting":true}))), true);
        }
        Ok(args) if args.first().is_some_and(|cmd| cmd == "quit") => Err("invalid request".into()),
        Ok(args) => execute(&args),
        Err(error) if error == "invalid request" => Err("invalid json request".into()),
        Err(error) => Err(error),
    };
    (wrap(result), false)
}

fn encode(args: &[String]) -> io::Result<(Vec<u8>, Duration)> {
    // Accept the upstream raw-object CLI form, but never permit embedded
    // newlines to create additional protocol frames.
    let (body, capture) = if let [raw] = args
        && raw.trim_start().starts_with('{')
    {
        let object: Value = serde_json::from_str(raw)?;
        (serde_json::to_vec(&object)?, object["op"] == "screenshot")
    } else {
        (
            serde_json::to_vec(args)?,
            args.first().is_some_and(|arg| arg == "screenshot"),
        )
    };
    if body.len() >= 1_048_576 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "request too large",
        ));
    }
    Ok((body, Duration::from_secs(if capture { 30 } else { 4 })))
}

pub fn request(path: &Path, args: &[String]) -> io::Result<Value> {
    let path = platform::path(path, false)?;
    platform::identity(&path)?;
    let (body, timeout) = encode(args)?;
    let mut stream = UnixStream::connect(&path)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(Duration::from_secs(4)))?;
    stream.write_all(&body)?;
    stream.write_all(b"\n")?;
    let line = read_line(&mut BufReader::new(stream))?
        .filter(|line| line.ends_with('\n'))
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    Ok(serde_json::from_str(&line)?)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn never_replaces_an_ordinary_endpoint() {
        let root =
            std::env::temp_dir().join(format!("silex-existing-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        let path = root.join("control.sock");
        fs::write(&path, "keep").unwrap();
        assert!(Endpoint::bind(&path).is_err());
        assert!(request(&path, &["status".to_string()]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn socket_replies_do_not_dispatch_quit_or_invalid_requests() {
    use serde_json::json;
    let mut unexpected = |_: &[String]| -> Result<Value, String> { panic!("unexpected dispatch") };
    for line in [r#"{"op":"quit"}"#, r#"["quit"]"#] {
        assert_eq!(
            respond(line, &mut unexpected),
            (json!({"ok":true,"data":{"quitting":true}}), true)
        );
    }
    for (line, error) in [
        (r#"["quit","extra"]"#, "invalid request"),
        (r#"{"op":"quit","extra":true}"#, "invalid control arguments"),
        (r#"{"op":"missing.action"}"#, "unknown op: missing.action"),
        (r#"{"op":"not/a/name"}"#, "unsupported operation"),
        (
            r#"{"op":"reload"}"#,
            "reload requires the resident dev host",
        ),
        (r#"{"op":"quit""#, "invalid json request"),
    ] {
        assert_eq!(
            respond(line, &mut unexpected),
            (json!({"ok":false,"error":error}), false)
        );
    }
}

#[test]
fn object_capture_uses_the_same_timeout_and_one_frame() {
    let (line, timeout) =
        encode(&["{\n\"op\":\"screenshot\",\"path\":\"file.png\"}".into()]).unwrap();
    assert!(!line.contains(&b'\n'));
    assert_eq!(
        timeout,
        encode(&["screenshot".into(), "file.png".into()]).unwrap().1
    );
    assert_eq!(timeout.as_secs(), 30);
    assert_eq!(encode(&["status".into()]).unwrap().1.as_secs(), 4);
    assert!(encode(&["x".repeat(1_048_576)]).is_err());
}
