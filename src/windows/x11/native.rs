use super::*;
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask},
    },
    rust_connection::RustConnection,
};

type Probe<T> = Result<T, Box<dyn std::error::Error>>;
struct Server {
    conn: RustConnection,
    root: u32,
}

pub(super) fn connect() -> Result<impl Display, String> {
    let (conn, index) = x11rb::connect(None).map_err(|_| "Cannot open the X11 display")?;
    Ok(Server {
        root: conn.setup().roots[index].root,
        conn,
    })
}

impl Server {
    fn atom(&self, name: &str) -> Probe<Atom> {
        Ok(self.conn.intern_atom(true, name.as_bytes())?.reply()?.atom)
    }
    fn prop(&self, window: u32, name: &str, kind: AtomEnum) -> Probe<Vec<u32>> {
        let atom = self.atom(name)?;
        if atom == 0 {
            return Ok(vec![]);
        }
        let reply = self
            .conn
            .get_property(false, window, atom, kind, 0, 16384)?
            .reply()?;
        if reply.type_ == 0 {
            return Ok(vec![]);
        }
        if reply.type_ != u32::from(kind) || reply.bytes_after != 0 {
            return Err("Invalid X11 property".into());
        }
        Ok(reply
            .value32()
            .ok_or("Expected X11 property format 32")?
            .collect())
    }
    fn number(&self, window: u32, name: &str) -> Probe<Option<u32>> {
        match self.prop(window, name, AtomEnum::CARDINAL)?.as_slice() {
            [] => Ok(None),
            [value] => Ok(Some(*value)),
            _ => Err("Invalid X11 identifier".into()),
        }
    }
    fn active(&self) -> Probe<Target> {
        let [window] = *self
            .prop(self.root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)?
            .as_slice()
        else {
            return Err("No active X11 window".into());
        };
        if window == 0
            || !self
                .prop(self.root, "_NET_CLIENT_LIST", AtomEnum::WINDOW)?
                .contains(&window)
        {
            return Err("Unmanaged X11 window".into());
        }
        let types = self.prop(window, "_NET_WM_WINDOW_TYPE", AtomEnum::ATOM)?;
        let state = self.prop(window, "_NET_WM_STATE", AtomEnum::ATOM)?;
        if types.contains(&self.atom("_NET_WM_WINDOW_TYPE_DOCK")?)
            || types.contains(&self.atom("_NET_WM_WINDOW_TYPE_DESKTOP")?)
            || state.contains(&self.atom("_NET_WM_STATE_HIDDEN")?)
        {
            return Err("No visible application window".into());
        }
        if let (Some(desktop), Some(current)) = (
            self.number(window, "_NET_WM_DESKTOP")?,
            self.number(self.root, "_NET_CURRENT_DESKTOP")?,
        ) && desktop != u32::MAX
            && desktop != current
        {
            return Err("Inactive X11 desktop".into());
        }
        let extents = match self
            .prop(window, "_NET_FRAME_EXTENTS", AtomEnum::CARDINAL)?
            .as_slice()
        {
            [] => [0; 4],
            values => values.try_into().map_err(|_| "Invalid X11 frame extents")?,
        };
        Ok(Target {
            window,
            pid: self.number(window, "_NET_WM_PID")?.unwrap_or_default(),
            fullscreen: state.contains(&self.atom("_NET_WM_STATE_FULLSCREEN")?),
            extents,
        })
    }
    fn monitors(&self) -> Probe<Vec<Rect>> {
        let version = self.conn.randr_query_version(1, 5)?.reply()?;
        if (version.major_version, version.minor_version) < (1, 5) {
            return Ok(vec![]);
        }
        Ok(self
            .conn
            .randr_get_monitors(self.root, true)?
            .reply()?
            .monitors
            .into_iter()
            .filter_map(|m| {
                Rect::checked([m.x.into(), m.y.into(), m.width.into(), m.height.into()]).ok()
            })
            .collect())
    }
    fn frames(&self, window: u32) -> Probe<(Rect, Vec<Rect>)> {
        let geo = self.conn.get_geometry(window)?.reply()?;
        let origin = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        if !origin.same_screen {
            return Err("Window changed X11 screens".into());
        }
        let client = Rect::checked([
            origin.dst_x.into(),
            origin.dst_y.into(),
            geo.width.into(),
            geo.height.into(),
        ])?;
        let current = self
            .number(self.root, "_NET_CURRENT_DESKTOP")?
            .unwrap_or_default();
        let areas = self.prop(self.root, "_NET_WORKAREA", AtomEnum::CARDINAL)?;
        let area = areas
            .as_chunks::<4>()
            .0
            .get(current as usize)
            .map(|a| {
                Rect::checked([
                    i64::from(a[0] as i32),
                    i64::from(a[1] as i32),
                    a[2].into(),
                    a[3].into(),
                ])
            })
            .transpose()?;
        let mut monitors = self.monitors().unwrap_or_default();
        if monitors.is_empty() {
            let root = self.conn.get_geometry(self.root)?.reply()?;
            monitors.push(Rect::checked([
                0,
                0,
                root.width.into(),
                root.height.into(),
            ])?);
        }
        Ok((client, screens(monitors, area)))
    }
    fn send(&self, window: u32, request: Request) -> Probe<()> {
        let required = |name: &str| -> Probe<Atom> {
            let atom = self.atom(name)?;
            if atom == 0 {
                return Err("Missing EWMH support".into());
            }
            Ok(atom)
        };
        let message = |kind: Atom, data: [u32; 5]| -> Probe<()> {
            let event = ClientMessageEvent::new(32, window, kind, data);
            self.conn
                .send_event(
                    false,
                    self.root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    event,
                )?
                .check()?;
            Ok(())
        };
        let state = required("_NET_WM_STATE")?;
        let fullscreen = required("_NET_WM_STATE_FULLSCREEN")?;
        match request {
            Request::Fullscreen(enabled) => message(state, [enabled.into(), fullscreen, 0, 2, 0])?,
            Request::Position(r) => {
                let moveresize = required("_NET_MOVERESIZE_WINDOW")?;
                message(
                    state,
                    [
                        0,
                        required("_NET_WM_STATE_MAXIMIZED_VERT")?,
                        required("_NET_WM_STATE_MAXIMIZED_HORZ")?,
                        2,
                        0,
                    ],
                )?;
                message(state, [0, fullscreen, 0, 2, 0])?;
                // NorthWest gravity, all four fields, pager source.
                message(
                    moveresize,
                    [0x2f01, r.x as u32, r.y as u32, r.w as u32, r.h as u32],
                )?;
            }
        }
        self.conn.flush()?;
        Ok(())
    }
}
impl Display for Server {
    fn target(&self) -> Result<Target, String> {
        self.active().map_err(|e| e.to_string())
    }
    fn geometry(&self, window: u32) -> Result<(Rect, Vec<Rect>), String> {
        self.frames(window).map_err(|e| e.to_string())
    }
    fn dispatch(&self, window: u32, request: Request) -> Result<(), String> {
        self.send(window, request).map_err(|e| e.to_string())
    }
}

