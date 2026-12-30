//! AF_UNIX only. A listener owns its endpoint and its launcher session.
mod wire;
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

struct Endpoint {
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
    let (_endpoint, listener) = Endpoint::bind(path)?;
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
        if stream.set_read_timeout(timeout).is_err() || stream.set_write_timeout(timeout).is_err() {
            continue;
        }
        let Ok(Some(line)) = read_line(&mut BufReader::new(&stream)) else {
            continue;
        };
        if !line.ends_with('\n') {
            continue;
        }
        let args = wire::decode(&line);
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
    drop(listener);
    Ok(())
}

pub fn request(path: &Path, args: &[String]) -> io::Result<Value> {
    let path = platform::path(path, false)?;
    platform::identity(&path)?;
    // Accept the upstream raw-object CLI form, but never permit embedded
    // newlines to create additional protocol frames.
    let body = if let [raw] = args
        && raw.trim_start().starts_with('{')
    {
        let object: Value = serde_json::from_str(raw)?;
        serde_json::to_vec(&object)?
    } else {
        serde_json::to_vec(args)?
    };
    if body.len() >= 1_048_576 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "request too large",
        ));
    }
    let mut stream = UnixStream::connect(&path)?;
    let timeout = Some(Duration::from_secs(4));
    stream.set_read_timeout(if args.first().is_some_and(|cmd| cmd == "screenshot") {
        Some(Duration::from_secs(30))
    } else {
        timeout
    })?;
    stream.set_write_timeout(timeout)?;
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
