//! Integer geometry is independent of platform adapters and uses a top-left origin.
use serde_json::{Value, json};
#[cfg(not(windows))]
use std::process::Command;

#[path = "window_extra.rs"]
mod extra;
pub mod layouts;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

pub const COMMANDS: &[&str] = &[
    "left-half",
    "right-half",
    "top-half",
    "bottom-half",
    "first-third",
    "center-third",
    "last-third",
    "first-two-thirds",
    "last-two-thirds",
    "top-left-quarter",
    "top-right-quarter",
    "bottom-left-quarter",
    "bottom-right-quarter",
    "maximize",
    "almost-maximize",
    "maximize-width",
    "maximize-height",
    "center",
    "reasonable-size",
    "make-larger",
    "make-smaller",
    "move-up",
    "move-down",
    "move-left",
    "move-right",
    "restore",
    "next-display",
    "previous-display",
    "toggle-fullscreen",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}
impl Rect {
    #[cfg(target_os = "linux")]
    fn intersection_or_self(self, area: Self) -> Self {
        let x = self.x.max(area.x);
        let y = self.y.max(area.y);
        let w = (self.x + self.w).min(area.x + area.w) - x;
        let h = (self.y + self.h).min(area.y + area.h) - y;
        if w > 0 && h > 0 {
            Self { x, y, w, h }
        } else {
            self
        }
    }
    fn checked([x, y, w, h]: [i64; 4]) -> Result<Self, String> {
        if !(-1_000_000..=1_000_000).contains(&x)
            || !(-1_000_000..=1_000_000).contains(&y)
            || !(1..=1_000_000).contains(&w)
            || !(1..=1_000_000).contains(&h)
        {
            return Err("window geometry outside supported range".into());
        }
        Ok(Self { x, y, w, h })
    }
    fn json(self) -> Value {
        json!({"x":self.x,"y":self.y,"width":self.w,"height":self.h})
    }
    fn clamp(self, v: Self) -> Self {
        let w = self.w.clamp(1, v.w);
        let h = self.h.clamp(1, v.h);
        Self {
            x: self.x.clamp(v.x, v.x + v.w - w),
            y: self.y.clamp(v.y, v.y + v.h - h),
            w,
            h,
        }
    }
    fn center(self, w: f64, h: f64) -> Self {
        // Round absolute coordinates only after applying the fractional size.
        Self {
            x: (self.x as f64 + (self.w as f64 - w) / 2.).round() as i64,
            y: (self.y as f64 + (self.h as f64 - h) / 2.).round() as i64,
            w: w.round() as i64,
            h: h.round() as i64,
        }
    }
}
fn span(origin: i64, width: i64, n: i64, start: i64, end: i64, gap: i64) -> (i64, i64) {
    let available = width - (n + 1) * gap;
    let boundary = |i| origin + gap + (available * i + n / 2) / n + i * gap;
    let x = boundary(start);
    (x, boundary(end) - gap - x)
}
fn plan(cmd: &str, v: Rect, w: Rect, gap: i64) -> Result<Rect, String> {
    plan_units(cmd, v, w, gap, 96)
}

fn units(points: i64, dpi: i64) -> i64 {
    (points * dpi + 48) / 96
}