#[test]
#[ignore = "requires an isolated Xvfb session"]
fn x11_layout_round_trip() -> Probe<()> {
    use x11rb::{
        protocol::{
            Event,
            xproto::{CreateWindowAux, PropMode, WindowClass},
        },
        wrapper::ConnectionExt as _,
    };
    assert_eq!(std::env::var("SILEX_TEST_XVFB").as_deref(), Ok("1"));
    let (conn, index) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[index];
    let atom =
        |name: &str| -> Probe<u32> { Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    assert_eq!(
        conn.get_property(
            false,
            screen.root,
            atom("_NET_ACTIVE_WINDOW")?,
            AtomEnum::ANY,
            0,
            1
        )?
        .reply()?
        .type_,
        x11rb::NONE,
        "requires an isolated display"
    );
    // Treat an unmapped child as the WM root. No server root mutations.
    let root = conn.generate_id()?;
    let window = conn.generate_id()?;
    for (id, parent, mask) in [
        (root, screen.root, EventMask::SUBSTRUCTURE_NOTIFY),
        (window, root, EventMask::NO_EVENT),
    ] {
        conn.create_window(
            screen.root_depth,
            id,
            parent,
            10,
            30,
            640,
            480,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().event_mask(mask),
        )?
        .check()?;
    }
    let set = |id, name: &str, kind: AtomEnum, values: &[u32]| -> Probe<()> {
        conn.change_property32(PropMode::REPLACE, id, atom(name)?, kind, values)?
            .check()?;
        Ok(())
    };
    let vert = atom("_NET_WM_STATE_MAXIMIZED_VERT")?;
    let horz = atom("_NET_WM_STATE_MAXIMIZED_HORZ")?;
    let fs = atom("_NET_WM_STATE_FULLSCREEN")?;
    let state = atom("_NET_WM_STATE")?;
    let position = atom("_NET_MOVERESIZE_WINDOW")?;
    set(root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW, &[window])?;
    set(root, "_NET_CURRENT_DESKTOP", AtomEnum::CARDINAL, &[1])?;
    set(
        root,
        "_NET_WORKAREA",
        AtomEnum::CARDINAL,
        &[0, 0, 100, 100, 0, 20, 600, 400],
    )?;
    set(
        window,
        "_NET_WM_PID",
        AtomEnum::CARDINAL,
        &[std::process::id() + 1],
    )?;
    set(
        window,
        "_NET_FRAME_EXTENTS",
        AtomEnum::CARDINAL,
        &[5, 7, 25, 8],
    )?;
    set(window, "_NET_WM_STATE", AtomEnum::ATOM, &[fs])?;
    let display = Server {
        conn: x11rb::connect(None)?.0,
        root,
    };
    assert!(change(&display, "maximize", 0).is_err());
    set(root, "_NET_CLIENT_LIST", AtomEnum::WINDOW, &[window])?;
    change(&display, "maximize", 0)?;
    change(&display, "toggle-fullscreen", 0)?;
    // The mock WM has not changed the state, so the toggle must explicitly exit.
    let mut received = vec![];
    while let Some(event) = conn.poll_for_event()? {
        if let Event::ClientMessage(m) = event {
            assert_eq!(m.window, window);
            received.push((m.type_, m.data.as_data32()));
        }
    }
    assert_eq!(
        received,
        [
            (state, [0, vert, horz, 2, 0]),
            (state, [0, fs, 0, 2, 0]),
            (position, [0x2f01, 0, 20, 588, 367]),
            (state, [0, fs, 0, 2, 0])
        ]
    );
    Ok(())
}
