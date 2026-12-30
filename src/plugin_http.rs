//! Guest HTTP is queued without I/O. An approval applies to a single request.
use super::*;
use crate::services::{Cancel, checked};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Queue {
    pub domains: Vec<String>,
    pub review: bool,
    pub pending: BTreeMap<u64, Pending>,
    serial: u64,
}

pub(super) struct Pending {
    pub url: String,
    pub stream: bool,
    timeout_ms: u32,
}

impl Pending {
    fn timeout(&self) -> String {
        format!("{}.{:03}", self.timeout_ms / 1000, self.timeout_ms % 1000)
    }
}

fn declared(host: &str, pattern: &str) -> bool {
    if host.split('.').any(|label| {
        label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return false;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        suffix.contains('.') && host.split_once('.').is_some_and(|(_, rest)| rest == suffix)
    } else {
        pattern == host
    }
}

fn request(payload: &[u8], domains: &[String]) -> Wasm<Pending> {
    if payload.len() > 4096 {
        return Err(invalid());
    }
    let mut d = Decoder::new(payload);
    let mut target = None;
    let mut stream = false;
    let mut timeout_ms = 10_000;
    let mut query = Vec::new();
    for _ in 0..pairs(&mut d)? {
        match d.str().map_err(|_| invalid())? {
            "u" => target = Some(d.str().map_err(|_| invalid())?),
            "m" if d.str().ok() == Some("GET") => (),
            "s" => {
                stream = match d.str().map_err(|_| invalid())? {
                    "memory" => false,
                    "stream" => true,
                    _ => return Err(invalid()),
                }
            }
            "to" => {
                timeout_ms = d.u32().map_err(|_| invalid())?.clamp(1, 10_000);
            }
            "q" => {
                let count = d
                    .array()
                    .ok()
                    .flatten()
                    .filter(|n| *n <= 32)
                    .ok_or_else(invalid)?;
                for _ in 0..count {
                    let mut name = None;
                    let mut value = "";
                    for _ in 0..pairs(&mut d)? {
                        match d.str().map_err(|_| invalid())? {
                            "n" => name = Some(d.str().map_err(|_| invalid())?),
                            "v" => value = d.str().map_err(|_| invalid())?,
                            _ => return Err(invalid()),
                        }
                    }
                    query.push((name.ok_or_else(invalid)?, value));
                }
            }
            _ => return Err(invalid()),
        }
    }
    if d.position() != payload.len() {
        return Err(invalid());
    }
    let raw =
        approved_web_link(target.ok_or_else(invalid)?, &["https".into()]).ok_or_else(invalid)?;
    let mut url = url::Url::parse(&raw).map_err(|_| invalid())?;
    let host = url.domain().ok_or_else(invalid)?;
    if !host.contains('.')
        || host.ends_with(".local")
        || host.ends_with(".localhost")
        || host.ends_with('.')
        || !domains.iter().any(|d| declared(host, d))
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    if url.as_str().len() > 2048 {
        return Err(invalid());
    }
    Ok(Pending {
        url: url.into(),
        stream,
        timeout_ms,
    })
}
impl Queue {
    pub fn enqueue(&mut self, payload: &[u8]) -> Option<u64> {
        if !self.review || self.pending.len() >= 16 {
            return None;
        }
        let pending = request(payload, &self.domains).ok()?;
        self.serial = self.serial.checked_add(1)?;
        self.pending.insert(self.serial, pending);
        Some(self.serial)
    }
}

fn response(mut bytes: Vec<u8>) -> Option<(u16, Vec<u8>)> {
    let start = bytes.len().checked_sub(STATUS_WIDTH)?;
    let status = std::str::from_utf8(&bytes[start..]).ok()?.parse().ok()?;
    bytes.truncate(start);
    (100..600).contains(&status).then_some((status, bytes))
}
// The response body may occupy the entire 4 MiB. The definite-length
// CBOR frame adds at most 64 bytes even with the longest request ID.
pub(super) const MAX_EVENT: usize = PAYLOAD + 64;
const STATUS_WIDTH: usize = 3;

enum Failure {
    Quota,
    Network,
}

fn command(request: &Pending) -> Result<std::process::Command, Failure> {
    use std::net::{IpAddr, ToSocketAddrs};
    let url = &request.url;
    let parsed = url::Url::parse(url).map_err(|_| Failure::Network)?;
    let host = parsed.domain().ok_or(Failure::Network)?;
    let ip = (host, 443)
        .to_socket_addrs()
        .map_err(|_| Failure::Network)?
        .find_map(|addr| match addr.ip() {
            IpAddr::V4(v) if crate::link_preview::public(v) => Some(v),
            _ => None,
        })
        .ok_or(Failure::Network)?;
    let resolve = format!("{host}:443:{ip}");
    let mut cmd = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args([
        "-q",
        "--silent",
        "--globoff",
        "--proto",
        "=https",
        "--noproxy",
        "*",
        "--resolve",
        &resolve,
        "--max-time",
        &request.timeout(),
        "--url",
        url,
    ]);
    Ok(cmd)
}

fn get(request: &Pending, stop: &Cancel) -> Result<(u16, Vec<u8>), Failure> {
    let mut cmd = command(request)?;
    cmd.args(["--write-out", "%{http_code}"]);
    let seconds = u64::from(request.timeout_ms).div_ceil(1000) + 1;
    let bytes =
        checked(&mut cmd, None, PAYLOAD + STATUS_WIDTH, stop, seconds).map_err(|error| {
            if error == crate::services::RESPONSE_TOO_LARGE {
                Failure::Quota
            } else {
                Failure::Network
            }
        })?;
    response(bytes).ok_or(Failure::Network)
}
fn tagged(id: u64, tag: &str) -> Encoder<Vec<u8>> {
    let mut e = Encoder::new(Vec::new());
    e.map(3)
        .unwrap()
        .str("t")
        .unwrap()
        .str(tag)
        .unwrap()
        .str("i")
        .unwrap()
        .u64(id)
        .unwrap();
    e
}

pub(super) fn head(id: u64, status: u16) -> Vec<u8> {
    let mut e = tagged(id, "hhead");
    e.str("s").unwrap().u16(status).unwrap();
    e.into_writer()
}

pub(super) fn chunk(id: u64, bytes: &[u8]) -> Wasm<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > 32768 {
        return Err(invalid());
    }
    let mut e = tagged(id, "chunk");
    e.str("b").unwrap().bytes(bytes).unwrap();
    Ok(e.into_writer())
}

