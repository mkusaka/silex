use super::super::run;
use super::*;

pub(super) struct Tools;

fn property<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix('(')?;
        value.split_once(") = ").map(|(_, values)| values)
    })
}
fn active(window: u32, clients: &str, details: &str, desktop: u32) -> Result<Target, String> {
    if !clients.starts_with("_NET_CLIENT_LIST(WINDOW)")
        || !clients.split([',', ' ']).any(|part| {
            part.strip_prefix("0x")
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                == Some(window)
        })
    {
        return Err("Unmanaged X11 window".into());
    }
    let has = |name: &str, flag: &str| {
        property(details, name).is_some_and(|s| s.split(',').any(|item| item.trim() == flag))
    };
    if has("_NET_WM_STATE", "_NET_WM_STATE_HIDDEN")
        || has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DOCK")
        || has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP")
    {
        return Err("No visible application window".into());
    }
    if let Some(d) = property(details, "_NET_WM_DESKTOP") {
        let id = d.parse::<u32>().map_err(|_| "Invalid X11 desktop")?;
        if id != u32::MAX && id != desktop {
            return Err("Inactive X11 desktop".into());
        }
    }
    let extents = match property(details, "_NET_FRAME_EXTENTS") {
        None => [0; 4],
        Some(s) => s
            .split(',')
            .map(|n| n.trim().parse::<u32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Bad X11 frame")?
            .try_into()
            .map_err(|_| "Bad X11 frame")?,
    };
    let pid = property(details, "_NET_WM_PID")
        .and_then(|s| s.parse().ok())
        .ok_or("Unknown X11 owner")?;
    Ok(Target {
        window,
        pid,
        fullscreen: has("_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN"),
        extents,
    })
}
impl Display for Tools {
    fn target(&self) -> Result<Target, String> {
        let window = run("xdotool", &["getactivewindow"])?
            .parse::<u32>()
            .map_err(|_| "Missing X11 window")?;
        let root = run(
            "xprop",
            &["-root", "_NET_CLIENT_LIST", "_NET_CURRENT_DESKTOP"],
        )?;
        let desktop = property(&root, "_NET_CURRENT_DESKTOP")
            .and_then(|s| s.parse().ok())
            .unwrap_or_default();
        let details = run(
            "xprop",
            &[
                "-id",
                &format!("0x{window:x}"),
                "_NET_FRAME_EXTENTS",
                "_NET_WM_STATE",
                "_NET_WM_WINDOW_TYPE",
                "_NET_WM_PID",
                "_NET_WM_DESKTOP",
            ],
        )?;
        active(window, &root, &details, desktop)
    }
    fn geometry(&self, window: u32) -> Result<(Rect, Vec<Rect>), String> {
        let info = run(
            "xdotool",
            &["getwindowgeometry", "--shell", &window.to_string()],
        )?;
        let field = |key: &str| {
            info.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(k, _)| *k == key)
                .and_then(|(_, s)| s.parse::<i64>().ok())
                .ok_or("Missing X11 geometry")
        };
        let current = Rect::checked([field("X")?, field("Y")?, field("WIDTH")?, field("HEIGHT")?])?;
        let desktops = run("wmctrl", &["-d"])?;
        let work = desktops
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some("*"))
            .and_then(|l| l.split_once("WA:"))
            .map(|p| p.1)
            .ok_or("no X11 work area")?;
        let mut words = work.split_whitespace();
        let pair = |word: Option<&str>, sep: char| -> Option<(i64, i64)> {
            let (x, y) = word?.split_once(sep)?;
            Some((x.parse().ok()?, y.parse().ok()?))
        };
        let (x, y) = pair(words.next(), ',').ok_or("invalid X11 work area origin")?;
        let (w, h) = pair(words.next(), 'x').ok_or("invalid X11 work area size")?;
        let area = Rect::checked([x, y, w, h])?;
        let monitors = run("xrandr", &["--listmonitors"])
            .map(|s| extra::xrandr(&s))
            .unwrap_or_default();

        Ok((current, screens(monitors, Some(area))))
    }
    fn dispatch(&self, window: u32, request: Request) -> Result<(), String> {
        let id = format!("0x{window:x}");
        let action =
            |flag: &str, value: &str| run("wmctrl", &["-ir", &id, flag, value]).map(|_| ());
        match request {
            Request::Fullscreen(enable) => action(
                "-b",
                if enable {
                    "add,fullscreen"
                } else {
                    "remove,fullscreen"
                },
            ),
            Request::Position(r) => {
                action("-b", "remove,maximized_vert,maximized_horz")?;
                action("-b", "remove,fullscreen")?;
                action("-e", &format!("1,{},{},{},{}", r.x, r.y, r.w, r.h))
            }
        }
    }
}

#[test]
fn tool_properties_reject_partial_ids_unmanaged_clients_and_docks() {
    let root = "_NET_CLIENT_LIST(WINDOW): window id # 0x100, 0x201";
    let details = "_NET_WM_PID(CARDINAL) = 88\n_NET_FRAME_EXTENTS(CARDINAL) = 5, 6, 22, 7\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_ABOVE, _NET_WM_STATE_FULLSCREEN";
    let target = active(0x201, root, details, 1).unwrap();
    assert_eq!(target.extents, [5, 6, 22, 7]);
    assert!(target.fullscreen);
    assert!(active(0x20, root, details, 1).is_err());
    for extra in [
        "_NET_WM_DESKTOP(CARDINAL) = 2",
        "_NET_WM_WINDOW_TYPE(ATOM) = _NET_WM_WINDOW_TYPE_DOCK",
    ] {
        assert!(active(0x100, root, &format!("{details}\n{extra}"), 1).is_err());
    }
}
