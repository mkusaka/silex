//! Rust guest SDK for Switchblade schema 2 commands.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod view;

const MAX: usize = 4 * 1024 * 1024;
const OK: &[u8] = b"\xa1\x61t\x62ok";
const NONE: &[u8] = b"\xa1\x61t\x64none";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    Transfer,
    Rejected,
    /// A host service reported a typed failure.
    Host(FailureKind),
}
pub type Result<T = ()> = std::result::Result<T, Error>;

#[cfg(target_arch = "wasm32")]
mod abi {
    use super::*;
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn plugin_input_read(ptr: *mut u8, len: u32) -> u32;
        fn plugin_host_call(op: u32, ptr: *const u8, len: u32) -> u32;
        fn plugin_host_reply(ptr: *mut u8, len: u32) -> u32;
        fn plugin_output_write(ptr: *const u8, len: u32);
    }
    pub(super) fn input(len: u32) -> Result<Vec<u8>> {
        if len as usize > MAX + 64 {
            return Err(Error::TooLarge);
        }
        let mut buf = vec![0; len as usize];
        // SAFETY: the synchronous host writes at most len bytes. The buffer remains uniquely held.
        let count = unsafe { plugin_input_read(buf.as_mut_ptr(), len) };
        if count == len {
            Ok(buf)
        } else {
            Err(Error::Transfer)
        }
    }
    pub(super) fn request(op: u32, data: &[u8]) -> Result<Vec<u8>> {
        if data.len() > MAX {
            return Err(Error::TooLarge);
        }
        // SAFETY: data is valid for the call and the host reads only the supplied range.
        let len = unsafe { plugin_host_call(op, data.as_ptr(), data.len() as u32) };
        if len as usize > MAX {
            return Err(Error::TooLarge);
        }
        let mut buf = vec![0; len as usize];
        // SAFETY: the synchronous reply is bounded by the allocated buffer length.
        let count = unsafe { plugin_host_reply(buf.as_mut_ptr(), len) };
        if count == len {
            Ok(buf)
        } else {
            Err(Error::Transfer)
        }
    }
    pub(super) fn view(bytes: &[u8]) {
        // SAFETY: the checked view stays borrowed until the host copies it.
        unsafe { plugin_output_write(bytes.as_ptr(), bytes.len() as u32) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod abi {
    use super::*;
    pub(super) fn input(_: u32) -> Result<Vec<u8>> {
        Err(Error::Transfer)
    }
    pub(super) fn request(_: u32, _: &[u8]) -> Result<Vec<u8>> {
        Err(Error::Transfer)
    }
    pub(super) fn view(_: &[u8]) {}
}

fn header(out: &mut Vec<u8>, kind: u8, n: u32) {
    match n {
        0..=23 => out.push(kind | n as u8),
        24..=255 => out.extend_from_slice(&[kind | 24, n as u8]),
        256..=65535 => {
            out.push(kind | 25);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        _ => {
            out.push(kind | 26);
            out.extend_from_slice(&n.to_be_bytes());
        }
    }
}

fn encode(prefix: &[u8], s: &str) -> Result<Vec<u8>> {
    if s.len() > MAX {
        return Err(Error::TooLarge);
    }
    let mut data = Vec::with_capacity(prefix.len() + s.len() + 5);
    data.extend_from_slice(prefix);
    header(&mut data, 0x60, s.len() as u32);
    data.extend_from_slice(s.as_bytes());
    if data.len() > MAX {
        return Err(Error::TooLarge);
    }
    Ok(data)
}

fn effect(op: u32, prefix: &[u8], text: &str) -> Result {
    let reply = abi::request(op, &encode(prefix, text)?)?;
    if reply == OK {
        Ok(())
    } else {
        Err(Error::Rejected)
    }
}

/// Request a toast. Requires the notify permission.
pub fn toast(message: &str) -> Result {
    effect(30, b"\xa1\x61m", message)
}
/// Append a non-sensitive diagnostic message to the plugin's info log.
pub fn log_info(message: &str) -> Result {
    log::write(log::Level::Info, message)
}
/// Request a plain-text copy. Requires clipboard write permission.
pub fn copy(text: &str) -> Result {
    effect(11, b"\xa1\x61c\xa1\x61t", text)
}

/// Session-local diagnostic entries. Avoid sensitive data even in debug logs.
pub mod log {
    use super::{Result, effect};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Level {
        Debug,
        Info,
        Warn,
        Error,
    }
    impl Level {
        fn prefix(self) -> &'static [u8] {
            match self {
                Self::Debug => b"\xa2\x61l\x65debug\x61m",
                Self::Info => b"\xa2\x61l\x64info\x61m",
                Self::Warn => b"\xa2\x61l\x64warn\x61m",
                Self::Error => b"\xa2\x61l\x65error\x61m",
            }
        }
    }
    pub fn write(level: Level, message: &str) -> Result {
        effect(70, level.prefix(), message)
    }

    #[test]
    fn diagnostic_frames_use_the_four_abi_severities() {
        for (level, name) in [
            (Level::Debug, "debug"),
            (Level::Info, "info"),
            (Level::Warn, "warn"),
            (Level::Error, "error"),
        ] {
            let msg = super::encode(level.prefix(), "ready").unwrap();
            let fields = super::frame(&msg).unwrap();
            assert_eq!(fields.required("l").unwrap().text(), Ok(name));
            assert_eq!(fields.required("m").unwrap().text(), Ok("ready"));
        }
    }
}

/// Plain-text clipboard requests. Silex reads only text shared with this guest.
pub mod clipboard {
    pub use super::copy;
    use super::{Error, Result, abi, encode, header, reply};

    fn limit(max_bytes: u32) -> Vec<u8> {
        let mut data = b"\xa1\x61n".to_vec();
        header(&mut data, 0, max_bytes);
        data
    }
    fn text(bytes: &[u8], max_bytes: u32) -> Result<String> {
        let clip = reply(bytes, "clip")?.required("c")?.fields()?;
        match clip.get("c").map(|v| v.0) {
            Some([0xf5]) => return Err(Error::Rejected),
            Some([0xf4]) | None => {}
            _ => return Err(Error::Transfer),
        }
        let value = clip.get("t").map_or(Ok(""), |mut t| t.text())?;
        if value.len() > max_bytes as usize {
            return Err(Error::TooLarge);
        }
        Ok(value.to_owned())
    }

    /// Request up to max_bytes of UTF-8 text. Concealed data is refused.
    pub fn read_text(max_bytes: u32) -> Result<String> {
        text(&abi::request(10, &limit(max_bytes))?, max_bytes)
    }

    fn paste_request(text: &str) -> Result<Vec<u8>> {
        let mut data = encode(b"\xa2\x61c\xa1\x61t", text)?;
        if data.len() + 3 > super::MAX {
            return Err(Error::TooLarge);
        }
        data.extend_from_slice(b"\x61h\xf5");
        Ok(data)
    }
    /// Request a paste preview. Only a matching PasteDone event can confirm delivery.
    pub fn paste(text: &str) -> Result<u64> {
        let raw = abi::request(12, &paste_request(text)?)?;
        reply(&raw, "req")?.required("i")?.count(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::FailureKind;
        #[test]
        fn manual_input_is_byte_bounded_and_never_concealed() {
            assert_eq!(limit(65536), b"\xa1\x61n\x1a\x00\x01\x00\x00");
            let input = b"\xa2\x61t\x64clip\x61c\xa1\x61t\x63\xe6\x97\xa5";
            assert_eq!(text(input, 3).as_deref(), Ok("日"));
            assert_eq!(text(input, 2), Err(Error::TooLarge));
            assert_eq!(text(b"\xa2\x61t\x64clip\x61c\xa0", 0).as_deref(), Ok(""));
            assert_eq!(
                text(b"\xa2\x61t\x64clip\x61c\xa1\x61c\xf5", 1),
                Err(Error::Rejected)
            );
            assert_eq!(
                text(b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied", 1),
                Err(Error::Host(FailureKind::Denied))
            );
        }
        #[test]
        fn paste_requests_preserve_plain_text_and_request_a_hidden_panel() {
            assert_eq!(
                paste_request("a\nb").unwrap(),
                b"\xa2\x61c\xa1\x61t\x63a\nb\x61h\xf5"
            );
        }
    }
}

/// Request host-confirmed panel actions. No native commands are run by the guest.
pub mod shell {
    use super::{Error, Result, abi, encode, reply};

    fn request(url: &str) -> Result<Vec<u8>> {
        if url.len() > 2048 {
            return Err(Error::TooLarge);
        }
        let (scheme, rest) = url.split_once("://").ok_or(Error::Rejected)?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            || authority.is_empty()
            || authority.contains('@')
            || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
        {
            return Err(Error::Rejected);
        }
        encode(b"\xa1\x61u", url)
    }
    /// Ask the host to preview a credential-free HTTP(S) link. The manifest must allow its scheme.
    pub fn open(url: &str) -> Result {
        reply(&abi::request(40, &request(url)?)?, "ok")?;
        Ok(())
    }
    pub fn close() -> Result {
        reply(&abi::request(41, b"\xa0")?, "ok")?;
        Ok(())
    }
    #[test]
    fn allow_web_previews_only() {
        assert_eq!(
            request("https://example.invalid").unwrap(),
            b"\xa1\x61u\x77https://example.invalid"
        );
        for url in [
            "file:///fixture",
            "https:///empty",
            "https://@example.invalid",
            "http://example.invalid\\",
            "http://a b",
        ] {
            assert_eq!(request(url), Err(Error::Rejected));
        }
    }
}

/// Initial command context as ABI v1 CBOR.
pub struct Context(Vec<u8>);
impl Context {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

#[doc(hidden)]
pub fn init(len: u32, run: fn(&Context) -> Result) -> u64 {
    if len as usize > MAX {
        return 0;
    }
    u64::from(
        abi::input(len)
            .and_then(|bytes| run(&Context(bytes)))
            .is_ok(),
    )
}
#[doc(hidden)]
pub fn empty_view() {
    abi::view(NONE)
}

/// Export the four ABI v1 functions for one immediate command per guest.
#[macro_export]
macro_rules! instant {
    ($run:path) => {
        $crate::instant!(@export $run, |_| 0);
    };
    ($run:path, on_http = $handler:path) => {
        $crate::instant!(@export $run, |len| $crate::http::update(len, $handler));
    };
    (@export $run:path, $update:expr) => {
        $crate::instant!(@export $run, $update, || { $crate::empty_view(); 0 });
    };
    (@export $run:expr, $update:expr, $render:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_abi_version() -> u32 {
            1
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_init(len: u32) -> u64 {
            $crate::init(len, $run)
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_update(_: u64, len: u32) -> u32 {
            let update: fn(u32) -> u32 = $update;
            update(len)
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_view(_: u64, _: u32) -> u32 {
            let render: fn() -> u32 = $render;
            render()
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_utf8_lengths() {
        assert_eq!(
            encode(b"\xa1\x61m", "日").unwrap(),
            b"\xa1\x61m\x63\xe6\x97\xa5"
        );
        for (n, prefix) in [
            (23, &[0x77][..]),
            (24, &[0x78, 24]),
            (256, &[0x79, 1, 0]),
            (65536, &[0x7a, 0, 1, 0, 0]),
        ] {
            assert!(
                encode(&[], "a".repeat(n).as_str())
                    .unwrap()
                    .starts_with(prefix)
            );
        }
        assert_eq!(encode(&[], "a".repeat(MAX).as_str()), Err(Error::TooLarge));
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure<'a> {
    pub kind: FailureKind,
    pub detail: &'a str,
}
#[derive(Debug, PartialEq, Eq)]
pub enum FailureKind {
    Denied,
    NotFound,
    Timeout,
    RateLimited,
    InvalidInput,
    Tls,
    Network,
    Quota,
    Conflict,
    Io,
}

// Decode definite-length CBOR from the host. Fields borrow input spans
// so a chunk never needs a second body allocation.
#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or(Error::Transfer)?;
        self.0 = rest;
        Ok(head)
    }
    fn count(&mut self, major: u8) -> Result<u64> {
        let first = self.take(1)?[0];
        if first >> 5 != major {
            return Err(Error::Transfer);
        }
        let n = first & 31;
        match n {
            0..=23 => Ok(n.into()),
            24..=27 => Ok(self
                .take(1 << (n - 24))?
                .iter()
                .fold(0, |acc, &b| (acc << 8) | u64::from(b))),
            _ => Err(Error::Transfer),
        }
    }
    fn signed(mut self) -> Result<i64> {
        let major = self.0.first().ok_or(Error::Transfer)? >> 5;
        if major > 1 {
            return Err(Error::Transfer);
        }
        let value = i64::try_from(self.count(major)?).map_err(|_| Error::Transfer)?;
        Ok(if major == 0 { value } else { !value })
    }
    fn size(&mut self, major: u8) -> Result<usize> {
        self.count(major)?.try_into().map_err(|_| Error::TooLarge)
    }
    fn data(&mut self, major: u8) -> Result<&'a [u8]> {
        let n = self.size(major)?;
        self.take(n)
    }
    fn text(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.data(3)?).map_err(|_| Error::Transfer)
    }
    fn skip(&mut self, depth: u8) -> Result {
        if depth == 0 {
            return Err(Error::TooLarge);
        }
        let major = self.0.first().ok_or(Error::Transfer)? >> 5;
        match major {
            2 | 3 => {
                self.data(major)?;
            }
            4 | 5 => {
                let n = self.size(major)?;
                if n > self.0.len() {
                    return Err(Error::Transfer);
                }
                for _ in 0..n {
                    self.skip(depth - 1)?;
                    if major == 5 {
                        self.skip(depth - 1)?;
                    }
                }
            }
            6 => {
                self.count(major)?;
                self.skip(depth - 1)?;
            }
            _ => {
                self.count(major)?;
            }
        }
        Ok(())
    }
    fn fields(&mut self) -> Result<Fields<'a>> {
        let n = self.size(5)?;
        if n > 32 {
            return Err(Error::TooLarge);
        }
        let mut entries = Fields(Vec::with_capacity(n));
        for _ in 0..n {
            let key = self.text()?;
            if entries.get(key).is_some() {
                return Err(Error::Transfer);
            }
            let start = self.0;
            self.skip(12)?;
            entries
                .0
                .push((key, Reader(&start[..start.len() - self.0.len()])));
        }
        Ok(entries)
    }
}
struct Fields<'a>(Vec<(&'a str, Reader<'a>)>);
impl<'a> Fields<'a> {
    fn get(&self, key: &str) -> Option<Reader<'a>> {
        self.0.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
    fn required(&self, key: &str) -> Result<Reader<'a>> {
        self.get(key).ok_or(Error::Transfer)
    }
}
fn frame(bytes: &[u8]) -> Result<Fields<'_>> {
    if bytes.len() > MAX + 64 {
        return Err(Error::TooLarge);
    }
    let mut reader = Reader(bytes);
    let values = reader.fields()?;
    if !reader.0.is_empty() {
        return Err(Error::Transfer);
    }
    Ok(values)
}
fn failure(fields: Fields<'_>) -> Result<Failure<'_>> {
    let kind = match fields.required("k")?.text()? {
        "denied" => FailureKind::Denied,
        "not_found" => FailureKind::NotFound,
        "timeout" => FailureKind::Timeout,
        "rate_limited" => FailureKind::RateLimited,
        "invalid_input" => FailureKind::InvalidInput,
        "tls" => FailureKind::Tls,
        "network" => FailureKind::Network,
        "quota" => FailureKind::Quota,
        "conflict" => FailureKind::Conflict,
        "io" => FailureKind::Io,
        _ => return Err(Error::Transfer),
    };
    Ok(Failure {
        kind,
        detail: fields.get("d").map_or(Ok(""), |mut v| v.text())?,
    })
}

fn reply<'a>(raw: &'a [u8], expected: &str) -> Result<Fields<'a>> {
    let fields = frame(raw)?;
    match fields.required("t")?.text()? {
        "err" => Err(Error::Host(failure(fields.required("e")?.fields()?)?.kind)),
        tag if tag == expected => Ok(fields),
        _ => Err(Error::Transfer),
    }
}

fn unsigned(out: &mut Vec<u8>, n: u64) {
    if let Ok(short) = u32::try_from(n) {
        header(out, 0, short);
    } else {
        out.push(0x1b);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

/// Random bytes from the launcher's entropy provider. No guest-side fallback.
pub mod random {
    use super::{Error, FailureKind, Result, abi, header, reply};

    pub const MAX_BYTES: u32 = 4096;

    /// Request exactly `count` bytes in one host call.
    pub fn bytes(count: u32) -> Result<Vec<u8>> {
        fetch(count, abi::request)
    }

    fn fetch(count: u32, request: impl FnOnce(u32, &[u8]) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        if count > MAX_BYTES {
            return Err(Error::Host(FailureKind::InvalidInput));
        }
        let mut data = b"\xa1\x61n".to_vec();
        header(&mut data, 0, count);
        let raw = request(61, &data)?;
        let bytes = reply(&raw, "b")?.required("v")?.data(2)?;
        if bytes.len() != count as usize {
            return Err(Error::Transfer);
        }
        Ok(bytes.to_vec())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn zero_and_maximum_use_exact_abi_lengths() {
            for (count, encoded) in [(0, &[0][..]), (MAX_BYTES, &[0x19, 0x10, 0][..])] {
                let result = fetch(count, |op, payload| {
                    assert_eq!(op, 61);
                    assert_eq!(payload, [b"\xa1\x61n".as_slice(), encoded].concat());
                    let mut raw = b"\xa2\x61t\x61b\x61v".to_vec();
                    header(&mut raw, 0x40, count);
                    raw.resize(raw.len() + count as usize, 0);
                    Ok(raw)
                });
                assert_eq!(result.unwrap().len(), count as usize);
            }
        }

        #[test]
        fn invalid_counts_and_malformed_replies_never_produce_bytes() {
            for count in [MAX_BYTES + 1, u32::MAX] {
                assert!(matches!(
                    fetch(count, |_, _| panic!("oversized call reached the host")),
                    Err(Error::Host(FailureKind::InvalidInput))
                ));
            }
            for raw in [
                &b"\xa2\x61t\x61b\x61v\x40"[..],
                b"\xa2\x61t\x61b\x61v\x42\0\0",
                b"\xa2\x61t\x61b\x61v\x61x",
                b"\xa1\x61t\x61b",
            ] {
                assert!(matches!(
                    fetch(1, |_, _| Ok(raw.to_vec())),
                    Err(Error::Transfer)
                ));
            }
            assert!(matches!(
                fetch(1, |_, _| Ok(
                    b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied".to_vec()
                )),
                Err(Error::Host(FailureKind::Denied))
            ));
        }
    }
}

/// Session timers. Use these calls during initialization or an update.
pub mod timer {
    use super::{Fields, Result, abi, reply, unsigned};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TimerId(pub u64);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Clock {
        /// Unix time in milliseconds. May move backwards.
        pub now_ms: i64,
        /// Monotonic host time in milliseconds. The origin is host-defined.
        pub mono_ms: u64,
    }

    pub(super) fn clock(fields: &Fields<'_>) -> Result<Clock> {
        Ok(Clock {
            now_ms: fields.required("now")?.signed()?,
            mono_ms: fields.required("mono")?.count(0)?,
        })
    }

    pub fn now() -> Result<Clock> {
        clock(&reply(&abi::request(60, b"\xa0")?, "clk")?)
    }
    fn delay(ms: u32) -> Vec<u8> {
        let mut request = b"\xa1\x62ms".to_vec();
        unsigned(&mut request, ms.into());
        request
    }
    fn schedule(op: u32, ms: u32) -> Result<TimerId> {
        let raw = abi::request(op, &delay(ms))?;
        Ok(TimerId(reply(&raw, "timer")?.required("i")?.count(0)?))
    }
    /// Request one tick after at least the given delay.
    pub fn after(ms: u32) -> Result<TimerId> {
        schedule(50, ms)
    }
    /// Request periodic ticks until cancelled or the session ends.
    pub fn every(ms: u32) -> Result<TimerId> {
        schedule(51, ms)
    }
    fn cancellation(id: TimerId) -> Vec<u8> {
        let mut request = b"\xa1\x61i".to_vec();
        unsigned(&mut request, id.0);
        request
    }
    pub fn cancel(id: TimerId) -> Result {
        reply(&abi::request(52, &cancellation(id))?, "ok")?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::{
            Error, FailureKind,
            view::{Event, decode},
        };
        #[test]
        fn timer_calls_preserve_width_and_surface_host_failures() {
            assert_eq!(delay(0), b"\xa1\x62ms\x00");
            assert_eq!(delay(u32::MAX), b"\xa1\x62ms\x1a\xff\xff\xff\xff");
            assert_eq!(
                cancellation(TimerId(u64::MAX)),
                b"\xa1\x61i\x1b\xff\xff\xff\xff\xff\xff\xff\xff"
            );
            assert!(matches!(
                reply(b"\xa2\x61t\x63err\x61e\xa1\x61k\x65quota", "timer"),
                Err(Error::Host(FailureKind::Quota))
            ));
        }
        #[test]
        fn tick_and_continuation_preserve_separate_clock_domains() {
            let mut data =
                b"\xa5\x61t\x64tick\x61i\x03\x63now\x20\x64mono\x19\x01\xff\x62dt\x10".to_vec();
            assert_eq!(
                decode(&data),
                Ok(Some(Event::Tick {
                    id: TimerId(3),
                    now_ms: -1,
                    mono_ms: 511,
                    dt_ms: 16
                }))
            );
            assert_eq!(decode(b"\xa1\x61t\x64cont"), Ok(Some(Event::Continue)));
            data.pop();
            assert_eq!(decode(&data), Err(Error::Transfer));
            unsigned(&mut data, u64::from(u32::MAX) + 1);
            assert_eq!(decode(&data), Err(Error::Transfer));
            let invalid = b"\xa3\x61t\x63clk\x63now\x1b\x80\0\0\0\0\0\0\0\x64mono\0";
            assert_eq!(clock(&reply(invalid, "clk").unwrap()), Err(Error::Transfer));
        }
    }
}

/// Cooperative execution budget for the current guest turn.
pub mod budget {
    use super::{Result, abi, reply};
    pub fn remaining() -> Result<u64> {
        reply(&abi::request(62, b"\xa0")?, "fuel")?
            .required("v")?
            .count(0)
    }
    /// Request a later Continue event. Return from the callback to yield control.
    pub fn yield_now() -> Result {
        reply(&abi::request(63, b"\xa0")?, "ok")?;
        Ok(())
    }
}

/// HTTP events in the schema 2, ABI 1 guest protocol.
/// The host controls the domain list, user approval and transport.
pub mod http {
    use super::{Error, MAX, Result, abi, encode, header, reply, unsigned};

    #[derive(Debug, PartialEq, Eq)]
    pub enum Event<'a> {
        Head {
            id: u64,
            status: u16,
            headers: Vec<Header<'a>>,
        },
        Chunk {
            id: u64,
            bytes: &'a [u8],
        },
        Done {
            id: u64,
            result: std::result::Result<Response<'a>, Failure<'a>>,
        },
    }
    #[derive(Debug, PartialEq, Eq)]
    pub struct Header<'a> {
        pub name: &'a str,
        pub value: &'a str,
    }
    #[derive(Debug, PartialEq, Eq)]
    pub struct Response<'a> {
        pub status: u16,
        pub headers: Vec<Header<'a>>,
        pub body: &'a [u8],
        pub streamed: bool,
    }
    pub use super::{Failure, FailureKind};
    use super::{Fields, failure, frame};

    impl<'a> Fields<'a> {
        fn status(&self) -> Result<u16> {
            self.required("s")?
                .count(0)?
                .try_into()
                .map_err(|_| Error::Transfer)
        }
        fn body(&self, max: usize) -> Result<&'a [u8]> {
            let bytes = self.get("b").map_or(Ok(&[][..]), |mut v| v.data(2))?;
            if bytes.len() > max {
                return Err(Error::TooLarge);
            }
            Ok(bytes)
        }
        fn headers(&self) -> Result<Vec<Header<'a>>> {
            let Some(mut r) = self.get("h") else {
                return Ok(Vec::new());
            };
            let n = r.size(4)?;
            if n > 256 {
                return Err(Error::TooLarge);
            }
            let mut out = Vec::with_capacity(n);
            for _ in 0..n {
                let h = r.fields()?;
                out.push(Header {
                    name: h.required("n")?.text()?,
                    value: h.get("v").map_or(Ok(""), |mut v| v.text())?,
                });
            }
            Ok(out)
        }
    }
    /// Decode an update. Other event tags return `Ok(None)`.
    pub fn decode(bytes: &[u8]) -> Result<Option<Event<'_>>> {
        let fields = frame(bytes)?;
        let tag = fields.required("t")?.text()?;
        let id = || fields.required("i")?.count(0);
        Ok(Some(match tag {
            "hhead" => Event::Head {
                id: id()?,
                status: fields.status()?,
                headers: fields.headers()?,
            },
            "chunk" => Event::Chunk {
                id: id()?,
                bytes: fields.body(32768)?,
            },
            "hdone" => {
                let result = match (fields.get("ok"), fields.get("err")) {
                    (Some(mut ok), None) => {
                        let response = ok.fields()?;
                        let streamed = match response.get("st").map(|v| v.0) {
                            None | Some([0xf4]) => false,
                            Some([0xf5]) => true,
                            _ => return Err(Error::Transfer),
                        };
                        Ok(Response {
                            status: response.status()?,
                            headers: response.headers()?,
                            body: response.body(MAX)?,
                            streamed,
                        })
                    }
                    (None, Some(mut err)) => Err(failure(err.fields()?)?),
                    _ => return Err(Error::Transfer),
                };
                Event::Done { id: id()?, result }
            }
            _ => return Ok(None),
        }))
    }
    /// Ordered query pairs are encoded by the host. Duplicated names are retained.
    #[derive(Clone, Copy, Debug)]
    pub struct GetOptions<'a> {
        pub query: &'a [(&'a str, &'a str)],
        pub timeout_ms: u32,
    }

    impl Default for GetOptions<'_> {
        fn default() -> Self {
            Self {
                query: &[],
                timeout_ms: 10_000,
            }
        }
    }

    fn request(url: &str, options: GetOptions<'_>, stream: bool) -> Result<Vec<u8>> {
        if url.len() > 2048 {
            return Err(Error::TooLarge);
        }
        let authority = url
            .strip_prefix("https://")
            .and_then(|s| s.split(['/', '?']).next())
            .ok_or(Error::Rejected)?;
        if authority.is_empty()
            || authority.contains(['@', ':'])
            || url.contains(['#', '\\'])
            || url.chars().any(char::is_control)
        {
            return Err(Error::Rejected);
        }
        if options.query.len() > 32 {
            return Err(Error::TooLarge);
        }
        let mut data = encode(b"\xa1\x61u", url)?;
        if !options.query.is_empty() {
            data[0] += 1;
            data.extend_from_slice(b"\x61q");
            header(&mut data, 0x80, options.query.len() as u32);
            for &(name, value) in options.query {
                data.push(0xa2);
                for (tag, text) in [(b'n', name), (b'v', value)] {
                    if text.len() > 2048 || data.len() + text.len() > 4096 {
                        return Err(Error::TooLarge);
                    }
                    data.extend_from_slice(&[0x61, tag]);
                    header(&mut data, 0x60, text.len() as u32);
                    data.extend_from_slice(text.as_bytes());
                }
            }
        }
        if stream {
            data[0] += 1;
            data.extend_from_slice(b"\x61s\x66stream");
        }
        if options.timeout_ms != 10_000 {
            data[0] += 1;
            data.extend_from_slice(b"\x62to");
            header(&mut data, 0, options.timeout_ms);
        }
        if data.len() > 4096 {
            return Err(Error::TooLarge);
        }
        Ok(data)
    }
    fn request_id(bytes: &[u8]) -> Result<u64> {
        let reply = frame(bytes)?;
        if reply.required("t")?.text()? != "req" {
            return Err(Error::Rejected);
        }
        reply.required("i")?.count(0)
    }
    /// Queue a buffered HTTPS GET for review. A request ID never implies approval.
    pub fn get(url: &str) -> Result<u64> {
        get_with(url, GetOptions::default())
    }
    pub fn get_with(url: &str, options: GetOptions<'_>) -> Result<u64> {
        request_id(&abi::request(1, &request(url, options, false)?)?)
    }

    /// Queue a streaming HTTPS GET for review.
    pub fn get_stream(url: &str) -> Result<u64> {
        get_stream_with(url, GetOptions::default())
    }
    pub fn get_stream_with(url: &str, options: GetOptions<'_>) -> Result<u64> {
        request_id(&abi::request(1, &request(url, options, true)?)?)
    }

    fn cancellation(id: u64) -> Vec<u8> {
        let mut request = b"\xa1\x61i".to_vec();
        unsigned(&mut request, id);
        request
    }

    /// Cancel a pending request. Unknown or already completed IDs are harmless.
    pub fn cancel(id: u64) -> Result {
        reply(&abi::request(2, &cancellation(id))?, "ok")?;
        Ok(())
    }

    #[doc(hidden)]
    pub fn update(len: u32, handler: fn(Event<'_>) -> Result) -> u32 {
        let result = abi::input(len).and_then(|bytes| match decode(&bytes)? {
            Some(event) => handler(event),
            None => Ok(()),
        });
        if result.is_ok() { 0 } else { 2 }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn request_and_reply_match_host_codec() {
            assert_eq!(
                request("https://example.invalid", GetOptions::default(), true).unwrap(),
                b"\xa2\x61u\x77https://example.invalid\x61s\x66stream"
            );
            assert_eq!(request_id(b"\xa2\x61t\x63req\x61i\x19\x01\x00"), Ok(256));
            assert_eq!(
                request_id(b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied"),
                Err(Error::Rejected)
            );
            for invalid in [
                "http://example.invalid",
                "https://",
                "https://example.invalid#fragment",
                "https://example.invalid:1234",
            ] {
                assert_eq!(
                    request(invalid, GetOptions::default(), true),
                    Err(Error::Rejected)
                );
            }
        }

        #[test]
        fn ordered_queries_optional_sink_timeout_and_cancellation() {
            let url = "https://example.invalid";
            assert_eq!(
                request(url, GetOptions::default(), false).unwrap(),
                b"\xa1\x61u\x77https://example.invalid"
            );
            let options = GetOptions {
                query: &[("a", ""), ("a", "x y")],
                timeout_ms: 1250,
            };
            assert_eq!(request(url,options,false).unwrap(),
                b"\xa3\x61u\x77https://example.invalid\x61q\x82\xa2\x61n\x61a\x61v\x60\xa2\x61n\x61a\x61v\x63x y\x62to\x19\x04\xe2");
            let streamed = request(url, options, true).unwrap();
            assert_eq!(streamed[0], 0xa4);
            assert!(streamed.ends_with(b"\x61s\x66stream\x62to\x19\x04\xe2"));
            assert_eq!(
                cancellation(u64::MAX),
                b"\xa1\x61i\x1b\xff\xff\xff\xff\xff\xff\xff\xff"
            );
            assert_eq!(cancellation(5), b"\xa1\x61i\x05");
        }
        #[test]
        fn get_payload_limits_are_enforced_before_enqueue() {
            let url = "https://example.invalid";
            let pairs = [("k", "v"); 33];
            let options = GetOptions {
                query: &pairs,
                ..Default::default()
            };
            assert_eq!(request(url, options, false), Err(Error::TooLarge));
            assert!(
                request(
                    url,
                    GetOptions {
                        query: &pairs[..32],
                        ..options
                    },
                    false
                )
                .is_ok()
            );
            let text = "a".repeat(2048);
            assert_eq!(
                request(
                    url,
                    GetOptions {
                        query: &[(&text, &text)],
                        ..options
                    },
                    true
                ),
                Err(Error::TooLarge)
            );
        }
        #[test]
        fn host_stream_frames_keep_request_id_and_binary_body() {
            let head = b"\xa3\x61t\x65hhead\x61i\x01\x61s\x18\xc8";
            let chunk = b"\xa3\x61t\x65chunk\x61i\x01\x61b\x43\x00\xff\x7f";
            let done = b"\xa3\x61t\x65hdone\x61i\x01\x62ok\xa2\x61s\x18\xc8\x62st\xf5";
            assert_eq!(
                decode(head),
                Ok(Some(Event::Head {
                    id: 1,
                    status: 200,
                    headers: vec![]
                }))
            );
            let Event::Chunk { id, bytes } = decode(chunk).unwrap().unwrap() else {
                panic!()
            };
            assert_eq!(id, 1);
            assert_eq!(bytes, [0, 255, 127]);
            assert!(std::ptr::eq(bytes, &chunk[chunk.len() - 3..]));
            assert_eq!(
                decode(done),
                Ok(Some(Event::Done {
                    id: 1,
                    result: Ok(Response {
                        status: 200,
                        headers: vec![],
                        streamed: true,
                        body: &[]
                    })
                }))
            );
            for frame in [&head[..], &chunk[..], &done[..]] {
                for end in 0..frame.len() {
                    assert!(decode(&frame[..end]).is_err());
                }
            }
        }

        #[test]
        fn optional_headers_and_buffered_responses() {
            let head=b"\xa4\x61t\x65hhead\x61i\x1b\xff\xff\xff\xff\xff\xff\xff\xff\x61s\x19\x01\x94\x61h\x81\xa2\x61n\x61x\x61v\x62ok";
            assert_eq!(
                decode(head),
                Ok(Some(Event::Head {
                    id: u64::MAX,
                    status: 404,
                    headers: vec![Header {
                        name: "x",
                        value: "ok"
                    }]
                }))
            );
            let done = b"\xa3\x61i\x01\x61t\x65hdone\x62ok\xa2\x61s\x18\xc8\x61b\x42ok";
            assert_eq!(
                decode(done),
                Ok(Some(Event::Done {
                    id: 1,
                    result: Ok(Response {
                        status: 200,
                        headers: vec![],
                        streamed: false,
                        body: b"ok"
                    })
                }))
            );
            assert_eq!(
                decode(b"\xa2\x61i\x01\x61t\x65chunk"),
                Ok(Some(Event::Chunk { id: 1, bytes: &[] }))
            );
            assert_eq!(decode(b"\xa1\x61t\x64back"), Ok(None));
        }

        #[test]
        fn terminal_errors_are_not_successful_empty_responses() {
            for (raw, kind, detail) in [
                (
                    &b"\xa3\x61t\x65hdone\x61i\x01\x63err\xa1\x61k\x66denied"[..],
                    FailureKind::Denied,
                    "",
                ),
                (
                    b"\xa3\x61t\x65hdone\x61i\x01\x63err\xa2\x61k\x65quota\x61d\x65limit",
                    FailureKind::Quota,
                    "limit",
                ),
                (
                    b"\xa3\x61t\x65hdone\x61i\x01\x63err\xa1\x61k\x67network",
                    FailureKind::Network,
                    "",
                ),
            ] {
                assert_eq!(
                    decode(raw),
                    Ok(Some(Event::Done {
                        id: 1,
                        result: Err(Failure { kind, detail })
                    }))
                );
            }
        }

        #[test]
        fn malformed_and_oversize_events_fail_closed() {
            for raw in [
                &b"\xa2\x61t\x65chunk\x61i\x01\x00"[..],
                b"\xa2\x61t\x65chunk\x61i\xf5",
                b"\xa3\x61t\x65chunk\x61i\x01\x61i\x02",
                b"\xa3\x61t\x65chunk\x61i\x01\x61b\x61x",
                b"\xa3\x61t\x65hhead\x61i\x01\x61s\x1a\x00\x01\x00\x00",
                b"\xa4\x61t\x65hdone\x61i\x01\x62ok\xa0\x63err\xa0",
                b"\xa2\x61t\x65hdone\x61i\x01",
                b"\xa1\x61t\x61\xff",
                b"\xa1\x61t\x9f\xff",
            ] {
                assert!(decode(raw).is_err());
            }
            for size in [32768, 32769] {
                let mut raw = b"\xa3\x61t\x65chunk\x61i\x01\x61b".to_vec();
                crate::header(&mut raw, 0x40, size);
                raw.resize(raw.len() + size as usize, 0);
                assert_eq!(decode(&raw).is_ok(), size == 32768);
            }
        }
    }
}

/// Key-value operations for the current plugin's approved, local store.
/// The host owns the storage location, grant checks, quotas and revision.
pub mod store {
    use super::{Error, MAX, Result, abi, header, reply, unsigned};

    /// A missing value deletes the key. An empty slice stores a present empty value.
    pub struct Mutation<'a> {
        pub key: &'a str,
        pub value: Option<&'a [u8]>,
    }
    #[derive(Debug, PartialEq, Eq)]
    pub struct Entry {
        pub key: String,
        pub value: Vec<u8>,
    }

    fn append(out: &mut Vec<u8>, major: u8, bytes: &[u8]) -> Result {
        if bytes.len() > MAX {
            return Err(Error::TooLarge);
        }
        header(out, major, bytes.len() as u32);
        if out.len() + bytes.len() > MAX {
            return Err(Error::TooLarge);
        }
        out.extend_from_slice(bytes);
        Ok(())
    }
    fn key(out: &mut Vec<u8>, key: &str) -> Result {
        if key.is_empty() || key.len() > 1024 {
            return Err(Error::Rejected);
        }
        out.extend_from_slice(b"\x61k");
        append(out, 0x60, key.as_bytes())
    }
    fn batch(ops: &[Mutation<'_>], expect_rev: Option<u64>) -> Result<Vec<u8>> {
        if ops.len() > 65536 {
            return Err(Error::TooLarge);
        }
        let mut out = vec![if expect_rev.is_some() { 0xa2 } else { 0xa1 }, 0x61, b'o'];
        header(&mut out, 0x80, ops.len() as u32);
        for op in ops {
            out.push(if op.value.is_some() { 0xa2 } else { 0xa1 });
            key(&mut out, op.key)?;
            if let Some(value) = op.value {
                out.extend_from_slice(b"\x61v");
                append(&mut out, 0x40, value)?;
            }
        }
        if let Some(rev) = expect_rev {
            out.extend_from_slice(b"\x61r");
            unsigned(&mut out, rev);
        }
        if out.len() > MAX {
            return Err(Error::TooLarge);
        }
        Ok(out)
    }
    fn range(prefix: &str, after: &str, limit: Option<u32>) -> Result<Vec<u8>> {
        let mut out = vec![0xa0];
        for (tag, name) in [(b'p', prefix), (b'a', after)] {
            if !name.is_empty() {
                out[0] += 1;
                out.extend_from_slice(&[0x61, tag]);
                append(&mut out, 0x60, name.as_bytes())?;
            }
        }
        if let Some(limit) = limit {
            out[0] += 1;
            out.extend_from_slice(b"\x61l");
            header(&mut out, 0, limit);
        }
        if out.len() > MAX {
            return Err(Error::TooLarge);
        }
        Ok(out)
    }

    fn revision(raw: &[u8]) -> Result<u64> {
        reply(raw, "rev")?.required("v")?.count(0)
    }
    fn optional_bytes(raw: &[u8]) -> Result<Option<Vec<u8>>> {
        reply(raw, "ob")?
            .get("v")
            .map(|mut v| v.data(2).map(<[u8]>::to_vec))
            .transpose()
    }
    fn entries(raw: &[u8]) -> Result<Vec<Entry>> {
        let mut items = reply(raw, "ent")?.required("v")?;
        let n = items.size(4)?;
        if n > 512 {
            return Err(Error::TooLarge);
        }
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            let item = items.fields()?;
            entries.push(Entry {
                key: item.required("k")?.text()?.into(),
                value: item.required("v")?.data(2)?.to_vec(),
            });
        }
        Ok(entries)
    }
    fn sizes(raw: &[u8]) -> Result<(u64, u64)> {
        let fields = reply(raw, "use")?;
        Ok((
            fields.required("u")?.count(0)?,
            fields.required("l")?.count(0)?,
        ))
    }

    pub fn get(name: &str) -> Result<Option<Vec<u8>>> {
        let mut out = vec![0xa1];
        key(&mut out, name)?;
        optional_bytes(&abi::request(20, &out)?)
    }
    /// Decode as UTF-8 with replacement for invalid sequences, matching Store.get_text.
    pub fn get_text(name: &str) -> Result<Option<String>> {
        Ok(get(name)?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
    }
    /// Submit one atomic batch. A revision mismatch returns a host conflict.
    pub fn commit(ops: &[Mutation<'_>], expect_rev: Option<u64>) -> Result<u64> {
        revision(&abi::request(21, &batch(ops, expect_rev)?)?)
    }
    pub fn set(key: &str, value: &[u8]) -> Result<u64> {
        commit(
            &[Mutation {
                key,
                value: Some(value),
            }],
            None,
        )
    }
    pub fn set_text(key: &str, value: &str) -> Result<u64> {
        set(key, value.as_bytes())
    }
    pub fn delete(key: &str) -> Result<u64> {
        commit(&[Mutation { key, value: None }], None)
    }
    /// Read keys in order, strictly after the cursor. Silex returns at most 512 entries.
    pub fn scan(prefix: &str, after: &str, limit: u32) -> Result<Vec<Entry>> {
        entries(&abi::request(22, &range(prefix, after, Some(limit))?)?)
    }
    /// Delete all matching keys. An empty prefix deletes the entire plugin store.
    pub fn clear_prefix(prefix: &str) -> Result<u64> {
        revision(&abi::request(23, &range(prefix, "", None)?)?)
    }
    /// Returns the used byte count and byte limit.
    pub fn usage() -> Result<(u64, u64)> {
        sizes(&abi::request(24, b"\xa0")?)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::FailureKind;
        #[test]
        fn conditional_commit_distinguishes_deletion_from_empty_data() {
            let changes = [
                Mutation {
                    key: "x",
                    value: Some(&[]),
                },
                Mutation {
                    key: "y",
                    value: None,
                },
                Mutation {
                    key: "z",
                    value: Some(&[0xff]),
                },
            ];
            assert_eq!(batch(&changes,Some(0)).unwrap(),b"\xa2\x61o\x83\xa2\x61k\x61x\x61v\x40\xa1\x61k\x61y\xa2\x61k\x61z\x61v\x41\xff\x61r\x00");
            assert_eq!(
                batch(&[], Some(u64::MAX)).unwrap(),
                b"\xa2\x61o\x80\x61r\x1b\xff\xff\xff\xff\xff\xff\xff\xff"
            );
            assert_eq!(revision(b"\xa2\x61t\x63rev\x61v\x19\x01\x00"), Ok(256));
            assert_eq!(
                revision(b"\xa2\x61t\x63err\x61e\xa1\x61k\x68conflict"),
                Err(Error::Host(FailureKind::Conflict))
            );
            assert_eq!(
                revision(b"\xa2\x61t\x63err\x61e\xa1\x61k\x66denied"),
                Err(Error::Host(FailureKind::Denied))
            );
        }
        #[test]
        fn scan_and_usage_follow_the_pinned_store_codec() {
            assert_eq!(range("", "a", Some(2)).unwrap(), b"\xa2\x61a\x61a\x61l\x02");
            assert_eq!(range("a", "", None).unwrap(), b"\xa1\x61p\x61a");
            assert_eq!(range("", "", None).unwrap(), b"\xa0");
            assert_eq!(
                entries(b"\xa2\x61t\x63ent\x61v\x81\xa2\x61k\x61b\x61v\x41B").unwrap(),
                [Entry {
                    key: "b".into(),
                    value: vec![b'B']
                }]
            );
            assert_eq!(optional_bytes(b"\xa1\x61t\x62ob"), Ok(None));
            assert_eq!(
                optional_bytes(b"\xa2\x61t\x62ob\x61v\x40"),
                Ok(Some(vec![]))
            );
            assert_eq!(
                sizes(b"\xa3\x61t\x63use\x61u\x04\x61l\x1a\x00\x40\x00\x00"),
                Ok((4, MAX as u64))
            );
        }
        #[test]
        fn invalid_storage_requests_and_replies_do_not_cross_boundaries() {
            assert_eq!(
                batch(
                    &[Mutation {
                        key: "",
                        value: None
                    }],
                    None
                ),
                Err(Error::Rejected)
            );
            assert_eq!(
                batch(
                    &[Mutation {
                        key: "x",
                        value: Some(&vec![0; MAX])
                    }],
                    None
                ),
                Err(Error::TooLarge)
            );
            assert_eq!(
                entries(b"\xa2\x61t\x63ent\x61v\x81\xa1\x61k\x61x"),
                Err(Error::Transfer)
            );
            assert_eq!(
                optional_bytes(b"\xa2\x61t\x62ob\x61v\x61x"),
                Err(Error::Transfer)
            );
        }
    }
}