pub(super) fn finished(id: u64, status: u16) -> Vec<u8> {
    let mut e = tagged(id, "hdone");
    e.str("ok")
        .unwrap()
        .map(2)
        .unwrap()
        .str("s")
        .unwrap()
        .u16(status)
        .unwrap()
        .str("st")
        .unwrap()
        .bool(true)
        .unwrap();
    e.into_writer()
}

fn failure(id: u64, kind: &str, detail: &str) -> Vec<u8> {
    let mut e = tagged(id, "hdone");
    e.str("err")
        .unwrap()
        .map(if detail.is_empty() { 1 } else { 2 })
        .unwrap()
        .str("k")
        .unwrap()
        .str(kind)
        .unwrap();
    if !detail.is_empty() {
        e.str("d").unwrap().str(detail).unwrap();
    }
    e.into_writer()
}

pub(super) fn quota(id: u64) -> Vec<u8> {
    failure(id, "quota", "HTTP response exceeded 4 MiB limit")
}

pub(super) fn done(id: u64, result: Option<(u16, &[u8])>, approved: bool) -> Vec<u8> {
    if !approved {
        return failure(id, "denied", "");
    }
    let Some((status, data)) = result else {
        return failure(id, "network", "HTTP request failed");
    };
    if data.len() > PAYLOAD {
        return quota(id);
    }
    let mut e = tagged(id, "hdone");
    e.str("ok")
        .unwrap()
        .map(if data.is_empty() { 1 } else { 2 })
        .unwrap()
        .str("s")
        .unwrap()
        .u16(status)
        .unwrap();
    if !data.is_empty() {
        e.str("b").unwrap().bytes(data).unwrap();
    }
    e.into_writer()
}

impl Session {
    /// Both the displayed URL and request ID must still match when approval arrives.
    pub fn review_get(
        &mut self,
        id: u64,
        url: &str,
        approve: bool,
        stop: &Cancel,
    ) -> Result<Json, String> {
        self.review_get_with_progress(id, url, approve, stop, |_| {})
    }

