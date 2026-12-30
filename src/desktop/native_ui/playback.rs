//! Queue root and widget playback without blocking egui. Only the strip
//! decides whether to schedule another metadata read after completion.
use super::{Panel, egui, mpsc};
use silex::media;

impl Panel {
    pub(in crate::desktop) fn start_media(&mut self, ctx: &egui::Context, key: &'static str) {
        self.queue_media(ctx, key, None);
    }
    pub(in crate::desktop) fn queue_media(
        &mut self,
        ctx: &egui::Context,
        key: &'static str,
        player: Option<String>,
    ) {
        let Some(label) = media::action_label(key) else {
            self.notice = "Unknown media action".into();
            return;
        };
        if self.app.demo {
            self.notice = format!("Demo · media disabled · {label}");
            return;
        }
        if self.native.task.is_some() {
            self.notice = "Another action is running".into();
            return;
        }
        let cache = self.media_cache();
        if let Some(id) = &player
            && !cache.as_ref().is_some_and(|c| {
                !c.is_frozen()
                    && c.current().is_some_and(|track| {
                        !track.is_browser_tab() && !id.is_empty() && track.bundle == *id
                    })
            })
        {
            self.notice = "Displayed player unavailable".into();
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.native.task = Some(rx);
        self.native.copy = false;
        self.notice = format!("{label}…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match player {
                Some(id) => media::run_targeted(key, &id),
                None => media::run(key),
            };
            if !matches!(key, "volume-up" | "volume-down" | "toggle-mute")
                && let Some(cache) = cache
            {
                cache.invalidate();
            }
            let _ = tx.send(result.map(|()| label.to_owned()));
            ctx.request_repaint();
        });
    }
}
#[test]
fn synthetic_actions_disabled_cards_and_busy_workers_never_launch_helpers() {
    let mut panel = Panel::new(silex::Launcher::new(Default::default(), true));
    let ctx = egui::Context::default();
    for (key, label) in [
        ("play-pause", "Play / Pause"),
        ("play", "Play"),
        ("pause", "Pause"),
        ("next-track", "Next Track"),
        ("previous-track", "Previous Track"),
    ] {
        panel.start_media(&ctx, key);
        assert_eq!(panel.notice, format!("Demo · media disabled · {label}"));
        assert!(panel.native.task.is_none());
    }
    panel.app.demo = false;
    panel.queue_media(&ctx, "play", Some("org.mpris.MediaPlayer2.demo".into()));
    assert_eq!(panel.notice, "Displayed player unavailable");
    assert!(panel.native.task.is_none());
    let (_tx, rx) = mpsc::sync_channel(1);
    panel.native.task = Some(rx);
    panel.native.copy = true;
    panel.start_media(&ctx, "next-track");
    assert!(panel.native.copy);
    assert_eq!(panel.notice, "Another action is running");
}
