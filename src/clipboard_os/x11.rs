//! Read a bounded X11 selection only with a matching, explicit source filter.
//! No clipboard manager, ownership changes, synthetic input or Wayland fallback.
use super::{MAX, UNAVAILABLE};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{Atom, AtomEnum, ConnectionExt, CreateWindowAux, GetPropertyReply, WindowClass},
    },
    rust_connection::RustConnection,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Reader {
    conn: RustConnection,
    window: u32,
    clipboard: Atom,
    property: Atom,
    deadline: Instant,
}
impl Reader {
    fn open() -> Result<Self> {
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::default(),
        )?
        .check()?;
        let clipboard = conn.intern_atom(false, b"CLIPBOARD")?.reply()?.atom;
        let property = conn.intern_atom(false, b"SILEX_SELECTION")?.reply()?.atom;
        Ok(Self {
            conn,
            window,
            clipboard,
            property,
            deadline: Instant::now() + Duration::from_millis(1300),
        })
    }
    fn owner(&self) -> Result<u32> {
        Ok(self
            .conn
            .get_selection_owner(self.clipboard)?
            .reply()?
            .owner)
    }
    fn class(&self, owner: u32) -> Result<String> {
        let prop = self
            .conn
            .get_property(false, owner, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 128)?
            .reply()?;
        if prop.bytes_after != 0 || prop.format != 8 {
            return Ok(String::new());
        }
        Ok(class_name(&prop.value).unwrap_or_default().to_owned())
    }
    fn get(&self, target: Atom, max: usize) -> Result<GetPropertyReply> {
        self.conn.convert_selection(
            self.window,
            self.clipboard,
            target,
            self.property,
            CURRENT_TIME,
        )?;
        self.conn.flush()?;
        while Instant::now() < self.deadline {
            match self.conn.poll_for_event()? {
                Some(Event::SelectionNotify(event))
                    if event.requestor == self.window
                        && event.selection == self.clipboard
                        && event.target == target =>
                {
                    if event.property != self.property {
                        return Err(UNAVAILABLE.into());
                    }
                    let reply = self
                        .conn
                        .get_property(
                            true,
                            self.window,
                            self.property,
                            AtomEnum::ANY,
                            0,
                            max.div_ceil(4) as u32,
                        )?
                        .reply()?;
                    if reply.bytes_after != 0 || reply.value.len() > max {
                        return Err(UNAVAILABLE.into());
                    }
                    return Ok(reply);
                }
                None => std::thread::sleep(Duration::from_millis(5)),
                _ => {}
            }
        }
        Err(UNAVAILABLE.into())
    }
    fn stamp(&self, owner: u32) -> Result<u64> {
        let atom = self.conn.intern_atom(false, b"TIMESTAMP")?.reply()?.atom;
        let p = self.get(atom, 4)?;
        let stamp = p
            .value32()
            .and_then(|mut it| it.next())
            .filter(|n| *n != 0)
            .ok_or(UNAVAILABLE)?;
        if p.type_ != u32::from(AtomEnum::INTEGER) {
            return Err(UNAVAILABLE.into());
        }
        Ok((u64::from(owner) << 32) | u64::from(stamp))
    }
    fn formats(&self) -> Result<Vec<(String, Atom)>> {
        let target = self.conn.intern_atom(false, b"TARGETS")?.reply()?.atom;
        let p = self.get(target, 256 * 4)?;
        if p.type_ != u32::from(AtomEnum::ATOM) {
            return Err(UNAVAILABLE.into());
        }
        let mut atoms = Vec::new();
        for id in p.value32().ok_or(UNAVAILABLE)? {
            atoms.push((id, self.conn.get_atom_name(id)?));
        }
        let mut formats = Vec::new();
        for (id, cookie) in atoms {
            let name = String::from_utf8(cookie.reply()?.name)?;
            if private(&name) {
                return Ok(Vec::new());
            }
            formats.push((name, id));
        }
        Ok(formats)
    }
    fn read(&self, request: &Value) -> Result<Value> {
        let source = request["source"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or(UNAVAILABLE)?;
        let owner = self.owner()?;
        let previous = request["sequence"].as_u64();
        if owner == NONE
            || blocked_source(source)
            || !self.class(owner)?.eq_ignore_ascii_case(source)
        {
            return Ok(json!({"sequence":0,"concealed":true}));
        }
        let sequence = self.stamp(owner)?;
        let skipped = json!({"sequence":sequence,"concealed":true});
        if previous.is_none() || previous == Some(sequence) || self.owner()? != owner {
            return Ok(skipped);
        }
        let formats = self.formats()?;
        if self.owner()? != owner {
            return Ok(skipped);
        }
        let find = |name: &str| formats.iter().find(|(n, _)| n == name).map(|(_, id)| *id);
        let mut row = json!({"sequence":sequence,"source":source,"concealed":false});
        if request["images"] == true
            && let Some(id) = find("image/png")
        {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let image = self.get(id, silex::clipboard::PNG_BYTES)?;
            if image.type_ != id || image.format != 8 {
                return Ok(skipped);
            }
            row["png"] = STANDARD.encode(image.value).into();
        } else if let Some(id) = find("UTF8_STRING").or_else(|| find("text/plain;charset=utf-8")) {
            let mut fields = vec![("text", id)];
            if request["rich"] == true {
                for (key, mime) in [("html", "text/html"), ("rtf", "text/rtf")] {
                    if let Some(id) = find(mime) {
                        fields.push((key, id));
                    }
                }
            }
            for (key, id) in fields {
                if self.owner()? != owner {
                    return Ok(skipped);
                }
                let data = self.get(id, MAX)?;
                if data.type_ != id || data.format != 8 || data.value.contains(&0) {
                    return Ok(skipped);
                }
                row[key] = String::from_utf8(data.value)?.into();
            }
        } else {
            return Ok(skipped);
        }
        if self.owner()? != owner
            || !self.class(owner)?.eq_ignore_ascii_case(source)
            || self.stamp(owner)? != sequence
            || self.owner()? != owner
        {
            return Ok(skipped);
        }
        Ok(row)
    }
}

