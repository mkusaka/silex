//! The only content allowed to leave the history view is the confirmed summary.
//! Never copy image data, source names, link targets or rich formats into Root.
use super::{Clip, Deck, Kind, Launcher, egui, preview};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(crate) struct Latest {
    pub title: String,
    copied: i64,
    expires: Instant,
}

fn enabled(app: &Launcher) -> bool {
    !app.demo
        && app
            .options
            .get("clipboard.enabled")
            .and_then(|v| v.as_bool())
            != Some(false)
}

fn title(clip: &Clip) -> String {
    match clip.kind {
        Kind::Image if clip.width > 0 && clip.height > 0 => {
            format!("Image {}×{}", clip.width, clip.height)
        }
        Kind::Image => "Copied image".into(),
        Kind::Link => "Copied link".into(),
        Kind::Code => "Copied code".into(),
        Kind::Color => "Copied color".into(),
        Kind::Text => {
            let text = clip.text.trim();
            // A short phrase of ordinary words only. Keep credentials, codes,
            // addresses and paths off the card even before confirmation.
            let plain = text.len() <= 96
                && text.contains(' ')
                && text.chars().all(|ch| ch.is_alphabetic() || ch == ' ')
                && text.split_whitespace().all(|w| w.chars().count() <= 16)
                && text.split_whitespace().count() < 12
                && ![
                    "token",
                    "password",
                    "secret",
                    "private",
                    "passphrase",
                    "credential",
                    "recovery",
                    "seed",
                    "key",
                    "パスワード",
                ]
                .iter()
                .any(|term| text.to_lowercase().contains(term));
            if plain {
                preview::row_text(text)
            } else {
                "Copied text".into()
            }
        }
    }
}

impl Latest {
    pub fn age(&self) -> String {
        preview::relative_time(chrono::Utc::now().timestamp(), self.copied)
    }
    pub fn remaining(&self) -> Duration {
        self.expires.saturating_duration_since(Instant::now())
    }
}

#[derive(Default)]
pub(super) struct Sharing {
    pub confirming: bool,
    active: bool,
    requested: Option<bool>,
}

impl Deck {
    pub(super) fn latest_button(&mut self, ui: &mut egui::Ui, app: &Launcher) {
        if !enabled(app) {
            return;
        }
        if self.sharing.active {
            if ui.button("Remove from Root").clicked() {
                self.sharing.requested = Some(false);
                ui.ctx().request_repaint();
            }
        } else if self.selected == Some(0)
            && !self.history.items.is_empty()
            && !self.preview
            && ui.button("Root preview…").clicked()
        {
            self.sharing.confirming = true;
            self.actions = false;
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn confirm_latest(&mut self, ui: &mut egui::Ui, app: &Launcher) -> bool {
        if !self.sharing.confirming {
            return false;
        }
        let Some(clip) = self
            .history
            .items
            .first()
            .filter(|_| enabled(app) && self.selected == Some(0))
        else {
            self.sharing.confirming = false;
            return false;
        };
        ui.heading("Show the latest clip on Root?");
        ui.label("Anyone looking at Root can see this preview for up to one minute.");
        ui.strong(title(clip));
        ui.label("New clipboard contents will not replace this preview.");
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                self.sharing.confirming = false;
            }
            if ui.button("Show on Root for 1 minute").clicked() {
                self.sharing.confirming = false;
                self.sharing.requested = Some(true);
                ui.ctx().request_repaint();
            }
        });
        true
    }

    pub(crate) fn sync_latest(
        &mut self,
        app: &Launcher,
        slot: &mut Option<Latest>,
        visible: bool,
    ) -> bool {
        let available = enabled(app) && visible && self.session.same_profile(app);
        let source = self.history.items.first();
        let mut changed = false;
        if slot.as_ref().is_some_and(|card| {
            !available
                || card.remaining().is_zero()
                || self.demo.is_some()
                    && !source.is_some_and(|c| c.at == card.copied && title(c) == card.title)
        }) {
            *slot = None;
            changed = true;
        }
        if let Some(share) = self.sharing.requested.take() {
            if !share {
                *slot = None;
                changed = true;
                self.notice = "Removed from Root".into();
            } else if available
                && self.demo == Some(false)
                && self.selected == Some(0)
                && let Some(c) = source
            {
                *slot = Some(Latest {
                    title: title(c),
                    copied: c.at,
                    expires: Instant::now() + Duration::from_secs(60),
                });
                changed = true;
                self.notice = "Shared on Root for one minute".into();
            } else {
                self.notice = "Enable Latest Clip in a visible Root slot first".into();
            }
        }
        self.sharing.active = slot.is_some();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_links_codes_long_values_and_attachments() {
        for raw in [
            "https://example.invalid/placeholder",
            "000000",
            "test password",
            "abc/xyz",
            "a@b.c",
            "one two three four five six seven eight nine ten eleven twelve",
        ] {
            assert!(title(&Clip::text(raw.into(), 1)).starts_with("Copied "));
        }
        let image = Clip {
            kind: Kind::Image,
            width: 52,
            height: 33,
            ocr: Some("sample".into()),
            ..Default::default()
        };
        assert_eq!(title(&image), "Image 52×33");
    }

    #[test]
    fn only_explicit_live_sharing_survives_leaving_and_never_follows_another_clip() {
        let mut app = Launcher::new(Default::default(), true);
        let mut deck = Deck {
            demo: Some(false),
            selected: Some(0),
            ..Default::default()
        };
        deck.history
            .items
            .push(Clip::text("Example phrase".into(), 1));
        let mut slot = None;
        deck.sharing.requested = Some(true);
        assert!(!deck.sync_latest(&app, &mut slot, true));
        app.demo = false;
        deck.restore_stack(&app);
        assert!(!deck.sync_latest(&app, &mut slot, true));
        deck.sharing.requested = Some(true);
        assert!(!deck.sync_latest(&app, &mut slot, false));
        deck.sharing.requested = Some(true);
        assert!(deck.sync_latest(&app, &mut slot, true));
        assert_eq!(slot.as_ref().unwrap().title, "Example phrase");
        deck.leave(&app);
        assert!(!deck.sync_latest(&app, &mut slot, true));
        assert!(slot.is_some());
        deck.demo = Some(false);
        deck.history
            .items
            .push(Clip::text("Other phrase".into(), 2));
        assert!(deck.sync_latest(&app, &mut slot, true));
        assert!(slot.is_none());
        deck.selected = Some(0);
        deck.sharing.requested = Some(true);
        assert!(deck.sync_latest(&app, &mut slot, true));
        slot.as_mut().unwrap().expires = Instant::now();
        assert!(deck.sync_latest(&app, &mut slot, true));
        assert!(slot.is_none());
    }
}
