//! Keep outer-frame planning separate from X11's client-size requests.
use super::{Rect, extra};

#[cfg(feature = "hotkeys")]
mod native;
#[cfg(not(feature = "hotkeys"))]
mod tools;

#[derive(Debug, PartialEq, Eq)]
struct Target {
    window: u32,
    pid: u32,
    fullscreen: bool,
    extents: [u32; 4],
}
impl Target {
    fn outer(&self, client: Rect) -> Result<Rect, String> {
        let [left, right, top, bottom] = self.extents.map(i64::from);
        Rect::checked([
            client.x - left,
            client.y - top,
            client.w + left + right,
            client.h + top + bottom,
        ])
    }
    fn request(&self, cmd: &str, frame: Rect) -> Request {
        if cmd == "toggle-fullscreen" {
            return Request::Fullscreen(!self.fullscreen);
        }
        let [left, right, top, bottom] = self.extents.map(i64::from);
        Request::Position(Rect {
            w: (frame.w - left - right).max(1),
            h: (frame.h - top - bottom).max(1),
            ..frame
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Request {
    Fullscreen(bool),
    Position(Rect),
}

fn screens(mut monitors: Vec<Rect>, work: Option<Rect>) -> Vec<Rect> {
    monitors.sort_by_key(|m| (m.x, m.y));
    if let Some(area) = work {
        if monitors.is_empty() {
            return vec![area];
        }
        for m in &mut monitors {
            let x = m.x.max(area.x);
            let y = m.y.max(area.y);
            let width = (m.x + m.w).min(area.x + area.w) - x;
            let height = (m.y + m.h).min(area.y + area.h) - y;
            if width > 0 && height > 0 {
                *m = Rect {
                    x,
                    y,
                    w: width,
                    h: height,
                }
            }
        }
    }
    monitors
}

trait Display {
    fn target(&self) -> Result<Target, String>;
    fn geometry(&self, window: u32) -> Result<(Rect, Vec<Rect>), String>;
    fn dispatch(&self, window: u32, request: Request) -> Result<(), String>;
}

fn change(display: &impl Display, cmd: &str, gap: i64) -> Result<Rect, String> {
    let target = display.target()?;
    if target.window == 0 || target.pid == 0 || target.pid == std::process::id() {
        return Err("Expected another application's managed X11 window".into());
    }
    let (client, monitors) = display.geometry(target.window)?;
    let key = format!("x11:{}:{}", target.pid, target.window);
    extra::change(&key, cmd, &monitors, target.outer(client)?, gap, |frame| {
        if target != display.target()? {
            return Err("Active X11 window changed".into());
        }
        display.dispatch(target.window, target.request(cmd, frame))
    })
}

pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
    #[cfg(feature = "hotkeys")]
    let display = native::connect()?;
    #[cfg(not(feature = "hotkeys"))]
    let display = tools::Tools;
    change(&display, cmd, gap)
}

#[cfg(test)]
mod tests;