fn class_name(raw: &[u8]) -> Option<&str> {
    let mut pieces = raw.split(|b| *b == 0);
    pieces.next()?;
    let class = std::str::from_utf8(pieces.next()?).ok()?;
    (!class.trim().is_empty() && !class.chars().any(char::is_control)).then_some(class)
}
fn blocked_source(source: &str) -> bool {
    let name = source.to_ascii_lowercase();
    [
        "password",
        "keepass",
        "bitwarden",
        "dashlane",
        "roboform",
        "protonpass",
        "nordpass",
        "lastpass",
        "enpass",
        "seahorse",
    ]
    .iter()
    .any(|part| name.contains(part))
}
fn private(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "password",
        "secret",
        "concealed",
        "transient",
        "private",
        "sensitive",
        "excludeclipboardcontent",
        "canincludeinclipboardhistory",
    ]
    .iter()
    .any(|part| name.contains(part))
}

pub(super) fn available() -> bool {
    std::env::var_os("DISPLAY").is_some_and(|s| !s.is_empty())
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
        && !std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"))
}

pub(super) fn read(request: &Value) -> std::result::Result<Value, String> {
    if !available() {
        return Err(UNAVAILABLE.into());
    }
    Reader::open()
        .and_then(|r| r.read(request))
        .map_err(|_| UNAVAILABLE.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_metadata_before_requesting_text() {
        assert_eq!(
            class_name(b"editor\0ExampleEditor\0"),
            Some("ExampleEditor")
        );
        for bytes in [
            b"name".as_slice(),
            b"name\0",
            b"class\0\xff",
            b"editor\0a\nb",
        ] {
            assert_eq!(class_name(bytes), None);
        }
        for name in [
            "x-kde-passwordManagerHint",
            "org.nspasteboard.ConcealedType",
            "application/X-sensitive",
            "Transient",
        ] {
            assert!(private(name));
        }
        assert!(blocked_source("KeePassXC"));
        assert!(!blocked_source("ExampleEditor"));
        assert!(!private("text/plain;charset=utf-8"));
    }
}

#[cfg(test)]
mod round_trip;
