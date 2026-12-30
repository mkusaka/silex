use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

impl PluginPanel {
    pub(crate) fn with_test_confirmation() -> Self {
        Self {
            confirmation: Some((
                "Apply?".into(),
                Message::Action("apply".into(), "row".into()),
            )),
            ..Self::default()
        }
    }
}

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn frame(ctx: &egui::Context, panel: &mut PluginPanel, app: &mut Launcher, key: Option<egui::Key>) {
    let mut input = egui::RawInput::default();
    if let Some(key) = key {
        for pressed in [true, false] {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| panel.show(ui, app));
    });
    assert!(panel.error.is_empty(), "plugin session failed");
}

fn settle(ctx: &egui::Context, panel: &mut PluginPanel, app: &mut Launcher) {
    let start = Instant::now();
    while panel.busy {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "plugin did not settle"
        );
        std::thread::sleep(Duration::from_millis(5));
        frame(ctx, panel, app, None);
    }
}

#[test]
#[ignore = "requires the compiled choices SDK example"]
fn choices_keyboard_round_trip() {
    let root = std::env::temp_dir().join(format!("silex-choices-ui-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    let _home = Home(root.clone());
    let source = root.join("fixture");
    fs::create_dir(&source).unwrap();
    let module = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("sdk/target/wasm32-unknown-unknown/release/examples/choices.wasm");
    fs::copy(module, source.join("plugin.wasm")).unwrap();
    fs::write(
        source.join("switchblade.toml"),
        include_str!("../../sdk/choices/switchblade.toml"),
    )
    .unwrap();
    plugin::install(&root, &source).unwrap();
    // Build only the synthetic catalog, then enable the local fixture worker.
    let mut app = Launcher::new(root, true);
    app.demo = false;
    let ctx = egui::Context::default();
    let mut panel = PluginPanel::default();
    panel.open(&app, "ext:rust-choices/planets");
    settle(&ctx, &mut panel, &mut app);
    assert_eq!(panel.selected, "mercury");
    frame(&ctx, &mut panel, &mut app, Some(egui::Key::ArrowDown));
    settle(&ctx, &mut panel, &mut app);
    assert_eq!(panel.view["metadata"]["selected"], "venus");
    frame(&ctx, &mut panel, &mut app, Some(egui::Key::Enter));
    settle(&ctx, &mut panel, &mut app);
    assert_eq!(panel.view["view"], "detail");
    assert_eq!(panel.view["metadata"]["title"], "Venus");
    assert!(panel.back(&ctx));
    settle(&ctx, &mut panel, &mut app);
    assert_eq!(panel.view["view"], "list");
    assert_eq!(panel.selected, "venus");
    assert!(!panel.back(&ctx));
}

#[test]
fn visibility_transitions_are_once_only_and_clear_pending_edits() {
    let ctx = egui::Context::default();
    let (input, rx) = mpsc::sync_channel(1);
    let (_, output) = mpsc::sync_channel(1);
    let (_, grant) = mpsc::sync_channel(2);
    let mut panel = PluginPanel::with_test_confirmation();
    panel.worker = Some(Worker {
        stop: Default::default(),
        grant,
        input,
        output,
    });
    panel.clipboard = "temporary".into();
    panel.view = serde_json::json!({"view":"form","items":[{"value":"unsaved"}]});
    assert!(panel.sync_visibility(&ctx, true));
    assert!(rx.try_recv().is_err());
    assert!(!panel.sync_visibility(&ctx, false));
    assert!(matches!(rx.try_recv(), Ok(Message::Suspend)));
    assert!(panel.confirmation.is_none() && panel.clipboard.is_empty() && panel.view.is_null());
    assert!(!panel.sync_visibility(&ctx, true));
    panel.busy = false;
    assert!(!panel.sync_visibility(&ctx, false));
    assert!(rx.try_recv().is_err());
    assert!(panel.sync_visibility(&ctx, true));
    assert!(matches!(rx.try_recv(), Ok(Message::Resume)));
    panel.busy = false;
    assert!(panel.sync_visibility(&ctx, true));
    assert!(rx.try_recv().is_err());

    panel.busy = true;
    assert!(!panel.sync_visibility(&ctx, false));
    assert!(!panel.sync_visibility(&ctx, true));
    assert!(rx.try_recv().is_err());
    panel.busy = false;
    panel.view = serde_json::json!({"view":"detail","text":"late reply"});
    assert!(!panel.sync_visibility(&ctx, true));
    assert!(panel.view.is_null());
    assert!(matches!(rx.try_recv(), Ok(Message::Suspend)));
    panel.busy = false;
    assert!(panel.sync_visibility(&ctx, true));
    assert!(matches!(rx.try_recv(), Ok(Message::Resume)));
}

#[test]
fn paste_completion_requires_the_matching_native_receipt() {
    let ctx = egui::Context::default();
    for delivered in [false, true] {
        let (input, rx) = mpsc::sync_channel(1);
        let (_, output) = mpsc::sync_channel(1);
        let (_, grant) = mpsc::sync_channel(2);
        let (sender, receipt) = mpsc::channel();
        let mut panel = PluginPanel {
            worker: Some(Worker {
                stop: Default::default(),
                input,
                output,
                grant,
            }),
            paste_receipt: Some((29, receipt)),
            ..Default::default()
        };
        assert!(panel.poll_paste(&ctx));
        assert!(rx.try_recv().is_err());
        if delivered {
            sender.send(()).unwrap();
        }
        drop(sender);
        assert!(panel.poll_paste(&ctx));
        assert!(matches!(rx.try_recv(),Ok(Message::PasteDone(29,ok)) if ok==delivered));
        assert!(!panel.poll_paste(&ctx));
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn failed_worker_discards_pending_view_and_keeps_the_retry_target() {
    let (_, receipt) = mpsc::channel();
    let mut panel = PluginPanel {
        key: "ext:example/open".into(),
        arg: "value".into(),
        clipboard: "temporary".into(),
        paste_receipt: Some((5, receipt)),
        paste_notice: "pending".into(),
        reset_pending: true,
        retry_ready: true,
        query: "search".into(),
        selected: "first".into(),
        menu: Some(menu::Menu::default()),
        wake: Some(Instant::now()),
        view: serde_json::json!({"view":"form"}),
        ..PluginPanel::with_test_confirmation()
    };
    panel.worker_failure(failure::Failure::STOPPED);
    assert_eq!(panel.failure_title, Some("Plugin stopped"));
    assert!(panel.view.is_null() && panel.wake.is_none() && !panel.retry_ready);
    assert!(
        panel.clipboard.is_empty()
            && panel.paste_notice.is_empty()
            && panel.paste_receipt.is_none()
    );
    assert!(panel.query.is_empty() && panel.selected.is_empty());
    assert!(panel.confirmation.is_none() && panel.menu.is_none() && !panel.reset_pending);
    assert_eq!(panel.key, "ext:example/open");
    assert_eq!(panel.arg, "value");
}
