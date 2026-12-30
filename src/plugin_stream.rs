//! Bounded delivery from a curl stdout pipe to a guest worker.
//! Backpressure keeps slow guests from building an unbounded queue.
use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq)]
pub(super) enum Frame {
    Head(u16),
    Chunk(Vec<u8>),
}

fn read(mut pipe: impl BufRead, mut deliver: impl FnMut(Frame) -> bool) -> io::Result<u16> {
    let mut budget = 65536;
    let mut line = Vec::new();
    // Curl emits the final status after any interim informational responses.
    let status = loop {
        let mut code = None;
        loop {
            line.clear();
            let n = pipe.by_ref().take(budget).read_until(b'\n', &mut line)?;
            if !line.ends_with(b"\n") {
                return Err(io::ErrorKind::InvalidData.into());
            }
            budget -= n as u64;
            if line == b"\r\n" || line == b"\n" {
                break;
            }
            if code.is_none() {
                let text = std::str::from_utf8(&line).map_err(|_| io::ErrorKind::InvalidData)?;
                code = text
                    .strip_prefix("HTTP/")
                    .and_then(|s| s.split_ascii_whitespace().nth(1))
                    .filter(|s| s.len() == 3)
                    .and_then(|s| s.parse::<u16>().ok())
                    .filter(|n| (100..600).contains(n) && *n != 101);
                if code.is_none() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
        }
        let code = code.ok_or(io::ErrorKind::InvalidData)?;
        if code >= 200 {
            break code;
        }
    };
    if !deliver(Frame::Head(status)) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut buffer = [0; 32768];
    loop {
        match pipe.read(&mut buffer)? {
            0 => return Ok(status),
            n if deliver(Frame::Chunk(buffer[..n].to_owned())) => (),
            _ => return Err(io::ErrorKind::Interrupted.into()),
        }
    }
}

pub(super) fn run(
    mut cmd: Command,
    stop: &AtomicBool,
    timeout: Duration,
    mut deliver: impl FnMut(Frame) -> bool,
) -> Option<u16> {
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let mut child = cmd
        .args(["--include", "--no-buffer"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let pipe = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = std::thread::Builder::new()
        .spawn(move || read(BufReader::new(pipe), |frame| tx.send(frame).is_ok()));
    let start = Instant::now();
    let completed = loop {
        if stop.load(Ordering::Relaxed) || start.elapsed() >= timeout {
            break false;
        }
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(frame) => {
                if stop.load(Ordering::Relaxed) || !deliver(frame) {
                    break false;
                }
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => break true,
        }
    };
    drop(rx);
    if !completed {
        let _ = child.kill();
    }
    let success = child.wait().is_ok_and(|exit| exit.success());
    let status = reader.ok()?.join().ok()?.ok()?;
    (completed && success && !stop.load(Ordering::Relaxed)).then_some(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn child_pipe_finishes_and_guest_can_stop_after_headers() {
        fn fixture() -> Command {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "printf 'HTTP/2 200\r\n\r\nfixture'"]);
            cmd
        }
        let stop = AtomicBool::new(false);
        let mut frames = Vec::new();
        let deadline = Duration::from_secs(10);
        assert_eq!(
            run(fixture(), &stop, deadline, |f| {
                frames.push(f);
                true
            }),
            Some(200)
        );
        assert_eq!(
            frames,
            [Frame::Head(200), Frame::Chunk(b"fixture".to_vec())]
        );
        frames.clear();
        assert_eq!(
            run(fixture(), &stop, deadline, |f| {
                frames.push(f);
                false
            }),
            None
        );
        assert_eq!(frames, [Frame::Head(200)]);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(
            run(fixture(), &stop, deadline, |_| panic!("cancelled")),
            None
        );
    }

    #[test]
    fn informational_headers_and_binary_chunks() {
        let mut raw =
            b"HTTP/1.1 103 Early Hints\r\nLink: example\r\n\r\nHTTP/2 206\r\nX-Demo: test\r\n\r\n"
                .to_vec();
        let body = (0..70000).map(|n| n as u8).collect::<Vec<_>>();
        raw.extend(&body);
        let mut frames = Vec::new();
        assert_eq!(
            read(raw.as_slice(), |f| {
                frames.push(f);
                true
            })
            .unwrap(),
            206
        );
        assert_eq!(frames.remove(0), Frame::Head(206));
        let mut received = Vec::new();
        for frame in frames {
            let Frame::Chunk(bytes) = frame else {
                panic!("second head")
            };
            assert!(bytes.len() <= 32768);
            received.extend(bytes);
        }
        assert_eq!(received, body);
    }
    #[test]
    fn malformed_headers_and_cancellation_stop_delivery() {
        for data in [
            b"missing\n\n".as_slice(),
            b"HTTP/2 101\n\n",
            b"HTTP/2 200\n",
            &[b'x'; 65537],
        ] {
            assert!(read(data, |_| panic!("invalid response reached guest")).is_err());
        }
        let mut count = 0;
        assert!(
            read(&b"HTTP/2 200\n\nbody"[..], |_| {
                count += 1;
                false
            })
            .is_err()
        );
        assert_eq!(count, 1);
    }
}
