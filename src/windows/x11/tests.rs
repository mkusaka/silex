use super::*;
use std::cell::Cell;

fn rect(values: [i64; 4]) -> Rect {
    Rect::checked(values).unwrap()
}

#[test]
fn frame_extents_preserve_negative_origins_and_limit_client_size() {
    let target = Target {
        window: 4,
        pid: 8,
        fullscreen: false,
        extents: [4, 5, 28, 6],
    };
    let outer = target.outer(rect([-800, 30, 700, 500])).unwrap();
    assert_eq!(outer, rect([-804, 2, 709, 534]));
    assert_eq!(
        target.request("restore", outer),
        Request::Position(rect([-804, 2, 700, 500]))
    );
    assert_eq!(
        target.request("maximize", rect([0, 0, 1, 1])),
        Request::Position(rect([0, 0, 1, 1]))
    );
    assert_eq!(
        target.request("toggle-fullscreen", outer),
        Request::Fullscreen(true)
    );
}

#[test]
fn desktop_intersection_preserves_disjoint_outputs_and_physical_order() {
    let left = rect([-800, 0, 800, 600]);
    let right = rect([0, 0, 1200, 800]);
    assert_eq!(
        screens(vec![right, left], Some(rect([-800, 20, 2000, 780]))),
        [rect([-800, 20, 800, 580]), rect([0, 20, 1200, 780])]
    );
    assert_eq!(screens(vec![right, left], Some(right)), [left, right]);
}

struct Mock {
    race: Cell<bool>,
    pid: Cell<u32>,
    sent: Cell<Option<Request>>,
}
impl Display for Mock {
    fn target(&self) -> Result<Target, String> {
        Ok(Target {
            window: 9,
            pid: self.pid.get(),
            fullscreen: false,
            extents: [5, 6, 22, 7],
        })
    }
    fn geometry(&self, _: u32) -> Result<(Rect, Vec<Rect>), String> {
        if self.race.replace(false) {
            self.pid.set(0)
        }
        Ok((rect([100, 90, 600, 300]), vec![rect([0, 0, 900, 600])]))
    }
    fn dispatch(&self, _: u32, request: Request) -> Result<(), String> {
        self.sent.set(Some(request));
        Ok(())
    }
}
#[test]
fn focus_turnover_aborts_before_dispatch_and_does_not_record_history() {
    let display = Mock {
        race: Cell::new(true),
        pid: Cell::new(0),
        sent: Cell::new(None),
    };
    for pid in [0, std::process::id(), u32::MAX] {
        display.pid.set(pid);
        assert!(change(&display, "left-half", 0).is_err());
        assert!(display.sent.take().is_none());
    }
    assert!(!display.race.get());
    display.pid.set(u32::MAX);
    assert!(change(&display, "restore", 0).is_err());
    display.pid.set(std::process::id() + 1);
    change(&display, "maximize", 0).unwrap();
    assert_eq!(
        display.sent.take(),
        Some(Request::Position(rect([0, 0, 889, 571])))
    );
    change(&display, "restore", 0).unwrap();
    assert_eq!(
        display.sent.take(),
        Some(Request::Position(rect([95, 68, 600, 300])))
    );
}
