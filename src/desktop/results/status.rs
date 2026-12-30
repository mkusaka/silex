//! The reference announces transitions on the focused application only.
//! Use the catalog already shown to the user. This never polls the OS.
use super::{Row, egui};
use crate::desktop::Panel;
use egui::accesskit::{Live, Role};

#[derive(Clone, Copy)]
struct Snapshot {
    frame: u64,
    before: Option<egui::Id>,
    now: Option<egui::Id>,
}

fn announce(ctx: &egui::Context, focused: Option<&Row>, running: impl FnOnce(&Row) -> bool) {
    let id = egui::Id::new("silex-running-status");
    let focused = focused.filter(|_| ctx.input(|i| i.focused));
    let frame = ctx.cumulative_frame_nr();
    let prior = ctx.data(|data| data.get_temp::<Snapshot>(id));
    // A discard and second layout of one frame must produce the same tree.
    let before = prior.and_then(|s| match frame.saturating_sub(s.frame) {
        0 => s.before,
        1 => s.now,
        _ => None,
    });
    // No catalog scan or announcement text unless an accessibility client
    // requested a tree. Never call back into the context while it is locked.
    let snapshot = ctx.accesskit_node_builder(id, |node| {
        node.set_role(Role::Status);
        node.set_live(Live::Polite);
        let mut now = None;
        if let Some(row) = focused.filter(|r| r.kind == "app" && !r.key.is_empty()) {
            let key = egui::Id::new(&row.key);
            now = running(row).then_some(key);
            let status = match (before == Some(key), now.is_some()) {
                (false, true) => Some("running"),
                (true, false) => Some("no longer running"),
                _ => None,
            };
            if let Some(status) = status {
                let title = super::display_title(row);
                if !title.is_empty() {
                    node.set_label(format!("{title}, {status}"));
                }
            }
        }
        Snapshot { frame, before, now }
    });
    if let Some(snapshot) = snapshot {
        ctx.data_mut(|data| data.insert_temp(id, snapshot));
    }
}

impl Panel {
    pub(in crate::desktop) fn announce_running(&self, ctx: &egui::Context) {
        let focused = self.rows.get(self.selected).filter(|_| {
            self.app.mode == "root"
                && crate::hotkeys::visibility(ctx) != Some(false)
                && !self.actions
                && self.inspection.is_none()
                && !self.widget_focused()
                && !self.root_plugins.focused()
                && self.open_with.is_none()
                && self.arguments.is_none()
        });
        announce(ctx, focused, |row| self.app.running_app(row));
    }
}

#[test]
fn focused_running_transitions_are_announced_once_without_targets() {
    let ctx = egui::Context::default();
    let row = Row {
        title: "Orbit\ninternal".into(),
        key: "app:internal".into(),
        kind: "app",
        detail: "hidden path".into(),
        action: silex::Action::Open("private".into()),
    };
    let _ = ctx.run(Default::default(), |ctx| {
        announce(ctx, Some(&row), |_| panic!("no client"))
    });
    ctx.enable_accesskit();
    let background = ctx.run(
        egui::RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| {
            announce(ctx, Some(&row), |_| panic!("background catalog scan"));
        },
    );
    assert!(
        background
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .all(|(_, node)| node.label().is_none())
    );
    let paint = |focused: bool, running: bool| {
        let output = ctx.run(Default::default(), |ctx| {
            announce(ctx, focused.then_some(&row), |_| running)
        });
        let tree = output.platform_output.accesskit_update.unwrap();
        let (_, status) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Status)
            .unwrap();
        assert_eq!(status.live(), Some(Live::Polite));
        status.label().map(str::to_owned)
    };
    assert_eq!(paint(true, true).as_deref(), Some("Orbit, running"));
    assert_eq!(paint(true, true), None);
    assert_eq!(
        paint(true, false).as_deref(),
        Some("Orbit, no longer running")
    );
    assert_eq!(paint(true, false), None);
    assert_eq!(paint(false, true), None);
    assert_eq!(paint(true, true).as_deref(), Some("Orbit, running"));
    assert_eq!(paint(false, true), None);
    assert_eq!(paint(true, true).as_deref(), Some("Orbit, running"));
}
