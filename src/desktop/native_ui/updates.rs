//! Manual release review. The offline update CLI's disposable profiles do not
//! describe the running application. Never discover or inspect them here.
use super::egui;
use silex::{Launcher, settings::registry};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Event {
    Wait,
    Back,
    OpenReleases,
}

fn preference(app: &Launcher) -> &'static str {
    let saved = app.options.get("auto_updates").or_else(|| {
        registry::specs()
            .iter()
            .find(|spec| spec["key"] == "auto_updates")?
            .get("default")
    });
    match saved.and_then(|value| value.as_bool()) {
        Some(true) => {
            "Automatic updates are enabled in preferences, but this build only supports manual checks."
        }
        Some(false) => "Automatic updates are off in preferences.",
        None => "This build only supports manual checks.",
    }
}

pub(super) fn show(ctx: &egui::Context, app: &Launcher, escape: bool) -> Event {
    if escape {
        return Event::Back;
    }
    let mut event = Event::Wait;
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(32.);
            ui.heading("Check for Updates");
            ui.add_space(12.);
            ui.strong(format!(
                "Running Silex v{} · {} ({})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
            ));
            ui.add_space(14.);
            ui.label(preference(app));
            ui.label("Compare your version with the latest release on GitHub.");
            ui.add_space(18.);
            if ui
                .add_enabled(!app.demo, egui::Button::new("Open releases on GitHub"))
                .clicked()
            {
                event = Event::OpenReleases;
            }
            if app.demo {
                ui.weak("External links are disabled in the demo.");
            }
            if ui.button("Back").clicked() {
                event = Event::Back;
            }
        });
    });
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::Panel;

    #[test]
    fn automatic_preference_never_implies_a_live_provider() {
        let mut app = Launcher::new(Default::default(), true);
        let default = preference(&app);
        assert!(default.contains("manual"));
        app.options.insert("auto_updates".into(), false.into());
        assert!(preference(&app).contains("off"));
        app.options.insert("auto_updates".into(), true.into());
        assert_eq!(preference(&app), default);
        app.options.insert("auto_updates".into(), "invalid".into());
        assert_eq!(preference(&app), "This build only supports manual checks.");
    }

    #[test]
    fn entering_the_panel_does_not_trigger_a_browser_handoff() {
        let ctx = egui::Context::default();
        let mut app = Launcher::new(Default::default(), true);
        app.demo = false;
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| assert_eq!(show(ctx, &app, false), Event::Wait));
        assert_eq!(show(&ctx, &app, true), Event::Back);
    }

    #[test]
    fn demo_opens_and_dismisses_the_panel_without_a_native_task() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(Launcher::new(Default::default(), true));
        panel.start_native("check-updates", &ctx, false);
        assert_eq!(panel.native.pending, Some("check-updates"));
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.poll_native(ctx, false))
        });
        assert!(panel.native.task.is_none());
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(panel.poll_native(ctx, true))
        });
        assert!(panel.native.pending.is_none());
        panel.start_native("check-updates", &ctx, true);
        assert!(panel.native.task.is_none());
    }
}
