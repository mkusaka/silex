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
    let mut timeout_ms = 10_000;
    let mut query = Vec::new();
    for _ in 0..pairs(&mut d)? {
        match d.str().map_err(|_| invalid())? {
            "u" => target = Some(d.str().map_err(|_| invalid())?),
            "m" if d.str().ok() == Some("GET") => (),
            "s" if d.str().ok() == Some("memory") => (),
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
    let start = bytes.len().checked_sub(3)?;
    let status = std::str::from_utf8(&bytes[start..]).ok()?.parse().ok()?;
    bytes.truncate(start);
    (100..600).contains(&status).then_some((status, bytes))
}
fn get(request: &Pending, stop: &Cancel) -> Option<(u16, Vec<u8>)> {
    use std::net::{IpAddr, ToSocketAddrs};
    let url = &request.url;
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.domain()?;
    let ip = (host, 443)
        .to_socket_addrs()
        .ok()?
        .find_map(|addr| match addr.ip() {
            IpAddr::V4(v) if crate::link_preview::public(v) => Some(v),
            _ => None,
        })?;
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
        "--write-out",
        "%{http_code}",
        "--url",
        url,
    ]);
    let seconds = u64::from(request.timeout_ms).div_ceil(1000) + 1;
    response(checked(&mut cmd, None, 1024 * 1024 + 3, stop, seconds).ok()?)
}
pub(super) fn done(id: u64, result: Option<(u16, &[u8])>, approved: bool) -> Vec<u8> {
    let mut e = Encoder::new(Vec::new());
    e.map(3)
        .unwrap()
        .str("t")
        .unwrap()
        .str("hdone")
        .unwrap()
        .str("i")
        .unwrap()
        .u64(id)
        .unwrap();
    if let Some((status, data)) = result {
        e.str("ok")
            .unwrap()
            .map(2)
            .unwrap()
            .str("s")
            .unwrap()
            .u16(status)
            .unwrap()
            .str("b")
            .unwrap()
            .bytes(data)
            .unwrap();
    } else {
        e.str("err")
            .unwrap()
            .map(1)
            .unwrap()
            .str("k")
            .unwrap()
            .str(if approved { "io" } else { "denied" })
            .unwrap();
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
        let request = self
            .store
            .data()
            .queue
            .pending
            .get(&id)
            .filter(|req| !self.stopped && req.url == url)
            .ok_or("This request is no longer active.")?;
        let reply = if approve { get(request, stop) } else { None };
        self.send(Event::Http(
            id,
            reply
                .as_ref()
                .map(|(status, body)| (*status, body.as_slice())),
            approve,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
