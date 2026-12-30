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
