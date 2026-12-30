//! Integer geometry is independent of platform adapters and uses a top-left origin.
use serde_json::{Value, json};
use std::process::{Command, Stdio};

#[path = "window_extra.rs"]
mod extra;
pub mod layouts;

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
fn run(tool: &str, args: &[&str]) -> Result<String, String> {
    let response = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not start {tool} ({})", e.kind()))?;
    if !response.status.success() {
        return Err(format!("{tool} did not complete the window request"));
    }
    Ok(String::from_utf8_lossy(&response.stdout).trim().to_owned())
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
    fn rect(v: &Value) -> Result<Rect, String> {
        let f = |k: &str| v[k].as_i64().ok_or("missing compositor rectangle");
        Rect::checked([f("x")?, f("y")?, f("width")?, f("height")?])
    }
    fn focused(v: &Value) -> Option<&Value> {
        if v["focused"] == true {
            return Some(v);
        }
        ["nodes", "floating_nodes"]
            .into_iter()
            .flat_map(|k| v[k].as_array().into_iter().flatten())
            .find_map(focused)
    }
    fn sway(cmd: &str, gap: i64) -> Result<Rect, String> {
        let read = |kind: &str| -> Result<Value, String> {
            serde_json::from_str(&run("swaymsg", &["-r", "-t", kind])?)
                .map_err(|_| "invalid sway response".into())
        };
        let tree = read("get_tree")?;
        let node = focused(&tree).ok_or("no focused sway window")?;
        if !matches!(node["type"].as_str(), Some("con" | "floating_con")) {
            return Err("focused sway node is not a window".into());
        }
        let id = node["id"].as_u64().ok_or("no focused sway window id")?;
        let spaces = read("get_workspaces")?;
        let workspace = spaces
            .as_array()
            .into_iter()
            .flatten()
            .find(|w| w["focused"] == true)
            .ok_or("missing focused sway workspace")?;
        let outputs = read("get_outputs")?;
        let mut screens = outputs
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["active"] == true)
            .filter_map(|o| {
                if o["name"] == workspace["output"] {
                    rect(&workspace["rect"]).ok()
                } else {
                    rect(&o["rect"]).ok()
                }
            })
            .collect::<Vec<_>>();
        if screens.is_empty() {
            screens.push(rect(&workspace["rect"])?)
        }
        let pid = node["pid"].as_u64().unwrap_or_default();
        extra::change(
            &format!("sway:{pid}:{id}"),
            cmd,
            &screens,
            rect(&node["rect"])?,
            gap,
            |r| {
                let command = if cmd == "toggle-fullscreen" {
                    format!("[con_id={id}] fullscreen toggle")
                } else {
                    format!(
                        "[con_id={id}] floating enable, resize set width {} px height {} px, move absolute position {} px {} px",
                        r.w, r.h, r.x, r.y
                    )
                };
                let result: Value = serde_json::from_str(&run("swaymsg", &["-r", &command])?)
                    .map_err(|_| "invalid sway result")?;
                if !result
                    .as_array()
                    .is_some_and(|a| !a.is_empty() && a.iter().all(|v| v["success"] == true))
                {
                    return Err("sway rejected the requested position".into());
                }
                Ok(())
            },
        )
    }
    fn hypr(cmd: &str, gap: i64) -> Result<Rect, String> {
        let read = |kind: &str| -> Result<Value, String> {
            serde_json::from_str(&run("hyprctl", &["-j", kind])?)
                .map_err(|_| "invalid Hyprland response".into())
        };
        let win = read("activewindow")?;
        let id = win["address"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .filter(|n| *n > 0)
            .ok_or("no active Hyprland window")?;
        let monitors = read("monitors")?;
        let num = |v: &Value| v.as_i64().ok_or("missing Hyprland geometry");
        let frame = |m: &Value| -> Result<Rect, String> {
            let scale = m["scale"]
                .as_f64()
                .filter(|s| *s >= 0.1)
                .ok_or("missing monitor scale")?;
            let (mut w, mut h) = (num(&m["width"])?, num(&m["height"])?);
            if m["transform"].as_i64().unwrap_or_default() % 2 != 0 {
                std::mem::swap(&mut w, &mut h)
            }
            let base = Rect::checked([
                num(&m["x"])?,
                num(&m["y"])?,
                (w as f64 / scale).round() as i64,
                (h as f64 / scale).round() as i64,
            ])?;
            let reserved = |i: usize| m["reserved"][i].as_i64().unwrap_or(0).clamp(0, 1_000_000);
            Rect::checked([
                base.x + reserved(0),
                base.y + reserved(1),
                base.w - reserved(0) - reserved(2),
                base.h - reserved(1) - reserved(3),
            ])
        };
        let screens = monitors
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["disabled"] != true)
            .map(frame)
            .collect::<Result<Vec<_>, _>>()?;
        let current = Rect::checked([
            num(&win["at"][0])?,
            num(&win["at"][1])?,
            num(&win["size"][0])?,
            num(&win["size"][1])?,
        ])?;
        let pid = win["pid"].as_u64().unwrap_or_default();
        extra::change(
            &format!("hypr:{pid}:{id}"),
            cmd,
            &screens,
            current,
            gap,
            |r| {
                let target = format!("address:0x{id:x}");
                if cmd == "toggle-fullscreen" {
                    if read("activewindow")?["address"] != win["address"] {
                        return Err("Focus changed".into());
                    }
                    return if run("hyprctl", &["dispatch", "fullscreen", "0"])? == "ok" {
                        Ok(())
                    } else {
                        Err("Fullscreen request rejected".into())
                    };
                }
                for (op, arg) in [
                    ("setfloating", target.clone()),
                    (
                        "resizewindowpixel",
                        format!("exact {} {},{target}", r.w, r.h),
                    ),
                    ("movewindowpixel", format!("exact {} {},{target}", r.x, r.y)),
                ] {
                    if run("hyprctl", &["dispatch", op, &arg])? != "ok" {
                        return Err("Hyprland rejected the requested position".into());
                    }
                }
                Ok(())
            },
        )
    }
    fn x11(cmd: &str, gap: i64) -> Result<Rect, String> {
        let id = run("xdotool", &["getactivewindow"])?
            .parse::<u64>()
            .map_err(|_| "missing X11 window")?
            .to_string();
        let info = run("xdotool", &["getwindowgeometry", "--shell", &id])?;
        let field = |key: &str| {
            info.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(k, _)| *k == key)
                .and_then(|(_, s)| s.parse::<i64>().ok())
                .ok_or("missing X11 geometry")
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
        let mut screens = run("xrandr", &["--listmonitors"])
            .map(|s| extra::xrandr(&s))
            .unwrap_or_default();
        if screens.len() <= 1 {
            screens = vec![area];
        }
        let pid = run("xdotool", &["getwindowpid", &id])
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_default();
        extra::change(
            &format!("x11:{pid}:{id}"),
            cmd,
            &screens,
            current,
            gap,
            |r| {
                if cmd == "toggle-fullscreen" {
                    run("wmctrl", &["-ir", &id, "-b", "toggle,fullscreen"])?;
                    return Ok(());
                }
                run(
                    "wmctrl",
                    &["-ir", &id, "-b", "remove,maximized_vert,maximized_horz"],
                )?;
                run(
                    "wmctrl",
                    &[
                        "-ir",
                        &id,
                        "-e",
                        &format!("0,{},{},{},{}", r.x, r.y, r.w, r.h),
                    ],
                )?;
                Ok(())
            },
        )
    }
    pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
        use std::env::var_os;
        if var_os("SWAYSOCK").is_some() {
            sway(cmd, gap)
        } else if var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            hypr(cmd, gap)
        } else if var_os("DISPLAY").is_some() && var_os("WAYLAND_DISPLAY").is_none() {
            x11(cmd, gap)
        } else {
            Err("window commands require X11, sway or Hyprland".into())
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    const SCRIPT: &str = r#"ObjC.import('AppKit')
function run(args) {
 const p = Application('System Events').processes.whose({frontmost:true})[0];
 const w = p.windows[0], pos = w.position(), size = w.size();
 const pid = p.unixId();
 let key;
 try { key=w.attributes.byName("AXWindowNumber").value(); } catch (_) {}
 if (!Number.isInteger(key)) {
   const title=String(w.name() || "");
   key=0;
   for(let i=0; i<title.length; i++) key=(key*31 + title.charCodeAt(i))|0;
 }
 if (args.length) {
   if (Number(args[0]) !== pid || Number(args[1]) !== key) throw Error('focus changed');
   if(args[2]==='fullscreen'){
      const attribute=w.attributes.byName("AXFullScreen");
      attribute.value=!attribute.value();
   } else {
      w.size = [Number(args[4]),Number(args[5])];
      w.position = [Number(args[2]),Number(args[3])];
   }
   return 'ok';
 }
 const screens = $.NSScreen.screens, height = screens.objectAtIndex(0).frame.size.height;
 const data = [pid,key].concat(pos,size);
 for(let i=0;i<screens.count;i++){
   const f = screens.objectAtIndex(i).visibleFrame;
   data.push(f.origin.x,height-f.origin.y-f.size.height,f.size.width,f.size.height);
 }
 return data.map(Math.round).join(' ');
}"#;
    pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
        let error = "macOS window access needs an active window and Accessibility permission";
        let raw =
            run("/usr/bin/osascript", &["-l", "JavaScript", "-e", SCRIPT]).map_err(|_| error)?;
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
                    &pid.to_string(),
                    &id.to_string(),
                    &x,
                    &r.y.to_string(),
                    &r.w.to_string(),
                    &r.h.to_string(),
                ],
            )
            .map_err(|_| error)?;
            Ok(())
        })
    }
}
#[cfg(windows)]
mod native {
    use super::*;
    const SCRIPT: &str = r#"$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ActiveWindow {
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int x,y,right,bottom; }
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern IntPtr MonitorFromRect(ref Rect rect,uint flags);
 [DllImport("shcore.dll")] public static extern int GetDpiForMonitor(IntPtr monitor,int kind,out uint dx,out uint dy);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint processId);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
}
'@
if ([ActiveWindow]::SetThreadDpiAwarenessContext([IntPtr](-4)) -eq [IntPtr]::Zero) {throw 'DPI context unavailable'}
$h=[ActiveWindow]::GetForegroundWindow()
if ($h -eq [IntPtr]::Zero) {throw 'no active window'}
$r=New-Object ActiveWindow+Rect
if (-not [ActiveWindow]::GetWindowRect($h,[ref]$r)){throw 'no frame'}
$ownerId=[uint32]0
[void][ActiveWindow]::GetWindowThreadProcessId($h,[ref]$ownerId)
"#;
    pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
        let shell = |tail: &str| {
            run(
                "powershell.exe",
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!("{SCRIPT}\n{tail}"),
                ],
            )
        };
        let raw = shell(
            r#"$data=@($ownerId,$h.ToInt64(),$r.x,$r.y,($r.right-$r.x),($r.bottom-$r.y))
$dpi=@()
foreach ($screen in [System.Windows.Forms.Screen]::AllScreens){
    $a=$screen.WorkingArea
    $m=New-Object ActiveWindow+Rect
    $m.x=$a.X; $m.y=$a.Y; $m.right=$a.Right; $m.bottom=$a.Bottom
    $monitor=[ActiveWindow]::MonitorFromRect([ref]$m,2)
    $dx=[uint32]0; $dy=[uint32]0
    if ([ActiveWindow]::GetDpiForMonitor($monitor,0,[ref]$dx,[ref]$dy) -ne 0) {throw 'Monitor DPI unavailable'}
    $dpi+=$dx
    $data+=@($a.X,$a.Y,$a.Width,$a.Height)
}
Write-Output ($data -join ' ')
Write-Output ($dpi -join ' ')"#,
        )?;
        let (frames, scales) = raw.split_once('\n').ok_or("Missing monitor DPI")?;
        let (pid, id, w, screens) = extra::snapshot(frames)?;
        let dpi = extra::parse_dpi(scales, screens.len())?;
        extra::change_windows(
            &format!("windows:{pid}:{id}"),
            cmd,
            (&screens, &dpi),
            w,
            gap,
            |r| {
                let verify = format!(
                    "if ($h.ToInt64() -ne {id} -or $ownerId -ne {pid}) {{throw 'focus changed'}};"
                );
                if cmd == "toggle-fullscreen" {
                    shell(&format!(
                        "{verify} [System.Windows.Forms.SendKeys]::SendWait('{{F11}}')"
                    ))?;
                } else {
                    shell(&format!(
                        "{verify} if (-not [ActiveWindow]::SetWindowPos($h,[IntPtr]::Zero,{},{},{},{},20)) {{throw 'position refused'}}",
                        r.x, r.y, r.w, r.h
                    ))?;
                }
                Ok(())
            },
        )
    }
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
    let name = raw.strip_prefix("window_").unwrap_or(raw).replace('_', "-");
    if !COMMANDS.contains(&name.as_str()) {
        return Err("unknown positioning command".into());
    }
    let rect = if let Some(values) = geometry {
        if matches!(
            name.as_str(),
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
        plan(&name, v, w, gap)?
    } else {
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        {
            native::apply(&name, gap)?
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
