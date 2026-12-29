//! Process-local layout history and geometry shared by the native adapters.
use super::{Rect, plan, span};
use std::sync::Mutex;

const WINDOWS: usize = 64;
const DEPTH: usize = 16;

#[derive(Default)]
struct State {
    stack: Vec<(String, Vec<Rect>)>,
    last: Option<(String, String, Rect, usize)>,
}
static STATE: Mutex<State> = Mutex::new(State {
    stack: Vec::new(),
    last: None,
});

fn close(a: Rect, b: Rect, tolerance: i64) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
        .iter()
        .all(|v| v.abs() <= tolerance)
}

/// Prefer greatest overlap, then closest center. Preserve native display order on ties.
fn nearest(screens: &[Rect], w: Rect) -> Result<usize, String> {
    screens
        .iter()
        .enumerate()
        .min_by_key(|(_, d)| {
            let width = ((d.x + d.w).min(w.x + w.w) - d.x.max(w.x)).max(0);
            let height = ((d.y + d.h).min(w.y + w.h) - d.y.max(w.y)).max(0);
            let dx = 2 * (d.x - w.x) + d.w - w.w;
            let dy = 2 * (d.y - w.y) + d.h - w.h;
            (-width * height, dx * dx + dy * dy)
        })
        .map(|(i, _)| i)
        .ok_or_else(|| "No displays found".into())
}

fn transfer(src: Rect, dst: Rect, w: Rect, gap: i64) -> Result<Rect, String> {
    let src = plan("maximize", src, w, gap)?;
    let dst = plan("maximize", dst, w, gap)?;
    let scale =
        |value: i64, a: i64, b: i64| ((value as f64 * b as f64) / (a as f64)).round() as i64;
    Ok(Rect {
        x: dst.x + scale(w.x - src.x, src.w, dst.w),
        y: dst.y + scale(w.y - src.y, src.h, dst.h),
        w: scale(w.w, src.w, dst.w),
        h: scale(w.h, src.h, dst.h),
    }
    .clamp(dst))
}

impl State {
    fn push(&mut self, id: &str, frame: Rect) {
        let mut history = self
            .stack
            .iter()
            .position(|(key, _)| key == id)
            .map(|i| self.stack.remove(i).1)
            .unwrap_or_default();
        if history.last().is_none_or(|&last| !close(last, frame, 1)) {
            if history.len() >= DEPTH {
                history.remove(0);
            }
            history.push(frame);
        }
        if self.stack.len() >= WINDOWS {
            self.stack.remove(0);
        }
        self.stack.push((id.to_owned(), history));
    }
    fn change(
        &mut self,
        id: &str,
        cmd: &str,
        screens: &[Rect],
        w: Rect,
        gap: i64,
        send: impl FnOnce(Rect) -> Result<(), String>,
    ) -> Result<Rect, String> {
        let current = nearest(screens, w)?;
        let v = screens[current];
        if cmd == "restore" {
            let slot = self
                .stack
                .iter()
                .position(|(k, _)| k == id)
                .ok_or("No saved frame for this window")?;
            let history = &mut self.stack[slot].1;
            let last = *history.last().ok_or("No saved frame for this window")?;
            let target = last.clamp(screens[nearest(screens, last)?]);
            send(target)?;
            history.pop();
            if history.is_empty() {
                self.stack.remove(slot);
            }
            self.last = None;
            return Ok(target);
        }
        if cmd == "toggle-fullscreen" {
            send(w)?;
            self.last = None;
            return Ok(w);
        }
        let mut stage = 0;
        if cmd.ends_with("-half")
            && let Some((key, action, expected, previous)) = &self.last
            && key == id
            && action == cmd
            && close(w, *expected, 8)
        {
            stage = (previous + 1) % 3;
        }
        let target = match cmd {
            "next-display" | "previous-display" => {
                if screens.len() == 1 {
                    return Err("A second display is required".into());
                }
                let n = screens.len();
                let i = if cmd == "next-display" {
                    (current + 1) % n
                } else {
                    (current + n - 1) % n
                };
                transfer(v, screens[i], w, gap)?
            }
            "top-half" | "bottom-half" | "left-half" | "right-half" if stage > 0 => {
                let mut result = plan("maximize", v, w, gap)?;
                let g = if v.w.min(v.h) - 2 * gap < 120 { 0 } else { gap };
                let (a, b) = match cmd {
                    "left-half" | "top-half" => (0, 3 - stage as i64),
                    _ => (stage as i64, 3),
                };
                match cmd {
                    "top-half" | "bottom-half" => (result.y, result.h) = span(v.y, v.h, 3, a, b, g),
                    _ => (result.x, result.w) = span(v.x, v.w, 3, a, b, g),
                }
                result.clamp(v)
            }
            _ => plan(cmd, v, w, gap)?,
        };
        send(target)?;
        if !close(target, w, 1) {
            self.push(id, w)
        }
        self.last = Some((id.to_string(), cmd.to_string(), target, stage));
        Ok(target)
    }
}

pub(super) fn change(
    id: &str,
    cmd: &str,
    screens: &[Rect],
    w: Rect,
    gap: i64,
    send: impl FnOnce(Rect) -> Result<(), String>,
) -> Result<Rect, String> {
    STATE
        .lock()
        .map_err(|_| "Window history unavailable")?
        .change(id, cmd, screens, w, gap, send)
}