    pub fn review_get_with_progress(
        &mut self,
        id: u64,
        url: &str,
        approve: bool,
        stop: &Cancel,
        mut progress: impl FnMut(Json),
    ) -> Result<Json, String> {
        let request = self
            .store
            .data()
            .queue
            .pending
            .get(&id)
            .filter(|req| !self.stopped && req.url == url)
            .ok_or("This request is no longer active.")?;
        if !approve {
            return self.send(Event::Http(id, None, false));
        }
        if request.stream {
            let timeout = std::time::Duration::from_millis(u64::from(request.timeout_ms) + 1000);
            let Ok(cmd) = command(request) else {
                return self.send(Event::Http(id, None, true));
            };
            let mut cancelled = None;
            let status = stream::run(cmd, stop, timeout, |frame| {
                let view = match frame {
                    stream::Frame::Head(status) => self.send(Event::HttpHead(id, status)),
                    stream::Frame::Chunk(bytes) => self.send(Event::HttpChunk(id, &bytes)),
                };
                if view.is_err() || !self.store.data().queue.pending.contains_key(&id) {
                    cancelled = Some(view);
                    return false;
                }
                if let Ok(mut view) = view {
                    view["metadata"]["streaming"] = json!(true);
                    progress(view);
                }
                true
            });
            if let Some(view) = cancelled {
                return view;
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Request cancelled.".into());
            }
            return self.send(match status {
                Some(s) => Event::HttpFinished(id, s),
                None => Event::Http(id, None, true),
            });
        }
        match get(request, stop) {
            Ok((status, body)) => self.send(Event::Http(id, Some((status, &body)), true)),
            Err(Failure::Network) => self.send(Event::Http(id, None, true)),
            Err(Failure::Quota) => self.send(Event::HttpQuota(id)),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_events_preserve_the_request_id_and_finish_without_an_extra_body() {
        assert_eq!(head(7, 200), b"\xa3atehheadai\x07as\x18\xc8");
        assert_eq!(chunk(7, b"abc").unwrap(), b"\xa3atechunkai\x07abCabc");
        assert_eq!(
            finished(7, 200),
            b"\xa3atehdoneai\x07bok\xa2as\x18\xc8bst\xf5"
        );
        assert!(chunk(7, &[]).is_err());
        assert!(chunk(7, &vec![0; 32769]).is_err());
    }

    #[test]
    fn review_distinguishes_streams_from_buffered_requests() {
        let mut queue = Queue {
            review: true,
            domains: vec!["example.org".into()],
            ..Queue::default()
        };
        let raw = b"\xa2au\x73https://example.orgasfstream";
        let id = queue.enqueue(raw).unwrap();
        assert!(queue.pending[&id].stream);
        let id = queue.enqueue(b"\xa1au\x73https://example.org").unwrap();
        assert!(!queue.pending[&id].stream);
        assert!(
            queue
                .enqueue(b"\xa2au\x73https://example.orgasdfile")
                .is_none()
        );
    }

    #[test]
    fn body_budget_excludes_framing_and_never_truncates() {
        let mut bytes = vec![42; PAYLOAD];
        let frame = done(u64::MAX, Some((200, &bytes)), true);
        assert!(frame.len() > PAYLOAD && frame.len() <= MAX_EVENT);
        assert!(frame.ends_with(&bytes));
        bytes.push(43);
        assert_eq!(done(7, Some((200, &bytes)), true), quota(7));
        assert_eq!(done(7, Some((200, &bytes)), false), done(7, None, false));
        assert!(done(7, None, true).ends_with(b"HTTP request failed"));
        assert!(quota(7).ends_with(b"HTTP response exceeded 4 MiB limit"));
        assert!(done(7, Some((204, &[])), true).ends_with(&[0xa1, 0x61, b's', 0x18, 204]));
    }

    #[test]
    fn deadlines_are_bound_to_the_reviewed_request() {
        let mut queue = Queue {
            review: true,
            domains: vec!["example.org".into()],
            ..Default::default()
        };
        for (n, expected) in [(0, "0.001"), (1234, "1.234"), (u32::MAX, "10.000")] {
            let mut e = Encoder::new(Vec::new());
            e.map(2)
                .unwrap()
                .str("u")
                .unwrap()
                .str("https://example.org")
                .unwrap()
                .str("to")
                .unwrap()
                .u32(n)
                .unwrap();
            let id = queue.enqueue(&e.into_writer()).unwrap();
            assert_eq!(queue.pending[&id].timeout(), expected);
        }
        assert_eq!(queue.pending[&2].timeout(), "1.234");
    }
    #[test]
    fn wildcard_only_covers_one_label() {
        let patterns = ["*.example.org".into()];
        for (host, ok) in [
            ("news.example.org", true),
            ("example.org", false),
            ("a.b.example.org", false),
            ("news.example.org.invalid", false),
            ("-bad.example.org", false),
            ("bad_.example.org", false),
        ] {
            let mut e = Encoder::new(Vec::new());
            e.map(1)
                .unwrap()
                .str("u")
                .unwrap()
                .str(&format!("https://{host}/"))
                .unwrap();
            assert_eq!(request(&e.into_writer(), &patterns).is_ok(), ok, "{host}");
        }
        assert!(!declared("example.org", "*.org"));
        assert!(!declared("a.example.org", "example.org"));
    }
    #[test]
    fn queued_requests_have_no_ambient_transport() {
        let raw = b"\xa2\x61u\x73https://example.org\x61q\x81\xa2\x61n\x61q\x61v\x63a&b";
        let mut queue = Queue::default();
        assert_eq!(queue.enqueue(raw), None);
        queue.review = true;
        assert_eq!(queue.enqueue(raw), None);
        queue.domains.push("example.org".into());
        assert_eq!(queue.enqueue(raw), Some(1));
        assert_eq!(queue.pending[&1].url, "https://example.org/?q=a%26b");
        assert_eq!(queue.enqueue(b"\xa1\x61u\x72http://example.org"), None);
        assert_eq!(
            queue.enqueue(b"\xa2\x61u\x73https://example.org\x62sk\x61a"),
            None
        );
        assert_eq!(
            queue.enqueue(b"\xa2\x61u\x73https://example.org\x61m\x64POST"),
            None
        );
        assert_eq!(response(b"demo200".to_vec()), Some((200, b"demo".to_vec())));
        assert_eq!(response(b"demo000".to_vec()), None);
    }
}
