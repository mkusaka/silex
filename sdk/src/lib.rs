//! Minimal guest SDK for Switchblade schema 2 instant commands.
#![deny(unsafe_op_in_unsafe_fn)]

const MAX: usize = 4 * 1024 * 1024;
const OK: &[u8] = b"\xa1\x61t\x62ok";
const NONE: &[u8] = b"\xa1\x61t\x64none";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    Transfer,
    Rejected,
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
        if len as usize > MAX {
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
    pub(super) fn view() {
        // SAFETY: the static CBOR view is valid for its entire declared length.
        unsafe { plugin_output_write(NONE.as_ptr(), NONE.len() as u32) }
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
    pub(super) fn view() {
        let _ = NONE;
    }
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
    effect(70, b"\xa2\x61l\x64info\x61m", message)
}
/// Request a plain-text copy. Requires clipboard write permission.
pub fn copy(text: &str) -> Result {
    effect(11, b"\xa1\x61c\xa1\x61t", text)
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
    u64::from(
        abi::input(len)
            .and_then(|bytes| run(&Context(bytes)))
            .is_ok(),
    )
}
#[doc(hidden)]
pub fn empty_view() {
    abi::view()
}

/// Export the four ABI v1 functions for one immediate command per guest.
#[macro_export]
macro_rules! instant {
    ($run:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_abi_version() -> u32 {
            1
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_init(len: u32) -> u64 {
            $crate::init(len, $run)
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_update(_: u64, _: u32) -> u32 {
            0
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn plugin_view(_: u64, _: u32) -> u32 {
            $crate::empty_view();
            0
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
