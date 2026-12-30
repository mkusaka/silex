//! Use one coherent tree for sway work areas. Commands are scoped to an
//! explicit numeric target, with another read immediately before dispatch.
use super::{Rect, Value, extra};

fn owner(window: &Value) -> Result<u64, String> {
    window["pid"]
        .as_u64()
        .filter(|pid| *pid > 0 && *pid <= u32::MAX as u64 && *pid != u64::from(std::process::id()))
        .ok_or_else(|| "Expected another application's window".into())
}
fn flag(value: &Value) -> bool {
    value
        .as_bool()
        .unwrap_or_else(|| value.as_i64().is_some_and(|n| n != 0))
}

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

fn sway_screens(tree: &Value) -> Vec<Rect> {
    let mut screens = tree["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|output| {
            output["type"] == "output" && output["name"] != "__i3" && output["active"] != false
        })
        .filter_map(|output| {
            let bounds = rect(&output["rect"]).ok()?;
            let workspaces = output["nodes"].as_array()?;
            let focused_id = output["focus"][0].as_u64();
            let active = workspaces
                .iter()
                .filter(|ws| ws["type"] == "workspace")
                .find(|ws| focused_id.is_some() && ws["id"].as_u64() == focused_id)
                .or_else(|| {
                    workspaces
                        .iter()
                        .find(|ws| ws["type"] == "workspace" && ws["visible"] == true)
                });
            let visible = active
                .and_then(|ws| rect(&ws["rect"]).ok())
                .map(|ws| bounds.intersection_or_self(ws))
                .unwrap_or(bounds);
            Some(((bounds.x, bounds.y), visible))
        })
        .collect::<Vec<_>>();
    screens.sort_by_key(|(origin, _)| *origin);
    screens.into_iter().map(|(_, visible)| visible).collect()
}
fn sway_active(tree: &Value) -> Result<(u64, u64, bool, Rect), String> {
    let node = focused(tree).ok_or("No focused sway window")?;
    if !matches!(node["type"].as_str(), Some("con" | "floating_con")) || node["visible"] == false {
        return Err("Focused sway node is not a visible window".into());
    }
    let id = node["id"]
        .as_u64()
        .filter(|id| *id != 0)
        .ok_or("Missing sway container ID")?;
    Ok((
        owner(node)?,
        id,
        flag(&node["fullscreen_mode"]),
        rect(&node["rect"])?,
    ))
}

pub(super) fn sway(
    cmd: &str,
    gap: i64,
    call: impl Fn(&[&str]) -> Result<String, String>,
) -> Result<Rect, String> {
    let read = || {
        serde_json::from_str::<Value>(&call(&["-r", "-t", "get_tree"])?)
            .map_err(|_| String::from("Invalid sway tree"))
    };
    let tree = read()?;
    let active = sway_active(&tree)?;
    let (pid, id, fullscreen, current) = active;
    extra::change(
        &format!("sway:{pid}:{id}"),
        cmd,
        &sway_screens(&tree),
        current,
        gap,
        |r| {
            if sway_active(&read()?)? != active {
                return Err("Focused sway window changed".into());
            }
            let command = if cmd == "toggle-fullscreen" {
                let action = if fullscreen { "disable" } else { "enable" };
                format!("[con_id={id}] fullscreen {action}")
            } else {
                let exit = if fullscreen {
                    "fullscreen disable, "
                } else {
                    ""
                };
                format!(
                    "[con_id={id}] {exit}floating enable, resize set width {} px height {} px, move absolute position {} px {} px",
                    r.w, r.h, r.x, r.y
                )
            };
            let result: Value = serde_json::from_str(&call(&["-r", &command])?)
                .map_err(|_| "Invalid sway result")?;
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

fn hypr_active(win: &Value) -> Result<(u64, u64, bool), String> {
    if win["mapped"] == false || win["hidden"] == true {
        return Err("No visible Hyprland window".into());
    }
    let id = win["address"]
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .filter(|id| *id > 0)
        .ok_or("No active Hyprland window")?;
    Ok((owner(win)?, id, flag(&win["fullscreen"])))
}

pub(super) fn hypr(
    cmd: &str,
    gap: i64,
    call: impl Fn(&[&str]) -> Result<String, String>,
) -> Result<Rect, String> {
    let read = |kind: &str| {
        serde_json::from_str::<Value>(&call(&["-j", kind])?)
            .map_err(|_| String::from("Invalid Hyprland response"))
    };
    let win = read("activewindow")?;
    let active = hypr_active(&win)?;
    let (pid, id, fullscreen) = active;
    let monitors = read("monitors")?;
    let num = |v: &Value| v.as_i64().ok_or("missing Hyprland geometry");
    let frame = |m: &Value| -> Result<((i64, i64), Rect), String> {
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
        let visible = Rect::checked([
            base.x + reserved(0),
            base.y + reserved(1),
            base.w - reserved(0) - reserved(2),
            base.h - reserved(1) - reserved(3),
        ])
        .unwrap_or(base);
        Ok(((base.x, base.y), visible))
    };
    let mut screens = monitors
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
    screens.sort_by_key(|(origin, _)| *origin);
    let visible = screens
        .into_iter()
        .map(|(_, visible)| visible)
        .collect::<Vec<_>>();
    extra::change(
        &format!("hypr:{pid}:{id}"),
        cmd,
        &visible,
        current,
        gap,
        |r| {
            let dispatch = |op: &str, arg: &str, expected: bool| {
                if hypr_active(&read("activewindow")?)? != (pid, id, expected) {
                    return Err(String::from("Active Hyprland window changed"));
                }
                if call(&["dispatch", op, arg])? != "ok" {
                    return Err(String::from("Hyprland rejected the request"));
                }
                Ok(())
            };
            if cmd == "toggle-fullscreen" {
                return dispatch(
                    "fullscreenstate",
                    if fullscreen { "0 0" } else { "2 2" },
                    fullscreen,
                );
            }
            if fullscreen {
                dispatch("fullscreenstate", "0 0", true)?
            }
            let target = format!("address:0x{id:x}");
            dispatch("setfloating", &target, false)?;
            dispatch(
                "resizewindowpixel",
                &format!("exact {} {},{target}", r.w, r.h),
                false,
            )?;
            dispatch(
                "movewindowpixel",
                &format!("exact {} {},{target}", r.x, r.y),
                false,
            )
        },
    )
}
#[cfg(test)]
mod tests;
