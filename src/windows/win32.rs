//! Win32 placement uses physical pixels. The planner sees the visible frame,
//! while SetWindowPos needs the outer bounds including DWM resize borders.
use super::{Rect, extra};
use std::process::Command;

const SCRIPT: &str = include_str!("win32.ps1");
const INVALID: &str = "Invalid Windows frame response.";
const CHANGED: &str = "The target window or monitor configuration changed.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    hwnd: i64,
    pid: i64,
    thread: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Read,
    Restore(Identity),
    Toggle(Identity, bool),
    Position(Identity, Rect),
}

fn command(request: Request) -> Command {
    let target = |id: Identity| format!("{} {} {}", id.hwnd, id.pid, id.thread);
    let mut payload = std::process::id().to_string();
    match request {
        Request::Read => {}
        Request::Restore(id) => payload.push_str(&format!(" {} 1", target(id))),
        Request::Toggle(id, enter) => {
            payload.push_str(&format!(" {} 3 {}", target(id), u8::from(enter)))
        }
        Request::Position(id, r) => payload.push_str(&format!(
            " {} 2 {} {} {} {}",
            target(id),
            r.x,
            r.y,
            r.w,
            r.h
        )),
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("SILEX_WINDOW_REQUEST", payload);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

struct Observation {
    id: Identity,
    visible: Rect,
    outer: Rect,
    displays: Vec<Rect>,
    dpi: Vec<i64>,
    iconic: bool,
    zoomed: bool,
}
impl Observation {
    fn parse(raw: &str) -> Result<Self, String> {
        let mut rows = raw.lines();
        let (pid, hwnd, visible, displays) = extra::snapshot(rows.next().ok_or(INVALID)?)?;
        let dpi = extra::parse_dpi(rows.next().ok_or(INVALID)?, displays.len())?;
        let facts = rows
            .next()
            .ok_or(INVALID)?
            .split_whitespace()
            .map(str::parse::<i64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| INVALID)?;
        let [thread, iconic, zoomed, x, y, w, h] = facts[..] else {
            return Err(INVALID.into());
        };
        if rows.next().is_some()
            || hwnd <= 0
            || !(1..=i64::from(u32::MAX)).contains(&thread)
            || pid > i64::from(u32::MAX)
            || !matches!(iconic, 0 | 1)
            || !matches!(zoomed, 0 | 1)
        {
            return Err(INVALID.into());
        }
        Ok(Self {
            id: Identity { hwnd, pid, thread },
            visible,
            outer: Rect::checked([x, y, w, h])?,
            displays,
            dpi,
            iconic: iconic == 1,
            zoomed: zoomed == 1,
        })
    }
    fn expanded(&self, target: Rect) -> Result<Rect, String> {
        let src = self.dpi[extra::nearest(&self.displays, self.visible)?];
        let dst = self.dpi[extra::nearest(&self.displays, target)?];
        let inset = |v: i64| ((v.clamp(0, 64) * dst + src / 2) / src).min(64);
        let (v, r) = (self.visible, self.outer);
        let left = inset(v.x - r.x);
        let top = inset(v.y - r.y);
        let right = inset(r.x + r.w - v.x - v.w);
        let bottom = inset(r.y + r.h - v.y - v.h);
        Rect::checked([
            target.x - left,
            target.y - top,
            target.w + left + right,
            target.h + top + bottom,
        ])
    }
}

fn apply_with(
    cmd: &str,
    gap: i64,
    mut run: impl FnMut(Request) -> Result<String, String>,
) -> Result<Rect, String> {
    let sample = Observation::parse(&run(Request::Read)?)?;
    let id = sample.id;
    let key = format!("windows:{}:{}:{}", id.pid, id.hwnd, id.thread);
    extra::change_windows(
        &key,
        cmd,
        (&sample.displays, &sample.dpi),
        sample.visible,
        gap,
        |target| {
            let request = if cmd == "toggle-fullscreen" {
                Request::Toggle(id, !sample.zoomed)
            } else {
                let restored;
                let current = if sample.iconic || sample.zoomed {
                    restored = Observation::parse(&run(Request::Restore(id))?)?;
                    if restored.id != id
                        || restored.displays != sample.displays
                        || restored.dpi != sample.dpi
                        || restored.zoomed
                        || restored.iconic
                    {
                        return Err(CHANGED.into());
                    }
                    &restored
                } else {
                    &sample
                };
                Request::Position(id, current.expanded(target)?)
            };
            if run(request)?.trim() != "ok" {
                return Err("Windows rejected the placement.".into());
            }
            Ok(())
        },
    )
}

#[cfg(windows)]
pub(super) fn apply(cmd: &str, gap: i64) -> Result<Rect, String> {
    apply_with(cmd, gap, |request| {
        crate::native::execute_bounded::<32768>(command(request), None, true, 6)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAW: &str = "44 55 100 100 800 600 -2560 -1440 2560 1400 0 0 1920 1080 1920 0 3840 2080\r\n144 96 192\r\n66 0 0 93 100 814 607";
    const ID: Identity = Identity {
        hwnd: 55,
        pid: 44,
        thread: 66,
    };
    #[test]
    fn visible_to_outer_scaling_and_clamping() {
        let sample = Observation::parse(RAW).unwrap();
        let left = Rect::checked([-2560, -1440, 1280, 1400]).unwrap();
        assert_eq!(
            sample.expanded(left).unwrap(),
            Rect::checked([-2571, -1440, 1302, 1411]).unwrap()
        );
        let right = Rect::checked([1920, 0, 1920, 2080]).unwrap();
        assert_eq!(
            sample.expanded(right).unwrap(),
            Rect::checked([1906, 0, 1948, 2094]).unwrap()
        );
        let huge = Observation::parse(&RAW.replace("93 100 814 607", "0 110 1000 599")).unwrap();
        assert_eq!(
            huge.expanded(right).unwrap(),
            Rect::checked([1856, 0, 2048, 2098]).unwrap()
        );
        for malformed in [
            RAW.replace("66 0 0", "0 0 0"),
            RAW.replace("66 0 0", "1 4 2"),
            RAW.replace("44 55", "44 0"),
            format!("{RAW}\n1"),
        ] {
            assert!(Observation::parse(&malformed).is_err());
        }
    }
    #[test]
    fn restore_refreshes_borders_before_placement_and_aborts_on_identity_change() {
        for marker in ["66 1 0", "66 0 1"] {
            let first = RAW.replace("66 0 0", marker);
            let mut actions = vec![];
            let result = apply_with("maximize", 0, |operation| {
                actions.push(operation);
                Ok(match operation {
                    Request::Read => first.clone(),
                    Request::Restore(_) => RAW.into(),
                    _ => "ok".into(),
                })
            })
            .unwrap();
            assert_eq!(result, Rect::checked([0, 0, 1920, 1080]).unwrap());
            assert_eq!(
                actions,
                [
                    Request::Read,
                    Request::Restore(ID),
                    Request::Position(ID, Rect::checked([-7, 0, 1934, 1087]).unwrap())
                ]
            );
            for changed in [
                first.clone(),
                RAW.replace("66 0 0", "88 0 0"),
                RAW.replace("144 96 192", "144 120 192"),
            ] {
                assert!(
                    apply_with("maximize", 0, |operation| Ok(match operation {
                        Request::Read => first.clone(),
                        Request::Restore(_) => changed.clone(),
                        _ => panic!("unexpected placement"),
                    }))
                    .is_err()
                );
            }
        }
    }
    #[test]
    fn toggle_is_an_explicit_zoom_request_and_never_sends_keys() {
        for zoomed in [true, false] {
            let raw = RAW.replace("66 0 0", if zoomed { "66 0 1" } else { "66 0 0" });
            let mut events = vec![];
            apply_with("toggle-fullscreen", 0, |op| {
                events.push(op);
                Ok(if op == Request::Read {
                    raw.clone()
                } else {
                    "ok".into()
                })
            })
            .unwrap();
            assert_eq!(events, [Request::Read, Request::Toggle(ID, !zoomed)]);
            let cmd = command(events[1]);
            assert_eq!(cmd.get_args().last().unwrap(), SCRIPT);
            assert!(!SCRIPT.contains("SendKeys"));
            assert!(cmd.get_envs().any(|(_, v)| {
                v.unwrap()
                    .to_string_lossy()
                    .ends_with(&format!(" 55 44 66 3 {}", u8::from(!zoomed)))
            }));
        }
    }
}

#[cfg(test)]
fn mock_script() -> String {
    // Keep the production PowerShell functions but never load or call the
    // Win32 bindings. Replace both handle and screen providers.
    let methods = SCRIPT
        .replace("\r\n", "\n")
        .split_once("\n'@\n")
        .unwrap()
        .1
        .trim_end()
        .strip_suffix("Request-SilexPlacement")
        .unwrap()
        .replace("ActiveWindow", "MockActiveWindow")
        .replace("System.Windows.Forms.Screen", "MockScreens");
    let layout = SCRIPT
        .split_once("public static class ActiveWindow {")
        .unwrap()
        .1
        .split_once("[DllImport(")
        .unwrap()
        .0;
    let classes = include_str!("mock_win32.cs").replace("// SHARED_PLACEMENT", layout);
    let cases = include_str!("mock_win32.ps1");
    format!(
        "$ErrorActionPreference='Stop'\nAdd-Type -TypeDefinition @'\nusing System.Runtime.InteropServices;\n{classes}\n'@\n{methods}\n{cases}"
    )
}

#[test]
fn bridge_fixtures_never_load_win32() {
    let mock = mock_script();
    for marker in [
        "DllImport",
        "[ActiveWindow]",
        "System.Windows.Forms",
        "New-Object ActiveWindow",
    ] {
        assert!(!mock.contains(marker));
    }
    assert!(mock.contains("[MockActiveWindow]::SetWindowPos"));
    assert!(mock.contains("[MockScreens]::AllScreens"));
    assert!(mock.contains("[MockScreens]::FromHandle($h)"));
    assert!(mock.contains("Marshal.SizeOf(typeof(Placement))"));
    assert!(!mock.contains("::SizeOf($placement)"));
    #[cfg(windows)]
    {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &mock]);
        // Allow cold PowerShell and C# compiler startup on shared CI runners.
        let output = crate::native::execute_bounded::<1024>(command, None, true, 60).unwrap();
        assert_eq!(output.trim(), "ok");
    }
}