#[cfg(target_os = "linux")]
pub(super) fn xrandr(text: &str) -> Vec<Rect> {
    fn parse(token: &str) -> Option<Rect> {
        let (w, tail) = token.split_once('x')?;
        let offset = tail.find(['+', '-'])?;
        let (h, offsets) = tail.split_at(offset);
        let y = offsets[1..].find(['+', '-'])? + 1;
        Rect::checked([
            offsets[..y].parse().ok()?,
            offsets[y..].parse().ok()?,
            w.split('/').next()?.parse().ok()?,
            h.split('/').next()?.parse().ok()?,
        ])
        .ok()
    }
    text.lines()
        .filter_map(|line| line.split_whitespace().find_map(parse))
        .collect()
}

#[cfg(any(windows, target_os = "macos", test))]
pub(super) fn snapshot(raw: &str) -> Result<(i64, i64, Rect, Vec<Rect>), String> {
    let data = raw
        .split_whitespace()
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Invalid display data")?;
    let [pid, id, x, y, w, h, areas @ ..] = data.as_slice() else {
        return Err("Missing window geometry".into());
    };
    let (frames, remainder) = areas.as_chunks::<4>();
    if frames.is_empty() || !remainder.is_empty() || *pid <= 0 {
        return Err("Missing display geometry".into());
    }
    let screens = frames
        .iter()
        .copied()
        .map(Rect::checked)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((*pid, *id, Rect::checked([*x, *y, *w, *h])?, screens))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Rect = Rect {
        x: 0,
        y: 0,
        w: 1200,
        h: 900,
    };
    const OTHER: Rect = Rect {
        x: -600,
        y: 80,
        w: 600,
        h: 450,
    };
    const WINDOW: Rect = Rect {
        x: 120,
        y: 180,
        w: 600,
        h: 360,
    };
    #[test]
    fn relative_display_moves_wrap_and_undo() {
        let screens = [SCREEN, OTHER];
        let mut h = State::default();
        let moved = h
            .change("a", "previous-display", &screens, WINDOW, 0, |_| Ok(()))
            .unwrap();
        assert_eq!(
            moved,
            Rect {
                x: -540,
                y: 170,
                w: 300,
                h: 180
            }
        );
        assert!(
            h.change("a", "restore", &screens, moved, 0, |_| Err("denied".into()))
                .is_err()
        );
        assert!(
            h.change("b", "restore", &screens, moved, 0, |_| Ok(()))
                .is_err()
        );
        assert_eq!(
            h.change("a", "restore", &screens, moved, 0, |_| Ok(()))
                .unwrap(),
            WINDOW
        );
        assert!(
            h.change("a", "restore", &screens, moved, 0, |_| Ok(()))
                .is_err()
        );
        assert!(
            h.change("a", "next-display", &[SCREEN], WINDOW, 0, |_| Ok(()))
                .is_err()
        );
    }
    #[test]
    fn all_four_halves_cycle_without_mutating_the_grid_planner() {
        for cmd in ["left-half", "right-half", "top-half", "bottom-half"] {
            let mut state = State::default();
            let mut r = WINDOW;
            for (w, h) in [(600, 450), (800, 600), (400, 300), (600, 450)] {
                r = state
                    .change("one", cmd, &[SCREEN], r, 0, |_| Ok(()))
                    .unwrap();
                if matches!(cmd, "left-half" | "right-half") {
                    assert_eq!(r.w, w)
                } else {
                    assert_eq!(r.h, h)
                }
            }
            let output = state
                .change("two", cmd, &[SCREEN], r, 0, |_| Ok(()))
                .unwrap();
            assert_eq!(output, plan(cmd, SCREEN, r, 0).unwrap());
        }
    }
    #[test]
    fn eviction_dedup_and_failed_moves() {
        let mut h = State::default();
        assert!(
            h.change("none", "center", &[SCREEN], WINDOW, 0, |_| Err(
                "refused".into()
            ))
            .is_err()
        );
        assert!(h.stack.is_empty());
        for i in 0..70 {
            for j in 0..40 {
                h.push(&i.to_string(), Rect { x: j * 4, ..WINDOW });
                h.push(
                    &i.to_string(),
                    Rect {
                        x: j * 4 + 1,
                        ..WINDOW
                    },
                );
            }
        }
        assert_eq!(h.stack.len(), 64);
        assert_eq!(h.stack[0].0, "6");
        assert_eq!(h.stack[0].1.len(), 16);
        assert_eq!(h.stack[0].1[0].x, 96);
    }
    #[test]
    fn disconnected_display_clamps_to_nearest_remaining_screen() {
        let mut state = State::default();
        state.push("a", OTHER);
        let restored = state
            .change("a", "restore", &[SCREEN], WINDOW, 0, |_| Ok(()))
            .unwrap();
        assert_eq!(restored, Rect { x: 0, ..OTHER });
        assert_eq!(
            nearest(&[SCREEN, OTHER], Rect { x: -1900, ..WINDOW }).unwrap(),
            1
        );
    }
    #[test]
    fn desktop_wire_requires_complete_monitor_rectangles() {
        let (pid, id, w, displays) =
            snapshot("7 8 120 180 600 360 0 0 1200 900 -600 80 600 450").unwrap();
        assert_eq!((pid, id, w), (7, 8, WINDOW));
        assert_eq!(displays, [SCREEN, OTHER]);
        for message in ["7", "7 8 1 2 3 4", "1 2 3 4 5 6 7", "1 2 3 4 5 6 7 8 0 9"] {
            assert!(snapshot(message).is_err());
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn monitor_scan_preserves_negative_offsets() {
        assert_eq!(
            xrandr(
                "Monitors: 2\n 0: +*eDP 1200/320x900/200+0+0 eDP\n 1: +HDMI 600/160x450/100-600+80 HDMI"
            ),
            [SCREEN, OTHER]
        );
    }
}
