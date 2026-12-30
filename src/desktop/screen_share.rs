//! Request protection for the native launcher window only. The OS does not
//! acknowledge this command and individual capture tools may ignore it.
use super::{Launcher, egui};

#[derive(Default)]
pub(super) struct ScreenShare {
    requested: bool,
}

impl ScreenShare {
    pub(super) fn sync(&mut self, ctx: &egui::Context, app: &Launcher) {
        self.sync_for(ctx, app, std::env::consts::OS);
    }

    fn sync_for(&mut self, ctx: &egui::Context, app: &Launcher, os: &str) {
        if app.demo || !matches!(os, "macos" | "windows") {
            return;
        }
        let enabled = app
            .options
            .get("screen_share_private")
            .is_some_and(|value| value == true);
        if enabled != self.requested {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::ContentProtected(enabled),
            );
            self.requested = enabled;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_live_supported_root_windows_request_protection_at_start_and_on_changes() {
        for (os, demo, supported) in [
            ("linux", false, false),
            ("macos", true, false),
            ("windows", true, false),
            ("macos", false, true),
            ("windows", false, true),
        ] {
            let mut app = Launcher::new(Default::default(), true);
            app.demo = demo;
            let ctx = egui::Context::default();
            let mut share = ScreenShare::default();
            let frame = |share: &mut ScreenShare, app: &Launcher| {
                let output = ctx.run(Default::default(), |ctx| share.sync_for(ctx, app, os));
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        egui::ViewportCommand::ContentProtected(enabled) => Some(*enabled),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            app.options
                .insert("screen_share_private".into(), true.into());
            // The creator runs before the first egui frame.
            share.sync_for(&ctx, &app, os);
            assert_eq!(
                frame(&mut share, &app),
                supported.then_some(true).into_iter().collect::<Vec<_>>()
            );
            assert!(frame(&mut share, &app).is_empty());
            app.options.remove("screen_share_private");
            assert_eq!(
                frame(&mut share, &app),
                supported.then_some(false).into_iter().collect::<Vec<_>>()
            );
            assert!(frame(&mut share, &app).is_empty());
        }
    }
}
