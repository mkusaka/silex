//! Process-local layout history and geometry shared by the native adapters.
use super::{Rect, plan, plan_units, span, units};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

const WINDOWS: usize = 64;
const DEPTH: usize = 16;

const SETTLE: Duration = Duration::from_millis(250);
struct Applied {
    id: String,
    action: String,
    expected: Rect,
    stage: usize,
    at: Instant,
}
struct Layout<'a> {
    screens: &'a [Rect],
    dpi: &'a [i64],
    gap: i64,
    now: Instant,
}

#[derive(Default)]
struct State {
    stack: Vec<(String, Vec<Rect>)>,
    last: Option<Applied>,
}
static STATE: Mutex<State> = Mutex::new(State {
    stack: Vec::new(),
    last: None,
});

pub(super) fn close(a: Rect, b: Rect, tolerance: i64) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
        .iter()
        .all(|v| v.abs() <= tolerance)
}

/// Prefer greatest overlap, then closest center. Preserve native display order on ties.
pub(super) fn nearest(screens: &[Rect], w: Rect) -> Result<usize, String> {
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

fn transfer(src: Rect, dst: Rect, w: Rect, source_gap: i64, dest_gap: i64) -> Result<Rect, String> {
    let src = plan("maximize", src, w, source_gap)?;
    let dst = plan("maximize", dst, w, dest_gap)?;
    let scale = |origin: i64, value: i64, a: i64, b: i64| {
        (origin as f64 + (value as f64 * b as f64) / (a as f64)).round() as i64
    };
    Ok(Rect {
        x: scale(dst.x, w.x - src.x, src.w, dst.w),
        y: scale(dst.y, w.y - src.y, src.h, dst.h),
        w: scale(0, w.w, src.w, dst.w),
        h: scale(0, w.h, src.h, dst.h),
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
    #[cfg(any(not(windows), test))]
    fn change(
        &mut self,
        id: &str,
        cmd: &str,
        screens: &[Rect],
        w: Rect,
        gap: i64,
        send: impl FnOnce(Rect) -> Result<(), String>,
    ) -> Result<Rect, String> {
        self.apply(
            id,
            cmd,
            w,
            Layout {
                screens,
                dpi: &[],
                gap,
                now: Instant::now(),
            },
            send,
        )
    }

    fn apply(
        &mut self,
        id: &str,
        cmd: &str,
        observed: Rect,
        layout: Layout<'_>,
        send: impl FnOnce(Rect) -> Result<(), String>,
    ) -> Result<Rect, String> {
        let Layout {
            screens,
            dpi,
            gap: points,
            now,
        } = layout;
        let w = self
            .last
            .as_ref()
            .filter(|last| last.id == id && now.saturating_duration_since(last.at) < SETTLE)
            .map_or(observed, |last| last.expected);
        let current = nearest(screens, w)?;
        let v = screens[current];
        let resolution = |i: usize| dpi.get(i).copied().unwrap_or(96);
        let dpi = resolution(current);
        let gap = units(points, dpi);
        let record = |expected, stage| Applied {
            id: id.into(),
            action: cmd.into(),
            expected,
            stage,
            at: now,
        };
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
            self.last = Some(record(target, 0));
            return Ok(target);
        }
        if cmd == "toggle-fullscreen" {
            send(w)?;
            self.last = None;
            return Ok(w);
        }
        let mut stage = 0;
        if cmd.ends_with("-half")
            && let Some(last) = &self.last
            && last.id == id
            && last.action == cmd
            && close(w, last.expected, units(8, dpi))
        {
            stage = (last.stage + 1) % 3;
        }
        let target = match cmd {
            "next-display" | "previous-display" => {
                let n = screens.len();
                let i = if cmd == "next-display" {
                    (current + 1) % n
                } else {
                    (current + n - 1) % n
                };
                transfer(v, screens[i], w, gap, units(points, resolution(i)))?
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
            _ => plan_units(cmd, v, w, gap, dpi)?,
        };
        send(target)?;
        if !close(target, w, 1) {
            self.push(id, w)
        }
        self.last = Some(record(target, stage));
        Ok(target)
    }
}

#[cfg(any(windows, test))]
pub(super) fn parse_dpi(raw: &str, count: usize) -> Result<Vec<i64>, String> {
    let values = raw
        .split_whitespace()
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Invalid monitor DPI")?;
    if values.len() != count || values.iter().any(|d| !(48..=960).contains(d)) {
        return Err("Invalid monitor DPI".into());
    }
    Ok(values)
}

#[cfg(any(windows, test))]
pub(super) fn change_windows(
    id: &str,
    cmd: &str,
    displays: (&[Rect], &[i64]),
    w: Rect,
    gap: i64,
    send: impl FnOnce(Rect) -> Result<(), String>,
) -> Result<Rect, String> {
    let (screens, dpi) = displays;
    STATE
        .lock()
        .map_err(|_| "Window history unavailable")?
        .apply(
            id,
            cmd,
            w,
            Layout {
                screens,
                dpi,
                gap,
                now: Instant::now(),
            },
            send,
        )
}

#[cfg(not(windows))]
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

#[cfg(all(target_os = "linux", any(test, not(feature = "hotkeys"))))]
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
    }
    #[test]
    fn single_display_steps_wrap_in_place_and_respect_the_gap() {
        for cmd in ["next-display", "previous-display"] {
            let mut state = State::default();
            assert_eq!(
                state
                    .change("a", cmd, &[SCREEN], WINDOW, 0, |_| Ok(()))
                    .unwrap(),
                WINDOW
            );
            assert!(state.stack.is_empty());
            let inset = Rect {
                x: 12,
                y: 12,
                w: 1176,
                h: 876,
            };
            assert_eq!(
                state
                    .change("b", cmd, &[SCREEN], SCREEN, 12, |frame| {
                        assert_eq!(frame, inset);
                        Ok(())
                    })
                    .unwrap(),
                inset
            );
            assert_eq!(
                state
                    .change("b", "restore", &[SCREEN], inset, 12, |_| Ok(()))
                    .unwrap(),
                SCREEN
            );
            assert!(
                state
                    .change("c", cmd, &[], WINDOW, 0, |_| panic!("no display"))
                    .is_err()
            );
        }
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
    fn unsettled_frames_compose_and_restore_undoes_each_accepted_change() {
        let start = Instant::now();
        let mut h = State::default();
        let mut call = |cmd, time, observed, accepted| {
            h.apply(
                "first",
                cmd,
                observed,
                Layout {
                    screens: &[SCREEN],
                    dpi: &[],
                    gap: 0,
                    now: start + Duration::from_millis(time),
                },
                |_| {
                    if accepted {
                        Ok(())
                    } else {
                        Err("declined".into())
                    }
                },
            )
        };
        let half = call("left-half", 0, WINDOW, true).unwrap();
        assert!(call("left-half", 100, WINDOW, false).is_err());
        let two = call("left-half", 249, WINDOW, true).unwrap();
        assert_eq!(two.w, 800);
        let nudge = call("move-right", 300, WINDOW, true).unwrap();
        assert_eq!(nudge, Rect { x: 40, ..two });
        assert_eq!(call("restore", 320, WINDOW, true).unwrap(), two);
        assert_eq!(call("restore", 340, WINDOW, true).unwrap(), half);
        assert_eq!(call("move-down", 360, WINDOW, true).unwrap(), half);
        assert_eq!(call("restore", 380, WINDOW, true).unwrap(), WINDOW);
        assert!(call("restore", 400, WINDOW, true).is_err());
    }

    #[test]
    fn settle_boundary_window_identity_and_pixel_tolerance() {
        let start = Instant::now();
        for (time, delta, id, expected) in [
            (249, 100, "same", 800),
            (250, 100, "same", 600),
            (251, 12, "same", 800),
            (251, 13, "same", 600),
            (100, 0, "other", 600),
        ] {
            let layout = |ms| Layout {
                screens: &[SCREEN],
                dpi: &[144],
                gap: 0,
                now: start + Duration::from_millis(ms),
            };
            let mut state = State::default();
            let half = state
                .apply("same", "left-half", WINDOW, layout(0), |_| Ok(()))
                .unwrap();
            let current = Rect { x: delta, ..half };
            let next = state
                .apply(id, "left-half", current, layout(time), |_| Ok(()))
                .unwrap();
            assert_eq!(next.w, expected);
        }
    }

    #[test]
    fn mixed_dpi_insets_and_steps() {
        let dpi = parse_dpi("96 144\r\n", 2).unwrap();
        for invalid in ["96", "96 0", "120 1000", "96 ???"] {
            assert!(parse_dpi(invalid, 2).is_err());
        }
        let mut state = State::default();
        let layout = || Layout {
            screens: &[SCREEN, OTHER],
            dpi: &dpi,
            gap: 12,
            now: Instant::now(),
        };
        let src = plan("maximize", SCREEN, WINDOW, 12).unwrap();
        let target = state
            .apply("a", "next-display", src, layout(), |_| Ok(()))
            .unwrap();
        assert_eq!(target, plan("maximize", OTHER, WINDOW, 18).unwrap());
        assert_eq!(
            state
                .apply("a", "previous-display", src, layout(), |_| Ok(()))
                .unwrap(),
            src
        );
        assert_eq!(
            plan_units("move-right", SCREEN, WINDOW, 12, 144).unwrap().x,
            180
        );
        let large = Rect {
            w: 3600,
            h: 2400,
            ..SCREEN
        };
        let reasonable = plan_units("reasonable-size", large, WINDOW, 12, 144).unwrap();
        assert_eq!((reasonable.w, reasonable.h), (1680, 1290));
    }

    #[test]
    fn rounding_keeps_fractional_sizes_until_the_final_origin() {
        let odd = Rect {
            x: -1000,
            y: -900,
            w: 1001,
            h: 803,
        };
        let center = plan("center", odd, WINDOW, 32).unwrap();
        assert_eq!((center.x, center.y), (-800, -679));
        let almost = plan("almost-maximize", odd, WINDOW, 32).unwrap();
        assert_eq!(
            almost,
            Rect {
                x: -950,
                y: -860,
                w: 901,
                h: 723
            }
        );
        assert_eq!(
            plan("move-left", SCREEN, Rect { x: 1, ..WINDOW }, 24)
                .unwrap()
                .x,
            0
        );
        let tiny = Rect {
            w: 100,
            h: 100,
            ..WINDOW
        };
        assert_eq!(plan("make-smaller", odd, tiny, 0).unwrap().h, 201);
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