fn plan_units(cmd: &str, v: Rect, w: Rect, gap: i64, dpi: i64) -> Result<Rect, String> {
    let step = units(40, dpi);
    let g = if v.w.min(v.h) - 2 * gap < 120 { 0 } else { gap };
    let grid = |nx, x0, x1, ny, y0, y1| {
        let (x, w) = span(v.x, v.w, nx, x0, x1, g);
        let (y, h) = span(v.y, v.h, ny, y0, y1, g);
        Rect { x, y, w, h }
    };
    let full = grid(1, 0, 1, 1, 0, 1);
    let frame = match cmd {
        "left-half" => grid(2, 0, 1, 1, 0, 1),
        "right-half" => grid(2, 1, 2, 1, 0, 1),
        "top-half" => grid(1, 0, 1, 2, 0, 1),
        "bottom-half" => grid(1, 0, 1, 2, 1, 2),
        "first-third" => grid(3, 0, 1, 1, 0, 1),
        "center-third" => grid(3, 1, 2, 1, 0, 1),
        "last-third" => grid(3, 2, 3, 1, 0, 1),
        "first-two-thirds" => grid(3, 0, 2, 1, 0, 1),
        "last-two-thirds" => grid(3, 1, 3, 1, 0, 1),
        "top-left-quarter" => grid(2, 0, 1, 2, 0, 1),
        "top-right-quarter" => grid(2, 1, 2, 2, 0, 1),
        "bottom-left-quarter" => grid(2, 0, 1, 2, 1, 2),
        "bottom-right-quarter" => grid(2, 1, 2, 2, 1, 2),
        "maximize" => full,
        "maximize-width" => Rect {
            x: full.x,
            w: full.w,
            ..w
        },
        "maximize-height" => Rect {
            y: full.y,
            h: full.h,
            ..w
        },
        "center" => v.center(w.w as f64, w.h as f64),
        "reasonable-size" => v.center(
            (v.w as f64 * 0.65).min(units(1120, dpi) as f64),
            (v.h as f64 * 0.72).min(units(860, dpi) as f64),
        ),
        "almost-maximize" => v.center(v.w as f64 * 0.9, v.h as f64 * 0.9),
        "make-larger" | "make-smaller" => {
            let delta = if cmd == "make-larger" { step } else { -step };
            let resize = |size: i64, total: i64| {
                ((size + delta) as f64).clamp(total as f64 * 0.25, total as f64)
            };
            w.center(resize(w.w, v.w), resize(w.h, v.h))
        }
        "move-left" => Rect { x: w.x - step, ..w },
        "move-right" => Rect { x: w.x + step, ..w },
        "move-up" => Rect { y: w.y - step, ..w },
        "move-down" => Rect { y: w.y + step, ..w },
        _ => return Err("unknown positioning command".into()),
    };
    Ok(frame.clamp(v))
}
#[cfg(not(windows))]
fn run(tool: &str, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(tool);
    command.args(args);
    crate::native::execute_bounded::<4_194_304>(command, None, true, 5)
        .map(|output| output.trim().to_owned())
        .map_err(|error| format!("{tool}: {error}"))
}
fn frames(values: &[i64]) -> Result<(Rect, Rect), String> {
    let [x, y, w, h, a, b, c, d] = *values else {
        return Err("expected work area and active window rectangles".into());
    };
    Ok((Rect::checked([x, y, w, h])?, Rect::checked([a, b, c, d])?))
}

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
        use std::env::var_os;
        if var_os("SWAYSOCK").is_some() {
            wayland::sway(cmd, gap, |args| run("swaymsg", args))
        } else if var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            wayland::hypr(cmd, gap, |args| run("hyprctl", args))
        } else if var_os("DISPLAY").is_some()
            && var_os("WAYLAND_DISPLAY").is_none()
            && !std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
        {
            super::x11::apply(cmd, gap)
        } else {
            Err("window commands require X11, sway or Hyprland".into())
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    const SCRIPT: &str = include_str!("windows/active.js");
    pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
        let error = "macOS window access needs an active window and Accessibility permission";
        let launcher = std::process::id().to_string();
        let raw = run(
            "/usr/bin/osascript",
            &["-l", "JavaScript", "-e", SCRIPT, &launcher],
        )
        .map_err(|_| error)?;
        let (pid, id, w, screens) = extra::snapshot(&raw)?;
        extra::change(&format!("macos:{pid}:{id}"), cmd, &screens, w, gap, |r| {
            let x = if cmd == "toggle-fullscreen" {
                "fullscreen".to_owned()
            } else {
                r.x.to_string()
            };
            run(
                "/usr/bin/osascript",
                &[
                    "-l",
                    "JavaScript",
                    "-e",
                    SCRIPT,
                    &launcher,
                    &pid.to_string(),
                    &id.to_string(),
                    &x,
                    &r.y.to_string(),
                    &r.w.to_string(),
                    &r.h.to_string(),
                    &w.x.to_string(),
                    &w.y.to_string(),
                    &w.w.to_string(),
                    &w.h.to_string(),
                ],
            )
            .map_err(|_| error)?;
            Ok(())
        })
    }
}
#[cfg(any(windows, test))]
mod win32;
#[cfg(windows)]
use win32 as native;

// Accept copied catalog and launcher keys only within the window namespace.
// Legacy short names can use either underscore or hyphen separators.
fn positioning_command(raw: &str) -> Result<&'static str, String> {
    let name = if let Some(slug) = raw.strip_prefix("cmd:window_") {
        if slug.contains('-') {
            return Err("unknown positioning command".into());
        }
        slug.replace('_', "-")
    } else if let Some(slug) = raw.strip_prefix("command:window_") {
        slug.to_owned()
    } else {
        raw.strip_prefix("window_").unwrap_or(raw).replace('_', "-")
    };
    COMMANDS
        .iter()
        .copied()
        .find(|&cmd| cmd == name)
        .ok_or_else(|| "unknown positioning command".into())
}

