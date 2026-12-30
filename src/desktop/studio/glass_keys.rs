//! Keep the chip order distinct from the stable numeric preset IDs.
use super::{Fill, Launcher, Panel, Studio, egui};
use egui::Key;

const BUILTINS: [(u8, &str, [u8; 3], u8); 5] = [
    (10, "mist", [44, 52, 64], 195),
    (1, "dusk", [15, 15, 16], 255),
    (2, "obsidian", [8, 8, 9], 235),
    (3, "carbon", [30, 31, 32], 248),
    (11, "solid", [0, 0, 0], 255),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Select {
    Step(bool),
    Number(u8),
}

fn shortcut(key: Key, m: egui::Modifiers, empty: bool, settings: bool) -> Option<Select> {
    if !m.command || m.shift || m.alt || (m.mac_cmd && m.ctrl) {
        return None;
    }
    match key {
        Key::OpenBracket => Some(Select::Step(false)),
        Key::CloseBracket => Some(Select::Step(true)),
        Key::ArrowLeft if empty => Some(Select::Step(false)),
        Key::ArrowRight if empty => Some(Select::Step(true)),
        _ if settings => [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .iter()
        .position(|&k| k == key)
        .map(|i| Select::Number(i as u8 + 1)),
        _ => None,
    }
}

fn choose(
    current: u8,
    select: Select,
    mut load: impl FnMut(u8) -> Option<Fill>,
) -> Option<(u8, Fill)> {
    let builtins = BUILTINS
        .into_iter()
        .map(|(id, _, tint, alpha)| (id, Fill { tint, alpha }));
    let slots = (1..=6).filter_map(|slot| load(slot).map(|fill| (slot + 3, fill)));
    let mut chips = builtins.chain(slots);
    match select {
        Select::Number(id) => chips.find(|c| c.0 == id),
        Select::Step(forward) => {
            let chips: Vec<_> = chips.collect();
            let next = chips.iter().position(|c| c.0 == current).map_or(0, |i| {
                (i + if forward { 1 } else { chips.len() - 1 }) % chips.len()
            });
            Some(chips[next])
        }
    }
}

impl Studio {
    pub(super) fn presentation(app: &Launcher) -> [&str; 3] {
        ["glass.preset", "appearance", "ui_scale"].map(|key| {
            app.options
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
        })
    }

    fn sync_preferences(&mut self, app: &Launcher, ctx: &egui::Context) {
        let values = Self::presentation(app);
        if self.applied.each_ref().map(String::as_str) == values {
            return;
        }
        if self.applied[2] != values[2] {
            ctx.set_zoom_factor(match values[2] {
                "small" => 0.9,
                "large" => 1.1,
                "xlarge" => 1.25,
                _ => 1.,
            });
        }
        if self.applied[1] != values[1] {
            ctx.set_theme(match values[1] {
                "light" => egui::ThemePreference::Light,
                "dark" => egui::ThemePreference::Dark,
                _ => egui::ThemePreference::System,
            });
        }
        if self.applied[0] != values[0] {
            if values[0].is_empty() {
                self.pick(app, Select::Number(1));
            }
            self.load_preset(app);
        } else if self.applied[1] != values[1] {
            self.apply_theme(app);
        }
        self.applied = values.map(str::to_owned);
        ctx.request_repaint();
    }

    pub(super) fn load_preset(&mut self, app: &Launcher) {
        self.preset = BUILTINS
            .iter()
            .find(|&&(_, _, tint, alpha)| tint == self.tint && alpha == self.alpha)
            .map_or(0, |item| item.0);
        if let Some(name) = app.options.get("glass.preset").and_then(|v| v.as_str()) {
            let preset = BUILTINS
                .iter()
                .find(|item| item.1 == name)
                .map(|item| item.0)
                .or_else(|| {
                    name.strip_prefix("custom")?
                        .parse::<u8>()
                        .ok()
                        .filter(|s| (1..=6).contains(s))
                        .map(|s| s + 3)
                });
            if name == "custom"
                && !app.demo
                && let Some(fill) = Fill::active(&app.home)
            {
                self.preview(0, fill);
            } else if !self.pick(app, Select::Number(preset.unwrap_or(1))) {
                self.pick(app, Select::Number(1));
            }
        }
        self.apply_theme(app);
    }
    fn apply_theme(&mut self, app: &Launcher) {
        if app.options.get("appearance").is_some_and(|v| v == "light") {
            self.under_light.get_or_insert(self.tint);
            self.tint = [247, 247, 249];
        } else if let Some(tint) = self.under_light.take() {
            self.tint = tint;
        }
    }
    fn preview(&mut self, id: u8, fill: Fill) {
        self.under_light = None;
        self.preset = id;
        self.tint = fill.tint;
        self.alpha = fill.alpha.max(128);
        if (4..=9).contains(&id) {
            self.slot = id - 3;
        }
    }
    fn pick(&mut self, app: &Launcher, select: Select) -> bool {
        let Some((id, fill)) = choose(self.preset, select, |slot| {
            if app.demo {
                None
            } else {
                Fill::load(&app.home, slot)
            }
        }) else {
            return false;
        };
        self.preview(id, fill);
        self.apply_theme(app);
        true
    }
}

impl Panel {
    pub(in crate::desktop) fn glass_keys(&mut self, ctx: &egui::Context) {
        self.studio.sync_preferences(&self.app, ctx);
        self.studio.contrast_fill = crate::preferences::contrast::sync(ctx, self.app.demo);
        let settings = self.app.mode == "glass";
        if self.actions
            || !settings
                && (self.app.mode != "root"
                    || self.inspection.is_some()
                    || self.root_plugins.focused()
                    || self.widget_focused())
            || ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("silex-ime-preedit")))
                .unwrap_or(false)
        {
            return;
        }
        let choice = ctx.input_mut(|i| {
            let (key, m, choice) = i.events.iter().find_map(|e| {
                if let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } = e
                {
                    shortcut(*key, *modifiers, self.query.is_empty(), settings)
                        .map(|s| (*key, *modifiers, s))
                } else {
                    None
                }
            })?;
            i.consume_key(m, key);
            Some(choice)
        });
        if let Some(choice) = choice {
            let success = self.studio.pick(&self.app, choice);
            if settings {
                self.studio.message = if !success && let Select::Number(id) = choice {
                    format!("Slot {} is empty", id - 3)
                } else {
                    "Preview only".into()
                };
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_wraps_and_skips_unsaved_slots() {
        let fill = Fill {
            tint: [1, 2, 3],
            alpha: 195,
        };
        let load = |slot| matches!(slot, 2 | 6).then_some(fill);
        let order = [10, 1, 2, 3, 11, 5, 9, 10];
        for w in order.windows(2) {
            assert_eq!(choose(w[0], Select::Step(true), load).unwrap().0, w[1]);
            assert_eq!(choose(w[1], Select::Step(false), load).unwrap().0, w[0]);
        }
        assert_eq!(choose(0, Select::Step(false), load).unwrap().0, 10);
        assert_eq!(choose(1, Select::Number(4), load), None);
        assert_eq!(choose(1, Select::Number(9), load), Some((9, fill)));
    }

    #[test]
    fn arrows_preserve_text_navigation_and_numbers_preserve_root_actions() {
        let cmd = egui::Modifiers::COMMAND;
        assert_eq!(shortcut(Key::ArrowLeft, cmd, false, false), None);
        assert_eq!(
            shortcut(Key::ArrowLeft, cmd, true, false),
            Some(Select::Step(false))
        );
        assert_eq!(
            shortcut(Key::CloseBracket, cmd, false, false),
            Some(Select::Step(true))
        );
        assert_eq!(
            shortcut(Key::OpenBracket, cmd | egui::Modifiers::SHIFT, true, false),
            None
        );
        assert_eq!(shortcut(Key::Num9, cmd, true, false), None);
        assert_eq!(
            shortcut(Key::Num9, cmd, true, true),
            Some(Select::Number(9))
        );
    }

    #[test]
    fn changing_settings_updates_only_the_changed_presentation_values() {
        let mut app = Launcher::new(Default::default(), true);
        let mut studio = Studio::load(&app);
        let ctx = egui::Context::default();
        app.options.insert("glass.preset".into(), "carbon".into());
        studio.sync_preferences(&app, &ctx);
        assert_eq!(studio.preset, 3);
        assert!(studio.pick(&app, Select::Step(true)));
        app.options.insert("ui_scale".into(), "large".into());
        studio.sync_preferences(&app, &ctx);
        assert_eq!(studio.preset, 11);
        app.options.remove("glass.preset");
        studio.sync_preferences(&app, &ctx);
        assert_eq!(studio.preset, 1);
    }

    #[test]
    fn appearance_round_trip_keeps_freeform_tints() {
        let mut app = Launcher::new(Default::default(), true);
        let mut studio = Studio::load(&app);
        let ctx = egui::Context::default();
        studio.preview(
            0,
            Fill {
                tint: [99, 35, 22],
                alpha: 155,
            },
        );
        app.options.insert("appearance".into(), "light".into());
        studio.sync_preferences(&app, &ctx);
        assert_eq!(studio.tint, [247, 247, 249]);
        app.options.insert("appearance".into(), "dark".into());
        studio.sync_preferences(&app, &ctx);
        assert_eq!(
            (studio.preset, studio.tint, studio.alpha),
            (0, [99, 35, 22], 155)
        );
    }

    #[test]
    fn demo_ignores_saved_slots_and_preserves_identity_in_light_mode() {
        let mut app = Launcher::new(Default::default(), true);
        app.options.insert("appearance".into(), "light".into());
        app.options.insert("glass.preset".into(), "solid".into());
        let mut studio = Studio::load(&app);
        assert_eq!(studio.preset, 11);
        assert!(!studio.pick(&app, Select::Number(4)));
        assert!(studio.pick(&app, Select::Step(true)));
        assert_eq!(
            (studio.preset, studio.tint, studio.alpha),
            (10, [247, 247, 249], 195)
        );
    }
}
