use super::*;
use serde_json::json;
use std::cell::{Cell, RefCell};

fn tree(pid: u32) -> Value {
    let rect = json!({"x":0,"y":0,"width":800,"height":600});
    json!({"nodes":[
        {"name":"__i3","type":"output","rect":rect,"nodes":[]},
        {"name":"right","type":"output","rect":rect,"focus":[3,4],"nodes":[
            {"type":"workspace","id":4,"rect":rect},
            {"type":"workspace","id":3,"rect":{"x":0,"y":20,"width":800,"height":600},
             "floating_nodes":[{"id":42,"pid":pid,"type":"floating_con","focused":true,"fullscreen_mode":2,"rect":rect}]}]},
        {"name":"left","type":"output","rect":{"x":-800,"y":0,"width":800,"height":600},
         "focus":[5],"nodes":[{"type":"workspace","id":5,"rect":{"x":-800,"y":40,"width":800,"height":560}}]}
    ]})
}
#[test]
fn sway_reads_active_workspace_per_output_and_exits_fullscreen_explicitly() {
    let snapshot = tree(std::process::id() + 1);
    assert_eq!(
        sway_screens(&snapshot),
        [
            Rect::checked([-800, 40, 800, 560]).unwrap(),
            Rect::checked([0, 20, 800, 580]).unwrap()
        ]
    );
    for (cmd, command) in [
        ("toggle-fullscreen", "[con_id=42] fullscreen disable"),
        (
            "maximize",
            "[con_id=42] fullscreen disable, floating enable, resize set width 800 px height 580 px, move absolute position 0 px 20 px",
        ),
    ] {
        let sent = RefCell::new(Vec::new());
        sway(cmd, 0, |args| match args {
            ["-r", "-t", "get_tree"] => Ok(snapshot.to_string()),
            ["-r", action] => {
                sent.borrow_mut().push(action.to_string());
                Ok(json!([{"success":true}]).to_string())
            }
            _ => Err("Unexpected request".into()),
        })
        .unwrap();
        assert_eq!(sent.into_inner(), [command]);
    }
}

#[test]
fn sway_rejects_own_window_changing_owners_and_partial_failure() {
    let pid = std::process::id();
    assert!(sway_active(&tree(pid)).is_err());
    let count = Cell::new(0);
    assert!(
        sway("maximize", 0, |args| {
            assert_eq!(args, ["-r", "-t", "get_tree"]);
            count.set(count.get() + 1);
            Ok(tree(pid + count.get()).to_string())
        })
        .is_err()
    );
    assert_eq!(count.get(), 2);
    let result = sway("toggle-fullscreen", 0, |args| {
        if args.len() == 3 {
            Ok(tree(pid + 3).to_string())
        } else {
            Ok(json!([{"success":true},{"success":false}]).to_string())
        }
    });
    assert!(result.unwrap_err().contains("rejected"));
}

fn active(fullscreen: Value) -> Value {
    json!({"address":"0x2e","pid":std::process::id()+5,"mapped":true,"at":[10,30],"size":[400,300],"fullscreen":fullscreen})
}
fn monitors() -> Value {
    json!([{"width":1200,"height":1600,"scale":2.0,"transform":1,"x":0,"y":0,"reserved":[8,24,2,6]}])
}

#[test]
fn hyprland_preserves_rotation_scale_margins_and_stops_on_focus_change() {
    let operations = RefCell::new(Vec::new());
    let result = hypr("maximize", 0, |args| match args {
        ["-j", "activewindow"] => {
            let mut window = active(json!(false));
            if operations.borrow().len() == 2 {
                window["address"] = json!("0xbeef")
            }
            Ok(window.to_string())
        }
        ["-j", "monitors"] => Ok(monitors().to_string()),
        ["dispatch", op, arg] => {
            operations.borrow_mut().push(format!("{op} {arg}"));
            Ok("ok".into())
        }
        _ => Err("Unexpected request".into()),
    });
    assert!(result.unwrap_err().contains("changed"));
    assert_eq!(
        operations.into_inner(),
        [
            "setfloating address:0x2e",
            "resizewindowpixel exact 790 570,address:0x2e"
        ]
    );
}
#[test]
fn hyprland_supports_boolean_and_numeric_fullscreen_states() {
    for (value, expected) in [
        (json!(true), "0 0"),
        (json!(2), "0 0"),
        (json!(false), "2 2"),
        (json!(0), "2 2"),
    ] {
        let sent = Cell::new(false);
        hypr("toggle-fullscreen", 0, |args| match args {
            ["-j", "activewindow"] => Ok(active(value.clone()).to_string()),
            ["-j", "monitors"] => Ok(monitors().to_string()),
            ["dispatch", "fullscreenstate", arg] if *arg == expected => {
                sent.set(true);
                Ok("ok".into())
            }
            _ => Err("Unexpected request".into()),
        })
        .unwrap();
        assert!(sent.get())
    }
}