pub fn cli(args: &[String]) -> Result<String, String> {
    if args == ["list"] {
        return Ok(json!(COMMANDS).to_string());
    }
    let (args, gap) = match args {
        [tail @ .., flag, n] if flag == "--gap" => (
            tail,
            n.parse::<i64>()
                .ok()
                .filter(|g| (0..=64).contains(g))
                .ok_or("expected a gap of 0 to 64 points")?,
        ),
        _ => (args, 0),
    };
    let (raw, geometry) =
        match args {
            [cmd] => (cmd, None),
            [verb, cmd, values @ ..] if verb == "plan" && values.len() == 8 => (cmd, Some(values)),
            _ => return Err(
                "expected windows list, windows COMMAND, or windows plan COMMAND X Y W H X Y W H"
                    .into(),
            ),
        };
    let name = positioning_command(raw)?;
    let rect = if let Some(values) = geometry {
        if matches!(
            name,
            "restore" | "toggle-fullscreen" | "next-display" | "previous-display"
        ) {
            return Err("This action needs live window history or a display session".into());
        }
        let nums = values
            .iter()
            .map(|s| s.parse::<i64>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "invalid rectangle")?;
        let (v, w) = frames(&nums)?;
        plan(name, v, w, gap)?
    } else {
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        {
            native::apply(name, gap)?
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            return Err("unsupported window system".into());
        }
    };
    if name == "toggle-fullscreen" {
        return Ok(json!({"command":name,"requested":true}).to_string());
    }
    Ok(rect.json().to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    const V: Rect = Rect {
        x: 0,
        y: 25,
        w: 1440,
        h: 805,
    };
    const W: Rect = Rect {
        x: 180,
        y: 110,
        w: 960,
        h: 640,
    };
    #[test]
    fn catalog_and_launcher_keys_resolve_to_the_same_presets() {
        for &name in COMMANDS {
            let slug = name.replace('-', "_");
            for key in [
                format!("cmd:window_{slug}"),
                format!("command:window_{name}"),
                format!("window_{slug}"),
                slug,
                name.to_owned(),
            ] {
                assert_eq!(positioning_command(&key).unwrap(), name);
            }
        }
        for key in [
            "cmd:left_half",
            "command:left-half",
            "app:window_left_half",
            "cmd:window_left-half",
            "command:window_left_half",
            "cmd:window_left_half\n",
            "command:window_quit",
        ] {
            assert!(positioning_command(key).is_err(), "{key}");
        }
        for key in ["cmd:window_left_half", "command:window_left-half"] {
            let args = [
                "plan", key, "0", "25", "1440", "805", "180", "110", "960", "640",
            ]
            .map(str::to_owned);
            assert_eq!(
                cli(&args).unwrap(),
                plan("left-half", V, W, 0).unwrap().json().to_string()
            );
        }
    }
    #[test]
    fn launcher_finds_layouts_by_reference_keywords() {
        let app = crate::Launcher::new(Default::default(), true);
        for (query, name) in [
            ("nudge north", "move-up"),
            ("throw secondary prev", "previous-display"),
            ("comfortable standard", "reasonable-size"),
            ("snap left split", "left-half"),
        ] {
            let key = format!("command:window_{name}");
            assert!(
                app.search(query, 10).iter().any(|row| row.key == key),
                "{query}"
            );
        }
    }
    #[test]
    fn reference_frames() {
        for (cmd, want) in [
            ("left-half", [0, 25, 720, 805]),
            ("bottom-right-quarter", [720, 428, 720, 402]),
            ("center-third", [480, 25, 480, 805]),
            ("first-two-thirds", [0, 25, 960, 805]),
            ("maximize-height", [180, 25, 960, 805]),
            ("maximize-width", [0, 110, 1440, 640]),
            ("move-up", [180, 70, 960, 640]),
            ("move-right", [220, 110, 960, 640]),
        ] {
            assert_eq!(plan(cmd, V, W, 0).unwrap(), Rect::checked(want).unwrap())
        }
        assert_eq!(
            plan("left-half", V, W, 12).unwrap(),
            Rect {
                x: 12,
                y: 37,
                w: 702,
                h: 781
            }
        );
        assert_eq!(plan("reasonable-size", V, W, 0).unwrap().w, 936);
        assert_eq!(plan("reasonable-size", V, W, 0).unwrap().h, 580)
    }
    #[test]
    fn all_results_stay_inside_negative_origin_displays() {
        for w in [1, 31, 120, 257, 1400, 1920, 3840] {
            let v = Rect {
                x: -w,
                y: -110,
                w,
                h: 900,
            };
            for &cmd in COMMANDS {
                if matches!(
                    cmd,
                    "next-display" | "previous-display" | "restore" | "toggle-fullscreen"
                ) {
                    continue;
                }
                for gap in [0, 8, 24, 64] {
                    let r = plan(cmd, v, W, gap).unwrap();
                    assert!(
                        r.w > 0
                            && r.h > 0
                            && r.x >= v.x
                            && r.y >= v.y
                            && r.x + r.w <= v.x + v.w
                            && r.y + r.h <= v.y + v.h
                    );
                }
            }
        }
    }
    #[test]
    fn rounded_edges_tile_without_seams() {
        for width in 360..=3840 {
            let (x, w) = span(-200, width, 3, 0, 1, 0);
            let (a, b) = span(-200, width, 3, 1, 2, 0);
            let (c, d) = span(-200, width, 3, 2, 3, 0);
            assert_eq!((x + w, a + b, w + b + d), (a, c, width))
        }
    }
    #[test]
    fn dry_run_only() {
        let args = "plan window_left_half 0 25 1440 805 180 110 960 640 --gap 12"
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let v: Value = serde_json::from_str(&cli(&args).unwrap()).unwrap();
        assert_eq!(v["width"], 702);
        assert!(cli(&["plan".to_owned()]).is_err())
    }
}
